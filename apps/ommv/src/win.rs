//! Win32 창 제어: 제목, 마지막 모니터에서 최대화, 저장하지 않은 변경이 있을 때 닫기 방지.
//!
//! NSH 의 Rust API 에는 창 위치·닫기 훅이 없어서 창 핸들을 직접 찾아 쓴다.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

use nsh_platform_windows::windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromWindow,
        },
        System::DataExchange::COPYDATASTRUCT,
        System::Threading::GetCurrentProcessId,
        UI::Input::KeyboardAndMouse::{GetDoubleClickTime, GetKeyState},
        UI::WindowsAndMessaging::{
            CallWindowProcW, EnumWindows, GW_OWNER, GWLP_WNDPROC, GetMessageTime, GetSystemMetrics, GetWindow,
            GetWindowPlacement, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SM_CXDOUBLECLK,
            SM_CYDOUBLECLK, SW_MAXIMIZE, SW_SHOWMAXIMIZED, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow,
            SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WINDOWPLACEMENT, WM_CLOSE, WNDPROC,
        },
    },
    core::{BOOL, PCWSTR},
};

use crate::prefs::Rect;

static DIRTY: AtomicBool = AtomicBool::new(false);
static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);
static ZOOM_NOTCHES: AtomicI32 = AtomicI32::new(0);
static ORIGINAL_PROC: AtomicIsize = AtomicIsize::new(0);

const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOVE: u32 = 0x0003;
const WM_COPYDATA: u32 = 0x004A;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_KEYDOWN: u32 = 0x0100;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const VK_A: usize = 0x41;
const VK_CONTROL: i32 = 0x11;

/// 마우스를 누른 자리 (선택 드래그인지 알아보려고).
static DOWN: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

fn mouse_point(lparam: LPARAM) -> (i32, i32) {
    (
        i32::from(lparam.0 as u16 as i16),
        i32::from((lparam.0 >> 16) as u16 as i16),
    )
}

/// 마지막 클릭 (시각 ms, x, y, 연속 횟수).
static LAST_CLICK: std::sync::Mutex<(u32, i32, i32, u32)> = std::sync::Mutex::new((0, 0, 0, 0));

/// 지금 클릭이 연속 몇 번째인지 (Windows 의 더블클릭 시간·거리 기준).
fn click_count(x: i32, y: i32) -> u32 {
    let now = unsafe { GetMessageTime() } as u32;
    let max_ms = unsafe { GetDoubleClickTime() };
    let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK)) };
    let Ok(mut last) = LAST_CLICK.lock() else { return 1 };
    let near = (x - last.1).abs() <= dx / 2 && (y - last.2).abs() <= dy / 2;
    let clicks = if near && now.wrapping_sub(last.0) <= max_ms {
        last.3 + 1
    } else {
        1
    };
    *last = (now, x, y, clicks);
    clicks
}

/// 선택 동작을 알아채서 복사 단추를 띄우거나 숨기게 한다 (메시지는 그대로 NSH 로 넘어간다).
fn watch_selection(msg: u32, wparam: WPARAM, lparam: LPARAM) {
    use crate::copybtn::{self, Gesture};
    match msg {
        WM_LBUTTONDOWN => {
            copybtn::hide();
            let (x, y) = mouse_point(lparam);
            if let Ok(mut d) = DOWN.lock() {
                *d = Some((x, y));
            }
            // 본문 창에는 더블클릭 메시지가 오지 않고 NSH 가 연속 클릭을 직접 세므로(단어·문단 선택),
            // 같은 방식으로 2번째 이상의 클릭을 알아본다
            if click_count(x, y) >= 2 {
                copybtn::push_gesture(Gesture::Drag {
                    x0: x,
                    y0: y,
                    x1: x,
                    y1: y,
                });
            }
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = mouse_point(lparam);
            copybtn::push_gesture(Gesture::Drag {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
            });
        }
        WM_LBUTTONUP => {
            let down = DOWN.lock().ok().and_then(|mut d| d.take());
            let (x1, y1) = mouse_point(lparam);
            if let Some((x0, y0)) = down {
                if (x1 - x0).abs().max((y1 - y0).abs()) > 8 {
                    copybtn::push_gesture(Gesture::Drag { x0, y0, x1, y1 });
                }
            }
        }
        WM_KEYDOWN => {
            let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
            if ctrl && wparam.0 == VK_A {
                copybtn::push_gesture(Gesture::SelectAll);
            } else {
                copybtn::hide();
            }
        }
        WM_MOUSEWHEEL | WM_SIZE | WM_MOVE => copybtn::hide(),
        WM_ACTIVATE if wparam.0 & 0xffff == 0 => copybtn::hide(),
        _ => {}
    }
}
const MK_CONTROL: usize = 0x0008;

/// 이 프로세스의 최상위 창 (NSH 가 만든 창).
pub fn main_window() -> Option<isize> {
    struct Found(Option<isize>);
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lparam.0 as *mut Found) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let top = unsafe { GetWindow(hwnd, GW_OWNER) }
            .map(|h| h.0.is_null())
            .unwrap_or(true);
        if pid == unsafe { GetCurrentProcessId() } && unsafe { IsWindowVisible(hwnd) }.as_bool() && top {
            found.0 = Some(hwnd.0 as isize);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = Found(None);
    // SAFETY: `found` outlives the synchronous enumeration.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut Found as isize)) };
    found.0
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

pub fn set_title(window: isize, title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated and lives through the call.
    let _ = unsafe { SetWindowTextW(hwnd(window), PCWSTR(wide.as_ptr())) };
}

pub fn focus(window: isize) {
    let _ = unsafe { SetForegroundWindow(hwnd(window)) };
}

fn rect_of(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

fn monitors() -> Vec<MONITORINFO> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<MONITORINFO>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            list.push(info);
        }
        BOOL(1)
    }
    let mut list: Vec<MONITORINFO> = Vec::new();
    // SAFETY: `list` outlives the synchronous enumeration.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize)) };
    list
}

/// 마지막으로 있던 모니터(없어졌으면 지금 창이 있는 모니터)에서 창을 최대화한다.
/// 최대화를 풀었을 때 돌아갈 크기도 저장해 둔 값으로 맞춘다.
pub fn restore_and_maximize(window: isize, bounds: Option<Rect>, display: Option<Rect>) {
    let h = hwnd(window);
    let all = monitors();
    let target = display
        .and_then(|d| all.iter().find(|m| rect_of(m.rcMonitor) == d))
        .or_else(|| {
            let current = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
            all.iter().find(|m| {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                unsafe { GetMonitorInfoW(current, &mut info) }.as_bool() && info.rcMonitor == m.rcMonitor
            })
        });
    if let Some(m) = target {
        let work = rect_of(m.rcWork);
        let (w, hgt) = bounds.map_or((1100, 800), |b| (b.width, b.height));
        let w = w.clamp(420, work.width);
        let hgt = hgt.clamp(320, work.height);
        let x = work.x + (work.width - w) / 2;
        let y = work.y + (work.height - hgt) / 2;
        let _ = unsafe { SetWindowPos(h, None, x, y, w, hgt, SWP_NOZORDER | SWP_NOACTIVATE) };
    }
    let _ = unsafe { ShowWindow(h, SW_MAXIMIZE) };
    let _ = SW_SHOWMAXIMIZED;
}

/// 지금 창의 일반 크기와 모니터.
pub fn snapshot(window: isize) -> Option<(Rect, Rect)> {
    let h = hwnd(window);
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(h, &mut wp) }.ok()?;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mon = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(mon, &mut info) }.as_bool().then_some(())?;
    Some((rect_of(wp.rcNormalPosition), rect_of(info.rcMonitor)))
}

/* ───────────────────────── 닫기 방지 ───────────────────────── */

unsafe extern "system" fn guard(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLOSE && DIRTY.load(Ordering::SeqCst) {
        CLOSE_REQUESTED.store(true, Ordering::SeqCst);
        return LRESULT(0);
    }
    // Ctrl + 휠: 스크롤하지 않고 확대·축소 요청으로 모아 둔다.
    if msg == WM_MOUSEWHEEL && wparam.0 & MK_CONTROL != 0 {
        let delta = (wparam.0 >> 16) as u16 as i16;
        ZOOM_NOTCHES.fetch_add(i32::from(delta), Ordering::SeqCst);
        return LRESULT(0);
    }
    if msg == WM_COPYDATA && lparam.0 != 0 {
        // 다른 프로세스(두 번째로 뜬 뷰어)가 넘긴 파일 경로들 → 탭으로 연다
        let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if data.dwData == crate::single::COPYDATA_ID && !data.lpData.is_null() {
            let units = unsafe { std::slice::from_raw_parts(data.lpData as *const u16, data.cbData as usize / 2) };
            crate::single::push_paths(crate::single::decode(units));
            return LRESULT(1);
        }
    }
    watch_selection(msg, wparam, lparam);
    let original = ORIGINAL_PROC.load(Ordering::SeqCst);
    // SAFETY: `original` is the window's previous procedure, saved when this one was installed.
    let original: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(original) };
    unsafe { CallWindowProcW(original, h, msg, wparam, lparam) }
}

/// 저장하지 않은 변경이 있을 때 창 닫기(WM_CLOSE)를 막고 `take_close_request` 로 알린다.
/// 창은 NSH 의 UI 스레드가 만들었으므로 서브클래싱(SetWindowSubclass)은 쓸 수 없고,
/// 같은 프로세스 안에서는 어느 스레드에서든 되는 창 프로시저 교체로 한다.
pub fn install_close_guard(window: isize) {
    if ORIGINAL_PROC.load(Ordering::SeqCst) != 0 {
        return;
    }
    let guard_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = guard;
    // SAFETY: a window of this process; `guard` forwards everything it does not handle.
    let previous = unsafe { SetWindowLongPtrW(hwnd(window), GWLP_WNDPROC, guard_proc as usize as isize) };
    ORIGINAL_PROC.store(previous, Ordering::SeqCst);
}

/// Ctrl + 휠로 쌓인 값 (위로 굴리면 +). 가져가면 비워진다.
pub fn take_zoom_wheel() -> i32 {
    ZOOM_NOTCHES.swap(0, Ordering::SeqCst)
}

pub fn set_dirty(dirty: bool) {
    DIRTY.store(dirty, Ordering::SeqCst);
}

pub fn take_close_request() -> bool {
    CLOSE_REQUESTED.swap(false, Ordering::SeqCst)
}

/// 확인 없이 창을 닫는다.
pub fn close(window: isize) {
    DIRTY.store(false, Ordering::SeqCst);
    let _ = unsafe { PostMessageW(Some(hwnd(window)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/* ───────────────────────── 대화상자 ───────────────────────── */
// NSH 의 이벤트 처리 안에서 모달 메시지 루프를 돌리면 창이 다시 들어와 문제가 될 수 있어서,
// 대화상자는 모두 별도 스레드에서 띄우고 결과만 기다린다.

use std::path::PathBuf;

use nsh_core::prelude::blocking;
use nsh_platform_windows::windows::Win32::UI::WindowsAndMessaging::{
    IDNO, IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OKCANCEL, MB_YESNOCANCEL, MessageBoxW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Yes,
    No,
    Cancel,
}

#[derive(Clone, Copy)]
pub enum Buttons {
    YesNoCancel,
    OkCancel,
}

#[derive(Clone, Copy)]
pub enum Icon {
    Info,
    Warning,
    Error,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub async fn ask(owner: isize, text: String, buttons: Buttons, icon: Icon) -> Choice {
    let task = blocking(move || {
        let (title, text) = (wide(crate::APP_NAME), wide(&text));
        let style = match buttons {
            Buttons::YesNoCancel => MB_YESNOCANCEL,
            Buttons::OkCancel => MB_OKCANCEL,
        } | match icon {
            Icon::Info => MB_ICONINFORMATION,
            Icon::Warning => MB_ICONWARNING,
            Icon::Error => MB_ICONERROR,
        };
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let r = unsafe { MessageBoxW(Some(hwnd(owner)), PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), style) };
        if r == IDYES || r == IDOK {
            Choice::Yes
        } else if r == IDNO {
            Choice::No
        } else {
            Choice::Cancel
        }
    });
    task.await.unwrap_or(Choice::Cancel)
}

pub async fn notify(owner: isize, text: String, icon: Icon) {
    ask(owner, text, Buttons::OkCancel, icon).await;
}

struct Owner(isize);

impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let raw = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        let handle = raw_window_handle::Win32WindowHandle::new(raw);
        // SAFETY: the owner window outlives the dialog it owns.
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(handle)) })
    }
}

impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

fn dialog(owner: isize) -> rfd::FileDialog {
    rfd::FileDialog::new().set_parent(&Owner(owner))
}

pub async fn pick_markdown(owner: isize, dir: Option<PathBuf>) -> Option<PathBuf> {
    blocking(move || {
        let mut d = dialog(owner)
            .set_title("Markdown 파일 열기")
            .add_filter("Markdown", &crate::doc::MD_EXTS);
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        d.pick_file()
    })
    .await
    .ok()
    .flatten()
}

pub async fn save_markdown(owner: isize, current: Option<PathBuf>) -> Option<PathBuf> {
    blocking(move || {
        let mut d = dialog(owner)
            .set_title("다른 이름으로 저장")
            .add_filter("Markdown", &crate::doc::MD_EXTS);
        if let Some(path) = current {
            if let Some(dir) = path.parent() {
                d = d.set_directory(dir);
            }
            if let Some(name) = path.file_name() {
                d = d.set_file_name(name.to_string_lossy().into_owned());
            }
        }
        d.save_file()
    })
    .await
    .ok()
    .flatten()
}

/// 탐색기에서 파일 위치를 보여 준다.
pub fn reveal(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn();
}

/// 같은 프로그램을 새 창(새 프로세스)으로 연다.
pub fn new_window(file: Option<&std::path::Path>) {
    if let Ok(exe) = std::env::current_exe() {
        let mut cmd = std::process::Command::new(exe);
        if let Some(f) = file {
            cmd.arg(f);
        }
        let _ = cmd.spawn();
    }
}
