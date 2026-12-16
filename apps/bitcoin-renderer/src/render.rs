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
                // The built-in engine has four stages; a job's own render tool has three.
                if let Some((value, label)) = line
                    .split_once("━━ [")
                    .and_then(|(_, rest)| rest.split_once(']'))
                    .and_then(|(stage, label)| {
                        let value = match stage {
                            "1/4" | "1/3" => 10,
                            "2/4" => 35,
                            "3/4" => 65,
                            "2/3" => 45,
                            "4/4" | "3/3" => 90,
                            _ => return None,
                        };
                        Some((value, label))
                    })
                {
                    progress = value;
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
    // A "job" render tool comes with the job: every manifest file is needed
    // (tools/, themes/, web/, decks/), and its own tools/render-deck.mjs runs
    // against the app server that serves the deck.
    let job_tool = job.render_tool.as_deref() == Some("job");
    let dev_server = if job_tool {
        if job.footage.is_some() {
            return Err("일감 렌더 도구에는 별도 영상(footage) 합성을 지원하지 않습니다".into());
        }
        app_server(job)?
    } else {
        config.server.as_str().trim_end_matches('/').to_owned()
    };
    let tools = root.join("tools");
    if job_tool {
        // Built-in engine files from an earlier attempt must not pass the size check.
        if tools.exists() {
            fs::remove_dir_all(&tools)?;
        }
    } else {
        fs::create_dir_all(&tools)?;
        for (name, source) in ENGINE {
            fs::write(tools.join(name), source)?;
        }
    }
    let prefix = format!("decks/{}/", job.deck_id);
    let manifest: Manifest = api.get(&format!("jobs/{}/manifest", job.id))?;
    let insight = !job_tool
        && job.deck_id.starts_with("threejs-")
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
            job_tool
                || file.path.starts_with(&prefix)
                || file.path.starts_with("web/")
                || job.footage.as_deref() == Some(&file.path)
                || file.path.ends_with("/outro.mp4")
        })
        .collect::<Vec<_>>();
    if job_tool && !inputs.iter().any(|file| file.path == script) {
        return Err(format!("일감 manifest에 {script}가 없습니다").into());
    }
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
    // A job's render tool writes its cover beside --out with the same stem.
    let cover = root.join("lecture.png");
    let final_video = root.join("final.mp4");
    for file in [&lecture, &cover, &final_video] {
        if file.exists() {
            fs::remove_file(file)?;
        }
    }
    // Chromium needs Unix sockets and symlinks even when render files are on NTFS.
    let browser_runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("bcr-{}-{}", std::process::id(), &job.id[..8]));
    // A browser that outlived an earlier engine can leave this folder behind;
    // it must not block every later job.
    if browser_runtime.exists() {
        fs::remove_dir_all(&browser_runtime)?;
    }
    fs::DirBuilder::new().mode(0o700).create(&browser_runtime)?;
    let mut command = Command::new("/usr/bin/node");
    command
        .current_dir(&root)
        .args([script, &job.deck_id, "--dev-server", &dev_server])
        .arg("--scratch")
        .arg(if job_tool {
            PathBuf::from(format!("{prefix}assets/render"))
        } else {
            root.join("scratch")
        })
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
    let name = if job_tool {
        // Job apps name the file themselves; keep the whole downloadName.
        job.download_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(|name| strip_mp4(name).to_owned())
            .map(|name| job_file_name(&name, &job.deck_id))
            .unwrap_or_else(|| {
                safe_name(job.title.as_deref().unwrap_or(&job.deck_id), &job.deck_id)
            })
    } else {
        safe_name(
            job.title
                .as_deref()
                .filter(|title| !title.trim().is_empty())
                .or(job.download_name.as_deref())
                .unwrap_or(&job.deck_id),
            &job.deck_id,
        )
    };
    let stem = strip_mp4(&name);
    let label = if test_seconds.is_some() {
        format!("{stem} [테스트]")
    } else {
        stem.into()
    };
    let saved = save(video, &folder, &label, &job.id)?;
    if job_tool && cover.is_file() {
        let dest = saved.with_extension("png");
        let temp = folder.join(format!(".{}.png.part", job.id));
        if let Err(err) = fs::copy(&cover, &temp).and_then(|_| fs::rename(&temp, &dest)) {
            let _ = fs::remove_file(&temp);
            tx.try_send(format!("커버 이미지 저장 실패: {err}")).ok();
        } else {
            tx.try_send(format!("커버 저장: {}", dest.display())).ok();
        }
    }
    Ok(saved)
}

fn strip_mp4(name: &str) -> &str {
    if name.to_ascii_lowercase().ends_with(".mp4") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn app_server(job: &Job) -> AnyResult<String> {
    let url = job
        .app_server
        .as_deref()
        .and_then(|value| url::Url::parse(value).ok())
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .ok_or("일감에 올바른 appServer 주소가 없습니다")?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// Like safe_name, but capped in bytes (filesystems limit names to 255 bytes)
/// so long downloadNames keep their whole episode reference.
fn job_file_name(value: &str, fallback: &str) -> String {
    let name = safe_name_limit(value, fallback, usize::MAX);
    let mut end = 0;
    for (index, c) in name.char_indices() {
        if index + c.len_utf8() > 200 {
            break;
        }
        end = index + c.len_utf8();
    }
    safe_name_limit(&name[..end], fallback, usize::MAX)
}

fn safe_name(value: &str, fallback: &str) -> String {
    safe_name_limit(value, fallback, 75)
}

fn safe_name_limit(value: &str, fallback: &str, limit: usize) -> String {
    let sanitized = value
        .replace(':', " - ")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(limit)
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
                // Browser helpers the engine left in its process group would keep
                // writing into the work and runtime folders.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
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

    #[test]
    fn names_job_videos_from_the_whole_download_name() {
        let download =
            "04-02-Caín se enojó - Dios le preguntó y le habló del pecado  Génesis 4 - 5-7.mp4";
        assert_eq!(
            job_file_name(strip_mp4(download), "deck"),
            "04-02-Caín se enojó - Dios le preguntó y le habló del pecado  Génesis 4 - 5-7"
        );
        assert_eq!(
            safe_name("Historias de la Biblia: Génesis (español)", "_미분류"),
            "Historias de la Biblia -  Génesis (español)"
        );
        let long = "가".repeat(120);
        let name = job_file_name(&long, "deck");
        assert!(name.len() <= 200 && name.chars().all(|c| c == '가'));
        assert_eq!(job_file_name("a/b:c", "deck"), "ab - c");
    }

    #[test]
    fn accepts_only_plain_app_server_urls() {
        let job = |server: &str| Job {
            id: String::new(),
            deck_id: "deck".into(),
            series: None,
            series_title: None,
            title: None,
            download_name: None,
            test_seconds: None,
            captions: None,
            footage: None,
            render_tool: Some("job".into()),
            app_server: Some(server.into()),
        };
        assert_eq!(
            app_server(&job("http://mac.example.invalid:8789/")).unwrap(),
            "http://mac.example.invalid:8789"
        );
        for bad in [
            "file:///etc",
            "http://user:pw@host:1",
            "not a url",
            "http://h/?q=1",
        ] {
            assert!(app_server(&job(bad)).is_err(), "{bad}");
        }
    }
}
