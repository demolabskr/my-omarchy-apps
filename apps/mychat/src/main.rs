mod clipboard;
mod workspace;

use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
        net::{UnixDatagram, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const DEFAULT_RATIO: u32 = 6667;
const IPC_COMMAND: u32 = 0;
const IPC_SUBSCRIBE: u32 = 2;
const IPC_TREE: u32 = 4;
const WINDOW_EVENT: u32 = 0x8000_0003;
const SHUTDOWN_EVENT: u32 = 0x8000_0006;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Session {
    directory: PathBuf,
    compositor: Option<Child>,
    clipboard: Vec<Child>,
}

impl Drop for Session {
    fn drop(&mut self) {
        for watcher in &mut self.clipboard {
            let _ = watcher.kill();
            let _ = watcher.wait();
        }
        if let Some(compositor) = &mut self.compositor {
            if let Ok((ipc, _)) = sockets(&self.directory) {
                let _ = request(&ipc, IPC_COMMAND, "exit");
            }
            if !matches!(compositor.try_wait(), Ok(Some(_))) {
                let _ = compositor.kill();
            }
            let _ = compositor.wait();
        }
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn paths() -> Result<(PathBuf, PathBuf)> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is missing")?);
    let state =
        env::var_os("XDG_STATE_HOME").map_or_else(|| home.join(".local/state"), PathBuf::from);
    let data =
        env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    Ok((state.join("mychat"), data))
}

fn main() {
    let mut args = env::args_os().skip(1);
    let result = match args.next().as_deref() {
        Some(arg) if arg == "--slack" => workspace::launch_slack(args),
        Some(arg) if arg == "--file-clipboard" => clipboard::forward(args),
        Some(arg) if arg == "--settings" => run(true),
        Some(arg) if arg == "--help" => {
            println!(
                "MyChat — Slack and Telegram inside one Wayland window.\n  --settings  Change the saved Slack workspace"
            );
            Ok(())
        }
        None => run(false),
        Some(_) => Err("Unknown MyChat option. See --help.".into()),
    };
    if let Err(error) = result {
        eprintln!("MyChat: {error}");
        let _ = Command::new("notify-send")
            .args(["마이채팅", &error.to_string()])
            .status();
        std::process::exit(1);
    }
}

fn find_browser(data: &Path) -> Result<String> {
    let default = Command::new("omarchy-cmd-default-browser")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    let name = default.trim();
    let supported = [
        "google-chrome",
        "chromium",
        "brave",
        "microsoft-edge",
        "opera",
        "vivaldi",
        "helium",
    ];
    let mut directories = vec![data.to_path_buf()];
    directories.extend(env::split_paths(
        &env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into()),
    ));
    for desktop in [name, "google-chrome.desktop", "chromium.desktop"] {
        if !supported.iter().any(|prefix| desktop.starts_with(prefix)) {
            continue;
        }
        for dir in &directories {
            if let Ok(entry) = fs::read_to_string(dir.join("applications").join(desktop)) {
                if let Some(executable) = entry
                    .lines()
                    .find_map(|line| line.strip_prefix("Exec="))
                    .and_then(|value| value.split_whitespace().next())
                {
                    return Ok(executable.to_owned());
                }
                break;
            }
        }
    }
    Err("Slack에 사용할 Chromium 계열 브라우저를 찾을 수 없습니다.".into())
}

fn telegram_is_running() -> bool {
    let uid = unsafe { libc::geteuid() };
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let path = entry.path();
            entry
                .file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
                && path.metadata().is_ok_and(|metadata| metadata.uid() == uid)
                && fs::read_to_string(path.join("comm")).is_ok_and(|name| {
                    matches!(
                        name.trim().to_ascii_lowercase().as_str(),
                        "telegram" | "telegram-desktop"
                    )
                })
        })
}

fn run(settings: bool) -> Result<()> {
    let (state, data) = paths()?;
    let runtime =
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is missing")?);
    let parent_display =
        PathBuf::from(env::var_os("WAYLAND_DISPLAY").ok_or("Wayland session required")?);
    let parent_display = runtime.join(parent_display);
    let executable = env::current_exe()?;
    let development_shim = executable.with_file_name("libmychat_wl.so");
    let installed_shim = executable
        .parent()
        .ok_or("Executable path is missing")?
        .join("../lib/mychat/libmychat_wl.so");
    let shim = if development_shim.is_file() {
        development_shim
    } else {
        installed_shim
    };
    if !shim.is_file() {
        return Err("MyChat's Wayland library is missing.".into());
    }

    // The kernel releases the lock even if MyChat is interrupted.
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(runtime.join("mychat.lock"))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EWOULDBLOCK) {
            if settings {
                return Err(
                    "워크스페이스를 변경하려면 마이채팅 창을 닫은 뒤 다시 선택해 주세요.".into(),
                );
            }
            let _ = Command::new("hyprctl")
                .args(["dispatch", "focuswindow", "class:^(mychat)$"])
                .output();
            return Ok(());
        }
        return Err(error.into());
    }

    if telegram_is_running() {
        return Err(
            "텔레그램 메뉴에서 텔레그램을 완전히 종료한 뒤 마이채팅을 다시 열어 주세요.".into(),
        );
    }
    let browser = find_browser(&data)?;
    fs::create_dir_all(&state)?;
    let directory = runtime.join(format!("mychat-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&directory)?;
    let mut session = Session {
        directory,
        compositor: None,
        clipboard: Vec::new(),
    };
    let resize_path = session.directory.join("resize");
    let resize_queue = UnixDatagram::bind(&resize_path)?;
    resize_queue.set_nonblocking(true)?;

    let sway_config = session.directory.join("sway.conf");
    fs::write(&sway_config, sway_config_text())?;
    let log = fs::File::create(session.directory.join("sway.log"))?;
    // The packaged Sway executable has file capabilities, which cause the
    // loader to discard LD_PRELOAD. Use its ordinary, unprivileged entry point.
    let loader = fs::read_to_string("/proc/self/maps")?
        .lines()
        .filter_map(|line| line.split_whitespace().nth(5))
        .find(|path| path.starts_with('/') && path.contains("/ld-linux-"))
        .map(PathBuf::from)
        .ok_or("The glibc dynamic loader could not be located.")?;
    let mut compositor = Command::new(loader);
    compositor
        .arg("--preload")
        .arg(shim)
        .arg("/usr/bin/sway")
        .args(["--unsupported-gpu", "--config"])
        .arg(&sway_config)
        .env("XDG_RUNTIME_DIR", &session.directory)
        .env("WAYLAND_DISPLAY", parent_display)
        .env("WLR_BACKENDS", "wayland")
        .env("WLR_WL_OUTPUTS", "1")
        .env("MYCHAT_RESIZE_SOCKET", resize_path)
        .env_remove("SWAYSOCK")
        .env_remove("I3SOCK")
        .stdout(Stdio::null())
        .stderr(log);
    let parent = unsafe { libc::getpid() };
    unsafe {
        compositor.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    session.compositor = Some(compositor.spawn()?);

    let (ipc, display) = wait_for_sway(&mut session)?;
    session.clipboard = clipboard::watch(&executable, &display);
    // The desktop input method must register this nested Wayland socket
    // before clients can use its text-input protocol.
    let _ = Command::new("busctl")
        .args([
            "--user",
            "--timeout=2s",
            "call",
            "org.fcitx.Fcitx5",
            "/controller",
            "org.fcitx.Fcitx.Controller1",
            "OpenWaylandConnection",
            "s",
        ])
        .arg(&display)
        .output();
    let mut events = UnixStream::connect(&ipc)?;
    send(&mut events, IPC_SUBSCRIBE, r#"["window","shutdown"]"#)?;
    let (_, subscribed) = receive(&mut events)?;
    if subscribed["success"] != true {
        return Err("Sway event subscription failed.".into());
    }

    let mut slack_command = Command::new(executable);
    slack_command
        .arg("--slack")
        .arg(browser)
        .arg(&state)
        .env("WAYLAND_DISPLAY", &display)
        .env("GDK_BACKEND", "wayland")
        .env_remove("DISPLAY");
    if settings {
        slack_command.arg("--settings");
    }
    let mut slack = slack_command.spawn()?;
    let mut telegram = Command::new("Telegram")
        .env("WAYLAND_DISPLAY", display)
        .env("QT_QPA_PLATFORM", "wayland")
        .env_remove("DISPLAY")
        .spawn()?;

    let ratio_file = state.join("split");
    let result = manage(
        &ipc,
        &mut events,
        &resize_queue,
        &ratio_file,
        &mut slack,
        &mut telegram,
    );
    drop(session);
    // Telegram and Chromium get EOF on their own Wayland connection.
    let _ = telegram.try_wait();
    let _ = slack.try_wait();
    result
}

fn sway_config_text() -> &'static str {
    r#"
xwayland disable
default_orientation horizontal
default_border pixel 5
default_floating_border normal 2
hide_edge_borders smart
tiling_drag disable
focus_follows_mouse no
workspace mychat
bindsym Ctrl+Shift+q exit
"#
}

fn sockets(directory: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let mut ipc = None;
    let mut display = None;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_socket() {
            continue;
        }
        let name = entry.file_name();
        if name.as_encoded_bytes().starts_with(b"sway-ipc.") {
            ipc = Some(entry.path());
        } else if name.as_encoded_bytes().starts_with(b"wayland-") {
            display = Some(entry.path());
        }
    }
    ipc.zip(display)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Sway sockets not ready"))
}

fn wait_for_sway(session: &mut Session) -> Result<(PathBuf, PathBuf)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok((ipc, display)) = sockets(&session.directory)
            && UnixStream::connect(&ipc).is_ok()
        {
            return Ok((ipc, display));
        }
        if session.compositor.as_mut().unwrap().try_wait()?.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(40));
    }
    let log = fs::read_to_string(session.directory.join("sway.log")).unwrap_or_default();
    Err(format!("마이채팅 창을 열 수 없습니다. {log}").into())
}

fn send(socket: &mut UnixStream, kind: u32, body: &str) -> io::Result<()> {
    socket.write_all(b"i3-ipc")?;
    socket.write_all(&(body.len() as u32).to_le_bytes())?;
    socket.write_all(&kind.to_le_bytes())?;
    socket.write_all(body.as_bytes())
}

fn receive(socket: &mut UnixStream) -> Result<(u32, Value)> {
    let mut header = [0; 14];
    socket.read_exact(&mut header)?;
    if &header[..6] != b"i3-ipc" {
        return Err("Invalid Sway IPC header".into());
    }
    let len = u32::from_le_bytes(header[6..10].try_into()?) as usize;
    let kind = u32::from_le_bytes(header[10..].try_into()?);
    if len > 8 * 1024 * 1024 {
        return Err("Sway IPC message too large".into());
    }
    let mut bytes = vec![0; len];
    socket.read_exact(&mut bytes)?;
    Ok((kind, serde_json::from_slice(&bytes)?))
}

fn request(ipc: &Path, kind: u32, body: &str) -> Result<Value> {
    let mut socket = UnixStream::connect(ipc)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    send(&mut socket, kind, body)?;
    Ok(receive(&mut socket)?.1)
}

fn command(ipc: &Path, body: &str) -> Result<()> {
    let response = request(ipc, IPC_COMMAND, body)?;
    if response
        .as_array()
        .is_some_and(|entries| entries.iter().all(|entry| entry["success"] == true))
    {
        return Ok(());
    }
    Err(format!("Sway rejected {body}: {response}").into())
}

#[derive(Debug)]
struct Pane {
    id: u64,
    x: i64,
    width: u32,
}

fn main_panes(tree: &Value, slack_pid: u32, telegram_pid: u32) -> (Option<Pane>, Option<Pane>) {
    fn walk(
        node: &Value,
        slack_pid: u32,
        telegram_pid: u32,
        panes: &mut (Option<Pane>, Option<Pane>),
    ) {
        if let (Some(app), Some(id), Some(x), Some(width)) = (
            node["app_id"].as_str(),
            node["id"].as_u64(),
            node["rect"]["x"].as_i64(),
            node["rect"]["width"].as_u64(),
        ) {
            let pid = node["pid"].as_u64();
            let app = app.to_ascii_lowercase();
            let pane = Pane {
                id,
                x,
                width: width as u32,
            };
            if panes.1.is_none() && (pid == Some(telegram_pid.into()) || app.contains("telegram")) {
                panes.1 = Some(pane);
            } else if panes.0.is_none()
                && (pid == Some(slack_pid.into())
                    || app.contains("slack")
                    || app.contains("chrome")
                    || app.contains("chromium")
                    || app.contains("brave"))
            {
                panes.0 = Some(pane);
            }
        }
        if let Some(children) = node["nodes"].as_array() {
            for child in children {
                walk(child, slack_pid, telegram_pid, panes);
            }
        }
    }
    let mut panes = (None, None);
    walk(tree, slack_pid, telegram_pid, &mut panes);
    panes
}

fn read_ratio(path: &Path) -> u32 {
    fs::read_to_string(path)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|ratio| (1..10_000).contains(ratio))
        .unwrap_or(DEFAULT_RATIO)
}

fn write_ratio(path: &Path, ratio: u32) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, format!("{ratio}\n"))?;
    fs::rename(temporary, path)
}

fn manage(
    ipc: &Path,
    events: &mut UnixStream,
    resize_queue: &UnixDatagram,
    ratio_file: &Path,
    slack: &mut Child,
    telegram: &mut Child,
) -> Result<()> {
    let mut ratio = read_ratio(ratio_file);
    let mut placed = None;
    let mut save_at = None;
    let mut startup = Some(Instant::now() + Duration::from_secs(35));
    loop {
        let mut fds = [
            libc::pollfd {
                fd: events.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: resize_queue.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let timeout =
            [save_at, startup]
                .into_iter()
                .flatten()
                .min()
                .map_or(-1, |deadline: Instant| {
                    deadline
                        .saturating_duration_since(Instant::now())
                        .as_millis()
                        .min(i32::MAX as u128) as i32
                });
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) } < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.into());
        }
        let now = Instant::now();
        if fds[0].revents & libc::POLLIN != 0 {
            match receive(events) {
                Ok((SHUTDOWN_EVENT, _)) => return Ok(()),
                Ok((WINDOW_EVENT, event))
                    if matches!(event["change"].as_str(), Some("new" | "close")) =>
                {
                    let tree = request(ipc, IPC_TREE, "")?;
                    match main_panes(&tree, slack.id(), telegram.id()) {
                        (Some(left), Some(right)) if placed != Some((left.id, right.id)) => {
                            if left.x > right.x {
                                command(
                                    ipc,
                                    &format!(
                                        "[con_id={}] swap container with con_id {}",
                                        left.id, right.id
                                    ),
                                )?;
                            }
                            let width = ((u64::from(left.width + right.width) * u64::from(ratio)
                                + 5000)
                                / 10000)
                                .max(1);
                            command(
                                ipc,
                                &format!("[con_id={}] resize set width {width} px", left.id),
                            )?;
                            placed = Some((left.id, right.id));
                            startup = None;
                        }
                        (Some(_), Some(_)) => {
                            if event["change"] == "new"
                                && let Some(id) = event["container"]["id"].as_u64()
                                && placed.is_some_and(|(left, right)| id != left && id != right)
                            {
                                command(ipc, &format!("[con_id={id}] floating enable"))?;
                            }
                        }
                        (None, None) if placed.is_some() => return Ok(()),
                        _ => {}
                    }
                }
                Ok(_) => {}
                Err(error)
                    if error
                        .downcast_ref::<io::Error>()
                        .is_some_and(|err| err.kind() == io::ErrorKind::UnexpectedEof) =>
                {
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        } else if fds[0].revents != 0 {
            return Ok(());
        }
        if fds[1].revents & libc::POLLIN != 0 {
            while resize_queue.recv(&mut [0; 16]).is_ok() {}
            save_at = Some(now + Duration::from_millis(180));
        }
        if save_at.is_some_and(|deadline| deadline <= now) {
            let tree = request(ipc, IPC_TREE, "")?;
            if let (Some(left), Some(right)) = main_panes(&tree, slack.id(), telegram.id())
                && placed == Some((left.id, right.id))
                && left.width > 0
                && right.width > 0
            {
                ratio = ((u64::from(left.width) * 10_000 + u64::from(left.width + right.width) / 2)
                    / u64::from(left.width + right.width)) as u32;
                write_ratio(ratio_file, ratio)?;
            }
            save_at = None;
        }
        if startup.is_some_and(|deadline| deadline <= now) {
            return Err("Slack이나 텔레그램 창이 열리지 않았습니다. 텔레그램이 다른 창에서 실행 중인지 확인해 주세요.".into());
        }
        let _ = slack.try_wait();
        let _ = telegram.try_wait();
    }
}
