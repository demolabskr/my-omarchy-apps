use crate::Result;
use gtk4::{self as gtk, prelude::*};
use std::{
    cell::RefCell, ffi::OsString, fs, os::unix::process::CommandExt, path::PathBuf,
    process::Command, rc::Rc,
};

const FORM_ID: &str = "local.mychat.SlackWorkspace";
const INVALID: &str = "Slack 주소 또는 워크스페이스 이름을 입력해 주세요.";

pub fn launch_slack(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let browser = args.next().ok_or("Slack browser is missing")?;
    let state = PathBuf::from(args.next().ok_or("Slack state directory is missing")?);
    let edit = args.next().is_some_and(|arg| arg == "--settings");
    let saved_path = state.join("workspace");
    let saved = fs::read_to_string(&saved_path)
        .ok()
        .and_then(|address| workspace_url(&address));
    let mut selected = None;
    if edit || saved.is_none() {
        selected = prompt(saved.as_deref());
        if let Some(address) = &selected {
            let staged = state.join("workspace.tmp");
            fs::write(&staged, format!("{address}\n"))?;
            fs::rename(staged, saved_path)?;
        }
    }
    let Some(address) = selected.or(saved) else {
        return Ok(());
    };
    let mut profile = OsString::from("--user-data-dir=");
    profile.push(state.join("slack-profile"));
    // The nested compositor has no Fcitx Wayland frontend. Use its GTK
    // module to reach the desktop input method through the session bus.
    Err(Command::new(browser)
        .env("GTK_IM_MODULE", "fcitx")
        .args([
            "--ozone-platform=wayland",
            "--gtk-version=4",
            "--class=mychat-slack",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-mode",
        ])
        .arg(format!("--app={address}"))
        .arg(profile)
        .exec()
        .into())
}

// Only a Slack workspace host is used. Paths from copied channel links are
// discarded so the saved setting opens the workspace itself.
fn workspace_url(input: &str) -> Option<String> {
    let address = input.trim().to_ascii_lowercase();
    let host = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .unwrap_or(&address)
        .split(['/', '?', '#'])
        .next()?;
    let workspace = host.strip_suffix(".slack.com").unwrap_or(host);
    if workspace.is_empty()
        || workspace.len() > 200
        || !workspace.split('.').all(valid_label)
        || (!host.ends_with(".slack.com") && workspace.contains('.'))
    {
        return None;
    }
    Some(format!("https://{workspace}.slack.com/"))
}

fn valid_label(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 63
        && !part.starts_with('-')
        && !part.ends_with('-')
        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn prompt(saved: Option<&str>) -> Option<String> {
    let selected = Rc::new(RefCell::new(None));
    let app = gtk::Application::builder()
        .application_id(FORM_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let reply = Rc::clone(&selected);
    let saved = saved.unwrap_or_default().to_owned();

    app.connect_activate(move |app| {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Slack 워크스페이스")
            .default_width(460)
            .default_height(360)
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .margin_top(28)
            .margin_bottom(28)
            .margin_start(28)
            .margin_end(28)
            .valign(gtk::Align::Center)
            .build();
        let title = gtk::Label::builder()
            .label("Slack 워크스페이스")
            .xalign(0.0)
            .wrap(true)
            .build();
        title.add_css_class("title-2");
        let entry = gtk::Entry::builder()
            .placeholder_text("예: my-team.slack.com")
            .input_purpose(gtk::InputPurpose::Url)
            .text(&saved)
            .build();
        entry.set_hexpand(true);
        let error = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .build();
        error.add_css_class("error");
        let connect = gtk::Button::with_label("연결");
        connect.set_halign(gtk::Align::Start);
        connect.add_css_class("suggested-action");

        let status = error.clone();
        let close = window.downgrade();
        let reply = Rc::clone(&reply);
        let submit = move |entry: &gtk::Entry| {
            if let Some(address) = workspace_url(entry.text().as_str()) {
                *reply.borrow_mut() = Some(address);
                if let Some(window) = close.upgrade() {
                    window.close();
                }
            } else {
                error.set_text(INVALID);
                error.set_visible(true);
                entry.grab_focus();
            }
        };
        content.append(&title);
        content.append(&entry);
        content.append(&status);
        content.append(&connect);
        let entry_for_button = entry.clone();
        let submit = Rc::new(submit);
        let enter = Rc::clone(&submit);
        entry.connect_activate(move |entry| enter(entry));
        connect.connect_clicked(move |_| submit(&entry_for_button));
        window.set_child(Some(&content));
        window.present();
        entry.grab_focus();
    });
    app.run_with_args::<&str>(&[]);
    selected.take()
}

#[cfg(test)]
mod tests {
    use super::workspace_url;

    #[test]
    fn accepts_workspace_names_and_slack_links() {
        assert_eq!(
            workspace_url("  My-Team  ").as_deref(),
            Some("https://my-team.slack.com/")
        );
        assert_eq!(
            workspace_url("https://team.slack.com/archives/C123?foo=bar").as_deref(),
            Some("https://team.slack.com/")
        );
    }

    #[test]
    fn rejects_non_workspace_addresses() {
        for input in [
            "",
            "example.org",
            "team.slack.com.example.org",
            "https://example.invalid%40team.slack.com",
            "https://team.slack.com:8443",
            "--test",
        ] {
            assert_eq!(workspace_url(input), None, "{input}");
        }
    }
}
