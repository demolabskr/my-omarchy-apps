//! 뷰어를 하나만 띄운다: 이미 떠 있으면 열 파일을 그 창에 넘기고(탭으로 열린다) 이 프로세스는 끝낸다.
//!
//! - 먼저 뜬 프로세스는 이름 있는 뮤텍스를 잡고, 본문 창에 표식(`OMMV.Main` 속성)을 단다.
//! - 나중에 뜬 프로세스는 뮤텍스가 이미 있으면 표식 단 창을 찾아 `WM_COPYDATA` 로 파일 경로를 보내고 앞으로 가져온 뒤 끝난다.
//!   (탐색기에서 여러 파일을 한꺼번에 열면 프로세스가 동시에 떠서, 첫 창이 만들어질 때까지 잠깐 기다린다.)

use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use nsh_platform_windows::windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, Threading::CreateMutexW},
        UI::WindowsAndMessaging::{
            EnumWindows, GetPropW, IsIconic, SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow,
            SetPropW, ShowWindow, WM_COPYDATA,
        },
    },
    core::{BOOL, w},
};

/// `WM_COPYDATA` 로 경로를 보낼 때의 표식 값 ('OMMV').
pub const COPYDATA_ID: usize = 0x4F4D_4D56;

static INBOX: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CLAIMED: OnceLock<()> = OnceLock::new();

/// 다른 프로세스가 보낸 파일을 받아 둔다 (본문 창의 메시지 처리에서 부른다).
pub fn push_paths(paths: impl IntoIterator<Item = PathBuf>) {
    if let Ok(mut inbox) = INBOX.lock() {
        inbox.extend(paths);
    }
}

pub fn take_paths() -> Vec<PathBuf> {
    INBOX.lock().map(|mut i| std::mem::take(&mut *i)).unwrap_or_default()
}

/// `WM_COPYDATA` 의 내용(UTF-16, 줄바꿈으로 구분한 경로들)을 경로 목록으로 푼다.
pub fn decode(units: &[u16]) -> Vec<PathBuf> {
    String::from_utf16_lossy(units)
        .split('\n')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn encode(paths: &[PathBuf]) -> Vec<u16> {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n")
        .encode_utf16()
        .collect()
}

/// 개발·테스트용: 환경 변수 `OMMV_NO_SINGLE` 이 있으면 단일 인스턴스를 끄고, 이미 떠 있는 뷰어와 상관없이 따로 뜬다
/// (이때 설정 폴더도 `OMMV_DATA_DIR` 로 따로 두어야 사용 중인 뷰어의 설정을 건드리지 않는다).
fn is_disabled() -> bool {
    std::env::var_os("OMMV_NO_SINGLE").is_some()
}

/// 본문 창에 표식을 단다 (다른 프로세스가 이 창을 찾는 데 쓴다).
pub fn mark_main(window: isize) {
    if is_disabled() {
        return;
    }
    // SAFETY: a window of this process; the property is just a non-null marker.
    let _ = unsafe { SetPropW(HWND(window as *mut _), w!("OMMV.Main"), Some(HANDLE(1 as *mut _))) };
}

/// 표식 달린 창 (이 프로세스 것은 제외).
fn find_primary() -> Option<HWND> {
    struct Search(Option<isize>);
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut pid = 0u32;
        unsafe {
            nsh_platform_windows::windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                hwnd,
                Some(&mut pid),
            )
        };
        if pid != std::process::id() && !unsafe { GetPropW(hwnd, w!("OMMV.Main")) }.0.is_null() {
            search.0 = Some(hwnd.0 as isize);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search(None);
    // SAFETY: `search` outlives the synchronous enumeration.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize)) };
    search.0.map(|h| HWND(h as *mut _))
}

/// 먼저 뜬 창에 경로를 보내고 앞으로 가져온다. 성공하면 true.
fn send(target: HWND, paths: &[PathBuf]) -> bool {
    let units = encode(paths);
    let data = COPYDATASTRUCT {
        dwData: COPYDATA_ID,
        cbData: (units.len() * 2) as u32,
        lpData: units.as_ptr() as *mut _,
    };
    let mut result = 0usize;
    // SAFETY: `data` and `units` live until the (synchronous) send returns.
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            5000,
            Some(&mut result),
        )
    };
    if sent.0 == 0 {
        return false;
    }
    // 이 프로세스는 방금 사용자가 연 것이라 앞으로 가져올 권한이 있다
    unsafe {
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        }
        let _ = SetForegroundWindow(target);
    }
    true
}

/// 이미 떠 있는 뷰어가 있으면 `paths` 를 넘기고 이 프로세스를 끝낸다. 없으면 이 프로세스가 첫 뷰어가 된다.
/// 창을 만들기 전에 불러야 해서 앱의 UI 모음을 만드는 함수(`native`)에서 부른다.
pub fn claim_or_exit(paths: &[PathBuf]) {
    CLAIMED.get_or_init(|| {
        if is_disabled() {
            return;
        }
        // SAFETY: plain call; the handle is kept (leaked) for the life of the process.
        let mutex = unsafe { CreateMutexW(None, true, w!("Local\\OMMV.SingleInstance")) };
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        std::mem::forget(mutex);
        if !already {
            return;
        }
        // 첫 창이 만들어질 때까지 (동시에 여러 개가 떴을 때) 잠깐 기다리며 넘긴다
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until {
            if let Some(target) = find_primary() {
                if send(target, paths) {
                    std::process::exit(0);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // 넘기지 못했으면(먼저 뜬 것이 멈춘 경우 등) 이 프로세스도 그냥 뜬다
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip() {
        let paths = vec![PathBuf::from(r"C:\문서\a b.md"), PathBuf::from(r"D:\x.md")];
        assert_eq!(decode(&encode(&paths)), paths);
        assert!(decode(&encode(&[])).is_empty());
    }
}
