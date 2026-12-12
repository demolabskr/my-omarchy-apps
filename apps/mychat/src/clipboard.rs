use crate::Result;
use std::{
    env,
    ffi::OsString,
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

const URI_LIST: &str = "text/uri-list";
const GNOME_FILES: &str = "x-special/gnome-copied-files";

pub fn watch(exe: &Path, nested: &Path) -> Vec<Child> {
    [URI_LIST, GNOME_FILES]
        .into_iter()
        .filter_map(|mime| {
            Command::new("wl-paste")
                .args(["--no-newline", "--type", mime, "--watch"])
                .arg(exe)
                .arg("--file-clipboard")
                .arg(nested)
                .stdin(Stdio::null())
                .spawn()
                .ok()
        })
        .collect()
}

pub fn forward(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let display = args.next().ok_or("Missing nested Wayland display")?;
    if env::var("CLIPBOARD_STATE").as_deref() != Ok("data") {
        return Ok(());
    }
    let mut bytes = Vec::new();
    io::stdin().take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Ok(());
    }
    let text = std::str::from_utf8(&bytes)?;
    // GNOME and KDE can supply different clipboard formats. Publish local
    // file URLs using the common Wayland format expected by the chat apps.
    let urls: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("file:///"))
        .collect();
    if urls.is_empty() {
        return Ok(());
    }
    let mut copy = Command::new("wl-copy")
        .args(["--type", URI_LIST])
        .env_remove("WAYLAND_SOCKET")
        .env("WAYLAND_DISPLAY", display)
        .stdin(Stdio::piped())
        .spawn()?;
    let result = copy
        .stdin
        .take()
        .unwrap()
        .write_all((urls.join("\r\n") + "\r\n").as_bytes());
    let status = copy.wait()?;
    result?;
    if !status.success() {
        return Err("Could not share copied files with MyChat".into());
    }
    Ok(())
}
