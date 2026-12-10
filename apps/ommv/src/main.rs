//! OMMV 실행 파일.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    env_logger::init();
    ommv::claim_single_instance();
    run_app(
        AppSource::Rust(Root::of::<ommv::App>().tokens(ommv::theme_tokens())),
        AppOptions {
            title: ommv::APP_NAME.to_owned(),
            app_id: ommv::APP_ID.to_owned(),
            size: (1100, 800),
            ..Default::default()
        },
    )
}

#[cfg(target_os = "linux")]
fn main() -> nsh_platform_linux::gtk4::glib::ExitCode {
    env_logger::init();
    ommv::win::run()
}
