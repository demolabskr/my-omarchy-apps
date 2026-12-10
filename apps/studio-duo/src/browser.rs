use crate::accounts::{Accounts, Channel, ensure_private_directory};
use crate::native::{
    gdk_display_get_default, gdk_x11_display_error_trap_pop_ignored,
    gdk_x11_display_error_trap_push, gdk_x11_display_get_xdisplay,
};
use std::collections::BTreeSet;
use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub type WindowId = c_ulong;
const ZERO: WindowId = 0;
const CL_SCAN_INTERVAL: Duration = Duration::from_millis(120);

#[link(name = "X11")]
unsafe extern "C" {
    fn XFlush(display: *mut c_void) -> c_int;
    fn XInternAtom(
        display: *mut c_void,
        name: *const std::ffi::c_char,
        only_if_exists: c_int,
    ) -> c_ulong;
    fn XSendEvent(
        display: *mut c_void,
        window: WindowId,
        propagate: c_int,
        mask: c_long,
        event: *mut ClientMessage,
    ) -> c_int;
}

#[repr(C)]
struct ClientMessage {
    event_type: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut c_void,
    window: WindowId,
    message_type: c_ulong,
    format: c_int,
    data: [c_long; 5],
    // XSendEvent takes an XEvent union, which can also contain larger event records.
    padding: [c_long; 24],
}

pub fn close(window: WindowId) {
    if window == ZERO {
        return;
    }
    unsafe {
        let gdk_display = gdk_display_get_default();
        if gdk_display.is_null() {
            return;
        }
        let display = gdk_x11_display_get_xdisplay(gdk_display);
        gdk_x11_display_error_trap_push(gdk_display);
        let mut event = ClientMessage {
            event_type: 33,
            serial: 0,
            send_event: 1,
            display,
            window,
            message_type: XInternAtom(display, c"WM_PROTOCOLS".as_ptr(), 0),
            format: 32,
            data: [
                XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0) as c_long,
                0,
                0,
                0,
                0,
            ],
            padding: [0; 24],
        };
        XSendEvent(display, window, 0, 0, &mut event);
        XFlush(display);
        gdk_x11_display_error_trap_pop_ignored(gdk_display);
    }
}

fn x_windows() -> io::Result<BTreeSet<WindowId>> {
    let output = Command::new("xprop")
        .args(["-root", "_NET_CLIENT_LIST"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("XWayland is unavailable"));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .split(|character: char| character.is_whitespace() || character == ',')
        .filter_map(|part| WindowId::from_str_radix(part.strip_prefix("0x")?, 16).ok())
        .collect())
}

fn belongs_to(window: WindowId, pid: c_uint) -> bool {
    let Ok(output) = Command::new("xprop")
        .args(["-id", &format!("{window:#x}"), "_NET_WM_PID", "WM_CLASS"])
        .output()
    else {
        return false;
    };
    let output = String::from_utf8_lossy(&output.stdout);
    let owns_window = output.lines().any(|line| {
        line.starts_with("_NET_WM_PID")
            && line
                .rsplit_once('=')
                .and_then(|(_, raw)| raw.trim().parse::<c_uint>().ok())
                == Some(pid)
    });
    owns_window
        && output
            .lines()
            .any(|line| line.starts_with("WM_CLASS") && line.contains("studio.youtube.com"))
}

fn launch(profile: &Path, url: &str) -> io::Result<()> {
    let program = ["/opt/google/chrome/google-chrome", "/usr/bin/chromium"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Chrome or Chromium is required"))?;
    ensure_private_directory(profile)?;
    let mut profile_argument = std::ffi::OsString::from("--user-data-dir=");
    profile_argument.push(profile);
    let mut child = Command::new(program)
        .args([
            "--ozone-platform=x11",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-mode",
        ])
        .arg(profile_argument)
        .arg(format!("--app={url}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn profile_pid(profile: &Path) -> Option<c_uint> {
    let lock = std::fs::read_link(profile.join("SingletonLock")).ok()?;
    lock.to_str()?.rsplit_once('-')?.1.parse().ok()
}

fn eval(lua: &str) -> io::Result<()> {
    let output = Command::new("hyprctl").args(["eval", lua]).output()?;
    if output.status.success() && output.stdout.trim_ascii() == b"ok" {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Hyprland: {}",
            String::from_utf8_lossy(&output.stdout).trim()
        )))
    }
}

pub fn present_workspace() -> io::Result<()> {
    eval(
        r#"
if hl.plugin and hl.plugin.hyprbars then
  hl.window_rule({ name = "studio-duo-native-frame", match = { class = "^[lL]ocal[.]studio-duo[.]App$" }, ["hyprbars:no_bar"] = true })
end
hl.dispatch(hl.dsp.focus({ workspace = "name:studio-duo" }))
hl.dispatch(hl.dsp.window.move({ workspace = "name:studio-duo", follow = true, window = "title:^YouTube Studio Duo$" }))
"#,
    )
}

fn old_wayland_windows(pid: c_uint) -> io::Result<Vec<String>> {
    let output = Command::new("hyprctl").args(["-j", "clients"]).output()?;
    if !output.status.success() {
        return Err(io::Error::other("Hyprland is unavailable"));
    }
    let mut filter = Command::new("jq")
        .args([
            "-r",
            "--argjson",
            "pid",
            &pid.to_string(),
            r#".[] | select(.pid == $pid and (.xwayland == false)
                and ((.tags // []) | any(startswith("studio-duo-channel-"))))
                | .address"#,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let write = filter.stdin.take().unwrap().write_all(&output.stdout);
    let output = filter.wait_with_output()?;
    write?;
    if !output.status.success() {
        return Err(io::Error::other("Could not find previous Studio windows"));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|address| {
            address.strip_prefix("0x").is_some_and(|hex| {
                !hex.is_empty() && hex.bytes().all(|part| part.is_ascii_hexdigit())
            })
        })
        .map(str::to_owned)
        .collect())
}

fn migrate_legacy_profile(profile: &Path) -> io::Result<()> {
    let Some(pid) = profile_pid(profile) else {
        return Ok(());
    };
    let windows = old_wayland_windows(pid)?;
    if windows.is_empty() {
        return Ok(());
    }
    for address in windows {
        eval(&format!(
            r#"hl.dispatch(hl.dsp.window.close({{ window = "address:{address}" }}))"#
        ))?;
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    while profile_pid(profile) == Some(pid) {
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "Close the previous Studio windows and choose Reopen",
            ));
        }
        thread::sleep(CL_SCAN_INTERVAL);
    }
    Ok(())
}

pub fn open_channel(root: &Path, channel: &Channel) -> io::Result<WindowId> {
    let profile = Accounts::profile(root, channel.profile);
    migrate_legacy_profile(&profile)?;
    let before = x_windows()?;
    launch(&profile, &channel.url)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(pid) = profile_pid(&profile)
            && let Some(id) = x_windows()?
                .difference(&before)
                .copied()
                .find(|id| belongs_to(*id, pid))
        {
            return Ok(id);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Studio browser did not open",
            ));
        }
        thread::sleep(CL_SCAN_INTERVAL);
    }
}
