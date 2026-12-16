//! OMMV (oh-my-md-viewer) — NSH 로 만든 Markdown 뷰어.

#![cfg(any(windows, target_os = "linux"))]

mod app;
#[cfg(windows)]
mod copybtn;
#[cfg(target_os = "linux")]
#[path = "linux/copybtn.rs"]
mod copybtn;
pub mod doc;
pub mod prefs;
#[cfg(target_os = "linux")]
#[path = "linux/pdf.rs"]
mod pdf;
#[cfg(windows)]
mod single;
#[cfg(target_os = "linux")]
#[path = "linux/single.rs"]
mod single;
mod table;
mod tex;
mod web;
#[cfg(windows)]
pub mod win;
#[cfg(target_os = "linux")]
#[path = "linux/win.rs"]
pub mod win;

use std::{path::PathBuf, sync::OnceLock};

pub use app::App;

use nsh_core::prelude::*;

/// `nsh package` 가 앱의 UI 모음으로 찾는 곳 (루트 컴포넌트를 등록한다).
#[native_module("ommv/native")]
fn native(registry: &mut Registry) {
    // 창을 만들기 전에 불리므로, 이미 뜬 뷰어가 있으면 여기서 파일을 넘기고 끝난다
    #[cfg(windows)]
    single::claim_or_exit(&launch_files());
    registry.register::<App>();
}

/// `cargo run` 으로 띄울 때(main.rs)도 이미 뜬 뷰어가 있으면 파일을 넘기고 끝낸다.
pub fn claim_single_instance() {
    #[cfg(windows)]
    single::claim_or_exit(&launch_files());
}

pub const APP_NAME: &str = "OMMV";
pub const APP_ID: &str = "com.github.demolabskr.ommv";

static LAUNCH_FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// 실행 인자에서 열 Markdown 파일들을 고른다 (`ommv.exe a.md b.md`).
fn pick_launch_files(args: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    args.filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| doc::absolute(&a))
        .filter(|p| doc::is_markdown(p) && p.is_file())
        .collect()
}

/// 처음 열 파일들. `nsh package` 가 만든 실행 파일은 `main.rs` 를 거치지 않으므로,
/// 처음 물을 때 직접 실행 인자(`std::env::args`)를 읽는다.
pub(crate) fn launch_files() -> Vec<PathBuf> {
    LAUNCH_FILES
        .get_or_init(|| pick_launch_files(std::env::args_os().skip(1).map(PathBuf::from)))
        .clone()
}

const THEME_JSON: &str = include_str!("../assets/theme.json");

/// 앱 색상 테마 (GitHub 계열 라이트/다크).
pub fn theme_tokens() -> nsh_core::element::Tokens {
    nsh_base::tokens_of(Some(THEME_JSON)).expect("theme.json is valid")
}
