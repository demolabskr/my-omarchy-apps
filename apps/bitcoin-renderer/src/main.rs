mod api;
mod render;

use api::Api;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use url::Url;

type AnyResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    server: Url,
    save_root: Option<PathBuf>,
    #[serde(default = "worker_id")]
    worker_id: String,
    #[serde(default)]
    target: Target,
    #[serde(default)]
    require_gpu: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Target {
    #[default]
    Omarchy,
    Windows,
}

impl Target {
    fn platform(&self) -> &'static str {
        match self {
            Self::Omarchy => "linux",
            Self::Windows => "windows", // The Mac API uses this legacy queue key.
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Omarchy => "Omarchy",
            Self::Windows => "업무용 오마키",
        }
    }
}

fn worker_id() -> String {
    "bitcoin-renderer".into()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    deck_id: String,
    series: Option<String>,
    series_title: Option<String>,
    title: Option<String>,
    download_name: Option<String>,
    test_seconds: Option<f64>,
    captions: Option<bool>,
    footage: Option<String>,
    /// "job": run the job's own tools/render-deck.mjs (e.g. bible-story relays).
    render_tool: Option<String>,
    /// Server that serves the job's decks to its render tool.
    app_server: Option<String>,
}

#[derive(Deserialize)]
struct Poll {
    job: Option<Job>,
    #[serde(default)]
    cancel: bool,
}

fn xdg_dir(var: &str, default: &str) -> AnyResult<PathBuf> {
    let path = env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let root = match path {
        Some(path) => path,
        None => {
            PathBuf::from(env::var_os("HOME").ok_or("HOME이 설정되어 있지 않습니다")?).join(default)
        }
    };
    Ok(root.join("bitcoin-renderer"))
}

fn checked_path(value: &str) -> AnyResult<&Path> {
    if value.contains(['\\', ':', '\0'])
        || value
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("서버가 올바르지 않은 파일 경로를 보냈습니다".into());
    }
    Ok(Path::new(value))
}

fn load_config() -> AnyResult<Config> {
    let path = xdg_dir("XDG_CONFIG_HOME", ".config")?.join("renderer.json");
    let config: Config = serde_json::from_slice(&fs::read(&path).map_err(|err| {
        format!(
            "{}: {err}. README의 서버 설정을 확인하세요.",
            path.display()
        )
    })?)?;
    if !matches!(config.server.scheme(), "http" | "https")
        || config.server.host().is_none()
        || !config.server.username().is_empty()
        || config.server.password().is_some()
        || config.server.path() != "/"
        || config.server.query().is_some()
        || config.server.fragment().is_some()
    {
        return Err("server에 맥의 HTTP(S) 서버 주소만 입력하세요".into());
    }
    Ok(config)
}

fn poll(api: &Api, config: &Config, busy: Option<&str>, free: bool) -> AnyResult<Poll> {
    api.post(
        "worker/poll",
        json!({
            "worker": { "id": config.worker_id, "name": "비트코인 렌더러",
                "version": env!("CARGO_PKG_VERSION"), "platform": config.target.platform() },
            "busy": busy, "busyJobs": busy.into_iter().collect::<Vec<_>>(),
            "freeSlots": usize::from(free), "updating": !free,
        }),
    )
}

fn worker(api: &Api, config: &Config, once: bool) -> AnyResult<()> {
    let state = xdg_dir("XDG_STATE_HOME", ".local/state")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&state)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("worker.lock"))?;
    lock.try_lock().map_err(|_| "이미 렌더러가 실행 중입니다")?;
    let output = match &config.save_root {
        Some(path) if path.is_absolute() => path.clone(),
        Some(_) => return Err("saveRoot는 절대 경로여야 합니다".into()),
        None => match Command::new("xdg-user-dir").arg("VIDEOS").output() {
            Ok(output) if output.status.success() => {
                let videos =
                    PathBuf::from(String::from_utf8(output.stdout)?.trim_end_matches('\n'));
                if !videos.is_absolute() {
                    return Err("비디오 폴더의 절대 경로를 확인할 수 없습니다".into());
                }
                videos.join("비트코인")
            }
            _ => PathBuf::from(env::var_os("HOME").ok_or("HOME이 설정되어 있지 않습니다")?)
                .join("Videos")
                .join("비트코인"),
        },
    };
    let work_root = output.join(render::WORK_FOLDER);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&work_root)?;
    if !Path::new("/usr/bin/node").is_file() {
        return Err("시스템 Node.js를 찾을 수 없습니다: /usr/bin/node".into());
    }
    for tool in ["curl", "ffmpeg", "ffprobe"] {
        if !env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .any(|dir| dir.join(tool).is_file())
        {
            return Err(format!("필수 프로그램을 찾을 수 없습니다: {tool}").into());
        }
    }

    let mut connected = false;
    while !STOP.load(Ordering::Relaxed) {
        match poll(api, config, None, true) {
            Ok(reply) => {
                if !connected {
                    println!("맥 서버 연결됨 · {} 작업 대기 중", config.target.label());
                    connected = true;
                }
                if let Some(job) = reply.job {
                    let status = render::process(api, config, &job, &work_root, &output);
                    if let Err(err) = status {
                        eprintln!("작업 실패: {err}");
                        if once {
                            return Err(err);
                        }
                    }
                    if once {
                        break;
                    }
                } else if once {
                    println!("대기 중인 작업이 없습니다");
                    break;
                }
            }
            Err(err) => {
                if once {
                    return Err(err);
                }
                eprintln!("맥 서버 연결 실패: {err}");
                connected = false;
            }
        }
        thread::sleep(Duration::from_secs(5));
    }
    Ok(())
}

fn run() -> AnyResult<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(args.as_slice(), ["--help"] | ["-h"]) {
        println!(
            "비트코인 렌더러\n\n  bitcoin-renderer [run|once|check]\n  bitcoin-renderer backup <덱 ID> <MP4> [작업 ID]"
        );
        return Ok(());
    }
    let config = load_config()?;
    let api = Api(config.server.clone());
    match args.as_slice() {
        [] | ["run"] => worker(&api, &config, false),
        ["once"] => worker(&api, &config, true),
        ["check"] => {
            let platform = config.target.platform();
            let reply: Value = api.get(&format!("worker?platform={platform}"))?;
            if reply["platform"] != platform {
                return Err(format!(
                    "맥 서버가 {} 대기열을 제공하지 않습니다",
                    config.target.label()
                )
                .into());
            }
            println!(
                "맥 서버 연결 확인 · {} 대기열 사용 가능",
                config.target.label()
            );
            Ok(())
        }
        ["backup", deck, file] | ["backup", deck, file, _] => {
            let reply = api.backup(deck, args.get(3).copied(), Path::new(file))?;
            println!("맥 백업 완료: {}", reply["file"].as_str().unwrap_or(deck));
            Ok(())
        }
        _ => Err("지원하는 명령은 --help에서 확인하세요".into()),
    }
}

fn main() -> std::process::ExitCode {
    unsafe {
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("비트코인 렌더러: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}
