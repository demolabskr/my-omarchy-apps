//! 환경설정 (`%APPDATA%\OMMV\prefs.json`).

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Width {
    Narrow,
    Medium,
    Wide,
    #[default]
    Full,
}

impl Width {
    pub const ALL: [Width; 4] = [Width::Narrow, Width::Medium, Width::Wide, Width::Full];

    pub fn label(self) -> &'static str {
        match self {
            Width::Narrow => "좁게",
            Width::Medium => "보통",
            Width::Wide => "넓게",
            Width::Full => "전체",
        }
    }

    /// 본문 최대 너비 (pt). `None` 이면 제한 없음.
    pub fn max_points(self) -> Option<f32> {
        match self {
            Width::Narrow => Some(720.0),
            Width::Medium => Some(920.0),
            Width::Wide => Some(1240.0),
            Width::Full => None,
        }
    }
}

/// 마지막 창 위치. 모두 화면 픽셀 단위.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 지금의 설정 형식 번호.
const LAYOUT: u32 = 1;
const DEFAULT_TOC_WIDTH: f32 = 196.0;
const MIN_TOC_WIDTH: f32 = 120.0;
const MAX_TOC_WIDTH: f32 = 420.0;

pub fn clamp_toc_width(width: f32) -> f32 {
    width.clamp(MIN_TOC_WIDTH, MAX_TOC_WIDTH)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    pub toc: bool,
    pub toc_width: f32,
    pub width: Width,
    /// 확대 단계 (0.5 단위, -3 ~ 5).
    pub zoom: f32,
    /// 마지막 일반(최대화 아님) 창 크기·위치.
    pub bounds: Option<Rect>,
    /// 마지막으로 있던 모니터.
    pub display: Option<Rect>,
    pub recent: Vec<String>,
    /// 설정 형식 번호. 없는(0) 예전 파일은 `migrate` 가 한 번 옮긴다.
    #[serde(default)]
    pub layout: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: Theme::System,
            toc: true,
            toc_width: DEFAULT_TOC_WIDTH,
            width: Width::Full,
            zoom: 0.0,
            bounds: None,
            display: None,
            recent: Vec::new(),
            layout: LAYOUT,
        }
    }
}

impl Prefs {
    /// 글자 크기 배율.
    pub fn scale(&self) -> f32 {
        1.2f32.powf(self.zoom)
    }

    pub fn zoom_by(&mut self, step: f32) {
        self.zoom = (((self.zoom + step) * 2.0).round() / 2.0).clamp(-3.0, 5.0);
    }

    pub fn push_recent(&mut self, path: &str) {
        self.recent.retain(|r| {
            !crate::doc::same_file(std::path::Path::new(r), std::path::Path::new(path))
        });
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(10);
    }
}

fn file() -> PathBuf {
    // 테스트용: OMMV_DATA_DIR 가 있으면 그 폴더에 둔다 (사용 중인 설정을 건드리지 않으려고)
    if let Some(dir) = std::env::var_os("OMMV_DATA_DIR") {
        return PathBuf::from(dir).join("prefs.json");
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(windows)]
    return base.join("OMMV").join("prefs.json");
    #[cfg(target_os = "linux")]
    return std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("ommv/prefs.json");
}

/// 예전 형식의 설정을 지금 형식으로 옮긴다.
fn migrate(mut prefs: Prefs) -> Prefs {
    if prefs.layout < 1 {
        // 본문 너비 기본값이 '전체'(가로 100%)로 바뀌었다. 예전 설정은 한 번만 옮기고, 이후에 고른 너비는 그대로 둔다.
        prefs.width = Width::Full;
        prefs.layout = LAYOUT;
    }
    prefs.toc_width = clamp_toc_width(prefs.toc_width);
    prefs
}

pub fn load() -> Prefs {
    fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .map(migrate)
        .unwrap_or_default()
}

pub fn save(prefs: &Prefs) {
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toc_width_defaults_clamps_and_round_trips() {
        let mut prefs: Prefs = serde_json::from_str(r#"{"toc":true}"#).unwrap();
        assert_eq!(prefs.toc_width, 196.0);
        prefs.toc_width = clamp_toc_width(30.0);
        assert_eq!(prefs.toc_width, 120.0);
        assert_eq!(clamp_toc_width(900.0), 420.0);
        prefs.toc_width = 155.0;
        let reloaded = serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(migrate(reloaded).toc_width, 155.0);
    }

    #[test]
    fn old_prefs_move_to_full_width_once() {
        let old: Prefs = serde_json::from_str(r#"{"theme":"dark","width":"wide"}"#).unwrap();
        let moved = migrate(old);
        assert_eq!(
            (moved.width, moved.layout, moved.theme),
            (Width::Full, LAYOUT, Theme::Dark)
        );
        let chosen: Prefs = serde_json::from_str(r#"{"width":"narrow","layout":1}"#).unwrap();
        assert_eq!(migrate(chosen).width, Width::Narrow);
    }
}
