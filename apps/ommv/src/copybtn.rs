//! 드래그로 글을 선택하면 선택 영역 위에 뜨는 작은 '복사' 단추.
//!
//! NSH 의 선택(여러 문단에 걸친 드래그, Ctrl+C)은 앱에 선택 이벤트를 알려 주지 않고, NSH 가 그리는 단추를 누르면
//! 선택이 풀려 버린다. 그래서 단추는 NSH 밖의 작은 Win32 창(활성화되지 않음)으로 따로 띄우고, 누르면 본문 창에
//! Ctrl+C 를 보내 NSH 가 선택한 글을 클립보드에 넣게 한다.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering},
};

use nsh_platform_windows::windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, ClientToScreen, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DT_CENTER,
            DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION,
            FONT_OUTPUT_PRECISION, FONT_QUALITY, HGDIOBJ, PAINTSTRUCT, PS_SOLID, RoundRect, SelectObject, SetBkMode,
            SetTextColor, SetWindowRgn, TRANSPARENT,
        },
        System::{DataExchange::GetClipboardSequenceNumber, LibraryLoader::GetModuleHandleW},
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, TME_LEAVE,
                TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetForegroundWindow, GetMessageW,
                GetWindowThreadProcessId, IDC_HAND, LoadCursorW, MSG, PostMessageW, RegisterClassExW, SW_HIDE,
                SWP_NOACTIVATE, SWP_SHOWWINDOW, SetCursor, SetWindowPos, ShowWindow, TranslateMessage, WM_APP,
                WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

const WM_SHOW: u32 = WM_APP + 1;
const WM_HIDE: u32 = WM_APP + 2;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_MOUSELEAVE: u32 = 0x02A3;
const MA_NOACTIVATE: isize = 3;

/// 단추 한 변 (96 DPI 기준 픽셀).
const SIZE: i32 = 34;

static POPUP: AtomicIsize = AtomicIsize::new(0);
static OWNER: AtomicIsize = AtomicIsize::new(0);
static DARK: AtomicBool = AtomicBool::new(false);
static HOVER: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
/// 마지막 복사 결과: 0 없음, 1 복사됨, 2 선택된 글이 없었음.
static RESULT: AtomicU8 = AtomicU8::new(0);
static PENDING: Mutex<Option<Gesture>> = Mutex::new(None);

/// 본문 창에서 일어난 '선택했을 법한' 동작. 좌표는 본문 창 클라이언트 픽셀.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// 마우스를 눌렀다 떼며 끌었거나(`x0,y0` → `x1,y1`) 더블클릭했다.
    Drag { x0: i32, y0: i32, x1: i32, y1: i32 },
    /// Ctrl+A.
    SelectAll,
}

pub fn push_gesture(g: Gesture) {
    if let Ok(mut p) = PENDING.lock() {
        *p = Some(g);
    }
}

pub fn take_gesture() -> Option<Gesture> {
    PENDING.lock().ok().and_then(|mut p| p.take())
}

pub fn take_result() -> u8 {
    RESULT.swap(0, Ordering::SeqCst)
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn scale(window: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(window) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

/// 단추의 한 변 (본문 창 기준 실제 픽셀).
pub fn size_px(owner: isize) -> i32 {
    (SIZE as f32 * scale(hwnd(owner))).round() as i32
}

fn colorref(r: u8, g: u8, b: u8) -> nsh_platform_windows::windows::Win32::Foundation::COLORREF {
    nsh_platform_windows::windows::Win32::Foundation::COLORREF(
        u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16),
    )
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SHOW => {
            let owner = hwnd(OWNER.load(Ordering::SeqCst));
            let side = (SIZE as f32 * scale(owner)).round() as i32;
            let (x, y) = (wparam.0 as i32, lparam.0 as i32);
            unsafe {
                let rgn = CreateRoundRectRgn(0, 0, side + 1, side + 1, side / 4, side / 4);
                SetWindowRgn(h, Some(rgn), true);
                let _ = SetWindowPos(h, None, x, y, side, side, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            HOVER.store(false, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_HIDE => {
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        WM_SETCURSOR => {
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            if !HOVER.swap(true, Ordering::SeqCst) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut track) };
                let _ = unsafe {
                    nsh_platform_windows::windows::Win32::Graphics::Gdi::InvalidateRect(Some(h), None, false)
                };
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            HOVER.store(false, Ordering::SeqCst);
            let _ =
                unsafe { nsh_platform_windows::windows::Win32::Graphics::Gdi::InvalidateRect(Some(h), None, false) };
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
            copy_selection();
            LRESULT(0)
        }
        WM_PAINT => {
            paint(h);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}

fn paint(h: HWND) {
    let dark = DARK.load(Ordering::SeqCst);
    let hover = HOVER.load(Ordering::SeqCst);
    let (fill, line, ink) = match (dark, hover) {
        (false, false) => ((255, 255, 255), (208, 215, 222), (31, 35, 40)),
        (false, true) => ((234, 238, 242), (208, 215, 222), (9, 105, 218)),
        (true, false) => ((33, 38, 45), (48, 54, 61), (230, 237, 243)),
        (true, true) => ((48, 54, 61), (68, 76, 86), (68, 147, 248)),
    };
    let mut ps = PAINTSTRUCT::default();
    let mut rect = RECT::default();
    unsafe {
        let dc = BeginPaint(h, &mut ps);
        let _ = GetClientRect(h, &mut rect);
        let brush = CreateSolidBrush(colorref(fill.0, fill.1, fill.2));
        let pen = CreatePen(PS_SOLID, 1, colorref(line.0, line.1, line.2));
        let (old_brush, old_pen) = (SelectObject(dc, HGDIOBJ(brush.0)), SelectObject(dc, HGDIOBJ(pen.0)));
        let radius = (rect.right - rect.left) / 4;
        let _ = RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
        // 'Segoe MDL2 Assets' 의 복사 글리프 (U+E8C8)
        let font = CreateFontW(
            -(((rect.bottom - rect.top) as f32) * 0.5).round() as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            FONT_CHARSET(1),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(5),
            0,
            w!("Segoe MDL2 Assets"),
        );
        let old_font = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, colorref(ink.0, ink.1, ink.2));
        let mut glyph = [0xE8C8u16];
        DrawTextW(dc, &mut glyph, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, old_font);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(brush.0));
        let _ = DeleteObject(HGDIOBJ(pen.0));
        let _ = EndPaint(h, &ps);
    }
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// 본문 창에 Ctrl+C 를 보내 선택한 글을 복사하고, 클립보드가 바뀌었는지로 결과를 남긴다.
fn copy_selection() {
    const VK_CONTROL: u16 = 0x11;
    const VK_C: u16 = 0x43;
    // 다른 프로그램이 앞에 있으면 거기에 키가 가므로 보내지 않는다
    let mut pid = 0u32;
    let front = unsafe { GetForegroundWindow() };
    unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
    if pid != std::process::id() {
        RESULT.store(2, Ordering::SeqCst);
        return;
    }
    let before = unsafe { GetClipboardSequenceNumber() };
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_C, false),
        key(VK_C, true),
        key(VK_CONTROL, true),
    ];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let after = unsafe { GetClipboardSequenceNumber() };
        RESULT.store(if after != before { 1 } else { 2 }, Ordering::SeqCst);
    });
}

fn run_loop(owner: isize) {
    let class = w!("OMMVCopyButton");
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let Ok(window) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            SIZE,
            SIZE,
            Some(hwnd(owner)),
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        POPUP.store(window.0 as isize, Ordering::SeqCst);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// 본문 창 `owner` 의 클라이언트 좌표 `(x, y)` 에 단추를 띄운다 (처음 부르면 창을 만든다).
pub fn show(owner: isize, x: i32, y: i32, dark: bool) {
    OWNER.store(owner, Ordering::SeqCst);
    DARK.store(dark, Ordering::SeqCst);
    if !STARTED.swap(true, Ordering::SeqCst) {
        std::thread::Builder::new()
            .name("ommv-copybtn".into())
            .spawn(move || run_loop(owner))
            .ok();
        // 창이 만들어질 때까지 잠깐 기다린다 (처음 한 번만)
        for _ in 0..50 {
            if POPUP.load(Ordering::SeqCst) != 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let popup = POPUP.load(Ordering::SeqCst);
    if popup == 0 {
        return;
    }
    let mut p = POINT { x, y };
    let _ = unsafe { ClientToScreen(hwnd(owner), &mut p) };
    let _ = unsafe { PostMessageW(Some(hwnd(popup)), WM_SHOW, WPARAM(p.x as usize), LPARAM(p.y as isize)) };
}

pub fn hide() {
    let popup = POPUP.load(Ordering::SeqCst);
    if popup != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(popup)), WM_HIDE, WPARAM(0), LPARAM(0)) };
    }
}
