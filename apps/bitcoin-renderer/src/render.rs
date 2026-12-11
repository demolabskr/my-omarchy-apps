use crate::{AnyResult, Config, Job, STOP, api::Api, checked_path, poll};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader},
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Manifest {
    files: Vec<Input>,
}

#[derive(Deserialize)]
struct Input {
    path: String,
    size: u64,
}

pub const WORK_FOLDER: &str = "_렌더링-임시파일";

const INSIGHT_ENGINE: &str = include_str!("../engine/render-insight.mjs");

const ENGINE: &[(&str, &str)] = &[
    ("render-deck.mjs", include_str!("../engine/render-deck.mjs")),
    (
        "slide-render-reuse.mjs",
        include_str!("../engine/slide-render-reuse.mjs"),
    ),
    (
        "merge-videos.mjs",
        include_str!("../engine/merge-videos.mjs"),
    ),
];

pub fn process(
    api: &Api,
    config: &Config,
    job: &Job,
    work_root: &Path,
    output: &Path,
) -> AnyResult<()> {
    if job.id.len() != 36 || !job.id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("작업 ID 형식이 올바르지 않습니다".into());
    }
    let endpoint = format!("jobs/{}/progress", job.id);
    let canceled = AtomicBool::new(false);
    let (tx, rx) = mpsc::sync_channel(128);
    let result = thread::scope(|scope| {
        let tx_job = tx.clone();
        let canceled = &canceled;
        let task =
            scope.spawn(move || render(api, config, job, work_root, output, canceled, &tx_job));
        drop(tx);
        let mut last_poll = Instant::now() - Duration::from_secs(5);
        let mut lines = Vec::new();
        let mut progress = 0;
        let mut detail = "파일 받는 중".to_owned();
        while !task.is_finished() {
            if let Ok(line) = rx.recv_timeout(Duration::from_millis(200)) {
                println!("{line}");
                if let Some((stage, label)) = line
                    .split_once("━━ [")
                    .and_then(|(_, rest)| rest.split_once("/4]"))
                {
                    progress = match stage {
                        "1" => 10,
                        "2" => 35,
                        "3" => 65,
                        "4" => 90,
                        _ => progress,
                    };
                    detail = label
                        .trim_matches(|c: char| c.is_whitespace() || c == '━')
                        .into();
                }
                lines.push(line);
            }
            if STOP.load(Ordering::Relaxed) {
                canceled.store(true, Ordering::Relaxed);
            }
            if last_poll.elapsed() >= Duration::from_secs(5) {
                last_poll = Instant::now();
                if poll(api, config, Some(&job.id), false).is_ok_and(|reply| reply.cancel) {
                    canceled.store(true, Ordering::Relaxed);
                }
                if lines.len() > 100 {
                    lines.drain(..lines.len() - 100);
                }
                match api.post::<Value>(
                    &endpoint,
                    json!({"lines":lines,"progress":progress,"detail":detail}),
                ) {
                    Ok(reply) => {
                        lines.clear();
                        if reply["cancel"] == true {
                            canceled.store(true, Ordering::Relaxed);
                        }
                    }
                    Err(err) => eprintln!("진행 상태 전송 실패: {err}"),
                }
            }
        }
        lines.extend(rx.try_iter());
        (
            task.join()
                .unwrap_or_else(|_| Err("렌더 작업 스레드 오류".into())),
            lines,
        )
    });

    let (result, lines) = result;
    let message = match &result {
        Ok(file) => json!({"status":"done","progress":100,"detail":"저장 완료","lines":lines,
            "outFile":file,"outBytes":file.metadata()?.len()}),
        Err(err) => {
            json!({"status": if canceled.load(Ordering::Relaxed) {"canceled"} else {"failed"},
            "lines":lines, "error":err.to_string()})
        }
    };
    let mut report = api.post::<Value>(&endpoint, message.clone());
    for _ in 0..2 {
        if report.is_ok() {
            break;
        }
        thread::sleep(Duration::from_secs(2));
        report = api.post::<Value>(&endpoint, message.clone());
    }
    match &result {
        Ok(file) => println!("영상 저장: {}", file.display()),
        Err(err) => eprintln!("{err}"),
    }
    report?;
    result.map(|_| ())
}

fn render(
    api: &Api,
    config: &Config,
    job: &Job,
    work_root: &Path,
    output: &Path,
    canceled: &AtomicBool,
    tx: &mpsc::SyncSender<String>,
) -> AnyResult<PathBuf> {
    let deck = checked_path(&job.deck_id)?;
    if deck.components().count() != 1 {
        return Err("덱 ID 형식이 올바르지 않습니다".into());
    }
    let root = work_root.join(&job.id);
    fs::create_dir_all(&root)?;
    let Some(root) = root.canonicalize().ok() else {
        return Err("작업 디렉터리를 열 수 없습니다".into());
    };
    let tools = root.join("tools");
    fs::create_dir_all(&tools)?;
    for (name, source) in ENGINE {
        fs::write(tools.join(name), source)?;
    }
    let prefix = format!("decks/{}/", job.deck_id);
    let manifest: Manifest = api.get(&format!("jobs/{}/manifest", job.id))?;
    let insight = job.deck_id.starts_with("threejs-")
        && manifest
            .files
            .iter()
            .any(|file| file.path == format!("{prefix}threejs-job.json"));
    let script = if insight {
        fs::write(tools.join("render-insight.mjs"), INSIGHT_ENGINE)?;
        "tools/render-insight.mjs"
    } else {
        "tools/render-deck.mjs"
    };
    let inputs = manifest
        .files
        .iter()
        .filter(|file| {
            file.path.starts_with(&prefix)
                || file.path.starts_with("web/")
                || job.footage.as_deref() == Some(&file.path)
                || file.path.ends_with("/outro.mp4")
        })
        .collect::<Vec<_>>();
    tx.try_send(format!("파일 동기화 · {}개", inputs.len()))
        .ok();
    thread::scope(|scope| -> AnyResult<()> {
        let inputs = &inputs;
        let root = &root;
        let workers: Vec<_> = (0..4)
            .map(|lane| {
                scope.spawn(move || -> AnyResult<()> {
                    for input in inputs.iter().skip(lane).step_by(4) {
                        ensure_running(canceled)?;
                        let dest = root.join(checked_path(&input.path)?);
                        if dest.metadata().is_ok_and(|stat| stat.len() == input.size) {
                            continue;
                        }
                        fs::create_dir_all(dest.parent().unwrap())?;
                        let part = dest.with_extension(format!("download-{lane}"));
                        api.download(&job.id, &input.path, &part, input.size)?;
                        fs::rename(part, dest)?;
                    }
                    Ok(())
                })
            })
            .collect();
        for worker in workers {
            worker.join().map_err(|_| "파일 동기화 스레드 오류")??;
        }
        Ok(())
    })?;
    ensure_running(canceled)?;
    let lecture = root.join("lecture.mp4");
    let final_video = root.join("final.mp4");
    for file in [&lecture, &final_video] {
        if file.exists() {
            fs::remove_file(file)?;
        }
    }
    // Chromium needs Unix sockets and symlinks even when render files are on NTFS.
    let browser_runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("bcr-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&browser_runtime)?;
    let mut command = Command::new("/usr/bin/node");
    command
        .current_dir(&root)
        .args([
            script,
            &job.deck_id,
            "--dev-server",
            config.server.as_str().trim_end_matches('/'),
        ])
        .arg("--scratch")
        .arg(root.join("scratch"))
        .arg("--out")
        .arg(&lecture)
        .env("TMPDIR", &browser_runtime)
        .env("BITCOIN_BROWSER_PROFILE_ROOT", &browser_runtime)
        .env(
            "RENDER_REQUIRE_GPU",
            if config.require_gpu { "1" } else { "0" },
        );
    if job.captions == Some(false) {
        command.arg("--no-captions");
    }
    let test_seconds = job.test_seconds.filter(|n| n.is_finite() && *n > 0.0);
    if let Some(seconds) = test_seconds {
        command.args(["--test-seconds", &seconds.to_string()]);
    }
    let result = run(command, canceled, tx);
    if let Err(err) = fs::remove_dir_all(&browser_runtime) {
        eprintln!("Chromium 임시 프로필 정리 실패: {err}");
    }
    result?;
    let video = if let Some(footage) = &job.footage {
        let input = root.join(checked_path(footage)?);
        let mut command = Command::new("/usr/bin/node");
        command
            .current_dir(&root)
            .args(["tools/merge-videos.mjs", "--input"])
            .arg(&lecture)
            .arg("--footage")
            .arg(&input)
            .arg("--out")
            .arg(&final_video);
        run(command, canceled, tx)?;
        &final_video
    } else {
        &lecture
    };
    ensure_running(canceled)?;
    let folder = if job
        .series
        .as_deref()
        .is_none_or(|series| series == "_unassigned")
    {
        "_미분류".into()
    } else {
        safe_name(
            job.series_title
                .as_deref()
                .or(job.series.as_deref())
                .unwrap(),
            "_미분류",
        )
    };
    let folder = if folder == WORK_FOLDER {
        format!("{folder} (시리즈)")
    } else {
        folder
    };
    let folder = output.join(folder);
    fs::create_dir_all(&folder)?;
    let name = safe_name(
        job.title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .or(job.download_name.as_deref())
            .unwrap_or(&job.deck_id),
        &job.deck_id,
    );
    let stem = if name.to_ascii_lowercase().ends_with(".mp4") {
        &name[..name.len() - 4]
    } else {
        &name
    };
    let label = if test_seconds.is_some() {
        format!("{stem} [테스트]")
    } else {
        stem.into()
    };
    save(video, &folder, &label, &job.id)
}

fn safe_name(value: &str, fallback: &str) -> String {
    let sanitized = value
        .replace(':', " - ")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(75)
        .collect::<String>();
    let name = sanitized.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        fallback.into()
    } else {
        name.into()
    }
}

fn save(video: &Path, folder: &Path, label: &str, job: &str) -> AnyResult<PathBuf> {
    let mut input = File::open(video)?;
    if input.metadata()?.len() == 0 {
        return Err("렌더된 영상이 비어 있습니다".into());
    }
    let temp = folder.join(format!(".{job}.part"));
    let mut temp_file = File::options().write(true).create_new(true).open(&temp)?;
    let result = (|| {
        io::copy(&mut input, &mut temp_file)?;
        temp_file.sync_all()?;
        for version in 1.. {
            let suffix = if version == 1 {
                String::new()
            } else {
                format!("-v{version}")
            };
            let dest = folder.join(format!("{label}{suffix}.mp4"));
            match fs::hard_link(&temp, &dest) {
                Ok(()) => return Ok(dest),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
                    ) =>
                {
                    // Some removable filesystems cannot create hard links.
                    match File::options().write(true).create_new(true).open(&dest) {
                        Ok(mut file) => {
                            if let Err(err) = io::copy(&mut File::open(&temp)?, &mut file)
                                .and_then(|_| file.sync_all())
                            {
                                let _ = fs::remove_file(dest);
                                return Err(err.into());
                            }
                            return Ok(dest);
                        }
                        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                        Err(err) => return Err(err.into()),
                    }
                }
                Err(err) => return Err(err.into()),
            }
        }
        unreachable!()
    })();
    let _ = fs::remove_file(temp);
    result
}

fn ensure_running(canceled: &AtomicBool) -> AnyResult<()> {
    if canceled.load(Ordering::Relaxed) || STOP.load(Ordering::Relaxed) {
        return Err("렌더 작업을 중단했습니다".into());
    }
    Ok(())
}

fn run(
    mut command: Command,
    canceled: &AtomicBool,
    tx: &mpsc::SyncSender<String>,
) -> AnyResult<()> {
    ensure_running(canceled)?;
    let mut child = command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id() as i32;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    thread::scope(|scope| {
        let read = |stream: &mut dyn BufRead| {
            let mut line = String::new();
            while stream.read_line(&mut line).is_ok_and(|size| size > 0) {
                let _ = tx.try_send(line.trim_end().chars().take(1000).collect());
                line.clear();
            }
        };
        scope.spawn(move || read(&mut BufReader::new(stdout)));
        scope.spawn(move || read(&mut BufReader::new(stderr)));
        loop {
            if ensure_running(canceled).is_err() {
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
                let _ = child.wait();
                return Err("렌더 작업을 중단했습니다".into());
            }
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("합성 엔진 실패: {status}").into())
                };
            }
            thread::sleep(Duration::from_millis(200));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_manifest_paths_and_output_names() {
        for path in [
            "../escape",
            "/absolute",
            "./file",
            "a//b",
            "a/../b",
            "C:\\file",
        ] {
            assert!(checked_path(path).is_err(), "{path}");
        }
        assert!(checked_path("decks/sample/audio/한글.wav").is_ok());
        assert_eq!(safe_name("..", "fallback"), "fallback");
        assert_eq!(
            safe_name("제목: 부제/테스트.mp4", "fallback"),
            "제목 -  부제테스트.mp4"
        );
    }
}
