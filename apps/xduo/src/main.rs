mod native;

use native::*;
use std::env;
use std::ffi::{CStr, CString, c_void};
use std::fs::{self, DirBuilder};
use std::io::{self, Write};
use std::os::unix::{ffi::OsStrExt, fs::DirBuilderExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const HOME_PAGE: &CStr = c"https://x.com/";
const LOGIN_PAGE: &CStr = c"https://x.com/i/flow/login";
const HORIZONTAL: i32 = 0;
const CONNECT_SWAPPED: i32 = 2;
const VERTICAL: i32 = 1;
const ALIGN_CENTER: i32 = 3;
const SQLITE_COOKIE_STORAGE: i32 = 1;
const HARDWARE_ACCELERATION_POLICY_NEVER: i32 = 2;
const CACHE_MODEL_DOCUMENT_BROWSER: i32 = 2;
const WEB_PROCESS_MEMORY_LIMIT_MB: u32 = 1536;
const AUTOPLAY_DENY: i32 = 2;
const BUTTON_PRESS_MASK: i32 = 1 << 8;
const SIDE_BACK_BUTTON: u32 = 8;
const WAYLAND_BACK_BUTTON: u32 = 11;
const PANE_NAME: &CStr = c"xduo-pane-name";

fn enable_origin_private_file_system(settings: Object) {
    // X Chat checks for OPFS and uses writable files within the website's own storage.
    unsafe {
        let features = webkit_settings_get_all_features();
        for identifier in [
            c"StorageAPI",
            c"StorageAPIEstimate",
            c"FileSystem",
            c"AccessHandle",
            c"FileSystemWritableStream",
            c"FileSystemHandleSerialization",
        ] {
            let feature = webkit_feature_list_find(features, identifier.as_ptr());
            if feature.is_null() {
                log_event(format_args!(
                    "WebKit storage feature unavailable: {}",
                    identifier.to_string_lossy()
                ));
            } else {
                webkit_settings_set_feature_enabled(settings, feature, 1);
            }
        }
        webkit_feature_list_unref(features);
    }
}

fn log_event(message: std::fmt::Arguments<'_>) {
    unsafe {
        let time = g_date_time_new_now_local();
        let timestamp = g_date_time_format_iso8601(time);
        let timestamp_text = CStr::from_ptr(timestamp).to_string_lossy();
        let _ = writeln!(io::stderr().lock(), "[{timestamp_text}] {message}");
        g_free(timestamp.cast());
        g_date_time_unref(time);
    }
}

extern "C" fn web_process_terminated(view: Object, reason: i32, pane: Object) {
    let reason_text = match reason {
        0 => "crashed",
        1 => "memory-limit-exceeded",
        2 => "terminated-by-api",
        _ => "unknown",
    };
    unsafe {
        let pane_name = CStr::from_ptr(pane.cast()).to_string_lossy();
        let page = webkit_web_view_get_page_id(view);
        log_event(format_args!(
            "web-process-terminated pane={pane_name} page={page} reason={reason_text} ({reason})"
        ));
    }
}

extern "C" fn load_failed(
    view: Object,
    event: i32,
    _: Str,
    error: *const GError,
    pane: Object,
) -> i32 {
    unsafe {
        if let Some(error) = error.as_ref() {
            let pane_name = CStr::from_ptr(pane.cast()).to_string_lossy();
            let page = webkit_web_view_get_page_id(view);
            let domain = g_quark_to_string(error.domain);
            let domain = if domain.is_null() {
                "unknown".into()
            } else {
                CStr::from_ptr(domain).to_string_lossy()
            };
            // Domain and code identify the error without recording visited URLs or credentials.
            log_event(format_args!(
                "load-failed pane={pane_name} page={page} event={event} domain={domain} code={}",
                error.code
            ));
        }
    }
    0
}

#[derive(Clone)]
struct Profile {
    data: CString,
    cache: CString,
    cookies: CString,
}

impl Profile {
    fn prepare(root: &Path, side: &str) -> io::Result<Self> {
        let directory = root.join(side);
        let data = directory.join("data");
        let cache = directory.join("cache");
        for path in [&data, &cache] {
            DirBuilder::new().recursive(true).mode(0o700).create(path)?;
        }
        let to_c_string =
            |path: PathBuf| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
        Ok(Self {
            cookies: to_c_string(data.join("cookies.sqlite"))?,
            data: to_c_string(data)?,
            cache: to_c_string(cache)?,
        })
    }
}

struct AppState {
    left: Profile,
    right: Profile,
    main_window: Object,
    korean: bool,
}

fn connect(object: Object, signal: &CStr, callback: *const c_void, data: Object) {
    // GTK owns each signal connection. Callers keep its user data alive while connected.
    unsafe { g_signal_connect_data(object, signal.as_ptr(), callback, data, None, 0) };
}

extern "C" fn reset_window(_: Object, state: Object) {
    unsafe { (*state.cast::<AppState>()).main_window = null_mut() };
}

extern "C" fn close_popup(_: Object, window: Object) {
    unsafe { gtk_widget_destroy(window) };
}

const COPY_ADDRESS_LABEL: &CStr = c"페이지 주소 복사";
const COPY_FEEDBACK_TIMER: &CStr = c"xduo-copy-feedback-timer";

extern "C" fn reset_copy_label(button: Object) -> i32 {
    unsafe {
        g_object_set_data(button, COPY_FEEDBACK_TIMER.as_ptr(), null_mut());
        gtk_button_set_label(button, COPY_ADDRESS_LABEL.as_ptr());
    }
    0
}

extern "C" fn copy_popup_address(button: Object, view: Object) {
    unsafe {
        let uri = webkit_web_view_get_uri(view);
        if !uri.is_null() && !CStr::from_ptr(uri).to_bytes().is_empty() {
            let clipboard = gtk_widget_get_clipboard(
                view,
                gdk_atom_intern_static_string(c"CLIPBOARD".as_ptr()),
            );
            gtk_clipboard_set_text(clipboard, uri, -1);
            gtk_button_set_label(button, c"복사했어요".as_ptr());
            let previous = g_object_get_data(button, COPY_FEEDBACK_TIMER.as_ptr()) as usize as u32;
            if previous != 0 {
                g_source_remove(previous);
            }
            let timer = g_timeout_add_full(
                0,
                3000,
                reset_copy_label,
                g_object_ref(button),
                g_object_unref,
            );
            g_object_set_data(
                button,
                COPY_FEEDBACK_TIMER.as_ptr(),
                timer as usize as Object,
            );
        }
    }
}

extern "C" fn open_popup(parent: Object, _: Object, app: Object) -> Object {
    // Related views retain the originating profile and support window.opener for sign-in flows.
    unsafe {
        let window = gtk_application_window_new(app);
        let view = webkit_web_view_new_with_related_view(parent);
        let pane = g_object_get_data(parent, PANE_NAME.as_ptr());
        configure_web_view(view, pane);
        gtk_window_set_title(window, c"X Duo".as_ptr());
        gtk_window_set_default_size(window, 620, 720);
        let content = gtk_box_new(VERTICAL, 0);
        let copy = gtk_button_new_with_label(COPY_ADDRESS_LABEL.as_ptr());
        gtk_box_pack_start(content, copy, 0, 0, 0);
        gtk_box_pack_start(content, view, 1, 1, 0);
        gtk_container_add(window, content);
        g_signal_connect_object(copy, c"clicked".as_ptr(), copy_popup_address as _, view, 0);
        g_signal_connect_object(
            parent,
            c"destroy".as_ptr(),
            close_popup_with_parent as _,
            window,
            CONNECT_SWAPPED,
        );
        connect(view, c"create", open_popup as _, app);
        connect(view, c"close", close_popup as _, window);
        connect(view, c"ready-to-show", show_popup as _, window);
        g_object_ref(view)
    }
}

extern "C" fn close_popup_with_parent(window: Object, _: Object) {
    unsafe { gtk_widget_destroy(window) };
}

fn configure_web_view(view: Object, pane: Object) {
    // Use software compositing so resizing a pane does not rely on GPU buffers.
    unsafe {
        let settings = webkit_web_view_get_settings(view);
        webkit_settings_set_hardware_acceleration_policy(
            settings,
            HARDWARE_ACCELERATION_POLICY_NEVER,
        );
        webkit_settings_set_media_playback_requires_user_gesture(settings, 1);
        webkit_settings_set_enable_page_cache(settings, 0);
        enable_origin_private_file_system(settings);
        gtk_widget_add_events(view, BUTTON_PRESS_MASK);
        g_object_set_data(view, PANE_NAME.as_ptr(), pane);
    }
    connect(view, c"button-press-event", mouse_back as _, view);
    connect(
        view,
        c"web-process-terminated",
        web_process_terminated as _,
        pane,
    );
    connect(view, c"load-failed", load_failed as _, pane);
}

extern "C" fn show_popup(_: Object, window: Object) {
    unsafe { gtk_widget_show_all(window) };
}

extern "C" fn back(_: Object, view: Object) {
    unsafe {
        if webkit_web_view_can_go_back(view) != 0 {
            webkit_web_view_go_back(view);
        }
    }
}

extern "C" fn mouse_back(_: Object, event: Object, view: Object) -> i32 {
    let mut button = 0;
    // GTK 3 reports BTN_SIDE as 8 and native Wayland BTN_BACK as 11.
    if unsafe { gdk_event_get_button(event, &mut button) } == 0
        || !matches!(button, SIDE_BACK_BUTTON | WAYLAND_BACK_BUTTON)
    {
        return 0;
    }
    back(null_mut(), view);
    1
}

extern "C" fn reload(_: Object, view: Object) {
    unsafe { webkit_web_view_reload(view) };
}

extern "C" fn home(_: Object, view: Object) {
    unsafe { webkit_web_view_load_uri(view, HOME_PAGE.as_ptr()) };
}

extern "C" fn login(_: Object, view: Object) {
    unsafe { webkit_web_view_load_uri(view, LOGIN_PAGE.as_ptr()) };
}

fn pane(
    app: Object,
    profile: &Profile,
    label: &CStr,
    name: &'static CStr,
    korean: bool,
) -> (Object, Object) {
    // Each view gets its own context, website data directories and persistent cookie database.
    unsafe {
        let manager = webkit_website_data_manager_new(
            c"base-data-directory".as_ptr(),
            profile.data.as_ptr(),
            c"base-cache-directory".as_ptr(),
            profile.cache.as_ptr(),
            null::<std::ffi::c_char>(),
        );
        // Start reclaiming unused memory earlier while allowing active pages to keep running.
        let memory = webkit_memory_pressure_settings_new();
        webkit_memory_pressure_settings_set_memory_limit(memory, WEB_PROCESS_MEMORY_LIMIT_MB);
        webkit_memory_pressure_settings_set_kill_threshold(memory, 0.0);
        let context = g_object_new(
            webkit_web_context_get_type(),
            c"website-data-manager".as_ptr(),
            manager,
            c"memory-pressure-settings".as_ptr(),
            memory,
            null::<std::ffi::c_char>(),
        );
        webkit_memory_pressure_settings_free(memory);
        // Keep a moderate resource cache for each account.
        webkit_web_context_set_cache_model(context, CACHE_MODEL_DOCUMENT_BROWSER);
        let cookies = webkit_web_context_get_cookie_manager(context);
        webkit_cookie_manager_set_persistent_storage(
            cookies,
            profile.cookies.as_ptr(),
            SQLITE_COOKIE_STORAGE,
        );
        // Deny even muted autoplay; WebKit still allows user-initiated playback.
        let policies = webkit_website_policies_new_with_policies(
            c"autoplay".as_ptr(),
            AUTOPLAY_DENY,
            null::<std::ffi::c_char>(),
        );
        let view = g_object_new(
            webkit_web_view_get_type(),
            c"web-context".as_ptr(),
            context,
            c"website-policies".as_ptr(),
            policies,
            null::<std::ffi::c_char>(),
        );
        g_object_unref(policies);
        configure_web_view(view, name.as_ptr().cast_mut().cast());
        g_object_unref(context);
        g_object_unref(manager);

        connect(view, c"create", open_popup as _, app);

        let content = gtk_box_new(VERTICAL, 0);
        let toolbar = gtk_box_new(HORIZONTAL, 6);
        gtk_style_context_add_class(gtk_widget_get_style_context(toolbar), c"toolbar".as_ptr());
        let side = gtk_label_new(label.as_ptr());
        gtk_widget_set_margin_start(side, 8);
        gtk_box_pack_start(toolbar, side, 1, 1, 0);
        let controls: [(&CStr, extern "C" fn(Object, Object)); 4] = [
            (if korean { c"뒤로" } else { c"Back" }, back),
            (if korean { c"새로고침" } else { c"Reload" }, reload),
            (if korean { c"홈" } else { c"Home" }, home),
            (if korean { c"로그인" } else { c"Sign in" }, login),
        ];
        for (label, action) in controls {
            let button = gtk_button_new_with_label(label.as_ptr());
            gtk_style_context_add_class(gtk_widget_get_style_context(button), c"flat".as_ptr());
            gtk_box_pack_start(toolbar, button, 0, 0, 0);
            connect(button, c"clicked", action as _, view);
        }
        gtk_box_pack_start(content, toolbar, 0, 0, 0);
        gtk_box_pack_start(content, view, 1, 1, 0);
        webkit_web_view_load_uri(view, HOME_PAGE.as_ptr());
        (content, toolbar)
    }
}

struct PaneToggle {
    app: Object,
    slot: Object,
    profile: Profile,
    label: &'static CStr,
    name: &'static CStr,
    korean: bool,
    content: Object,
    reopen_button: Object,
}

impl PaneToggle {
    fn open(&mut self) {
        let (content, toolbar) = pane(self.app, &self.profile, self.label, self.name, self.korean);
        self.content = content;
        unsafe {
            let label = if self.korean { c"닫기" } else { c"Close" };
            let button = gtk_button_new_with_label(label.as_ptr());
            gtk_style_context_add_class(gtk_widget_get_style_context(button), c"flat".as_ptr());
            gtk_box_pack_start(toolbar, button, 0, 0, 0);
            connect(
                button,
                c"clicked",
                close_pane as _,
                (self as *mut Self).cast(),
            );
            gtk_box_pack_start(self.slot, content, 1, 1, 0);
            gtk_widget_show_all(content);
        }
    }
}

extern "C" fn close_pane(_: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<PaneToggle>() };
    let content = std::mem::replace(&mut state.content, null_mut());
    unsafe {
        gtk_widget_destroy(content);
        gtk_widget_show(state.reopen_button);
        gtk_widget_grab_focus(state.reopen_button);
    }
}

extern "C" fn reopen_pane(button: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<PaneToggle>() };
    unsafe { gtk_widget_hide(button) };
    state.open();
}

extern "C" fn drop_pane_toggle(data: Object, _: Object) {
    unsafe { drop(Box::from_raw(data.cast::<PaneToggle>())) };
}

fn pane_toggle(mut state: PaneToggle, show_label: &CStr) {
    unsafe {
        let button = gtk_button_new_with_label(show_label.as_ptr());
        state.reopen_button = button;
        gtk_widget_set_halign(button, ALIGN_CENTER);
        gtk_widget_set_valign(button, ALIGN_CENTER);
        gtk_widget_set_no_show_all(button, 1);
        gtk_box_pack_start(state.slot, button, 1, 1, 0);
        let state = Box::into_raw(Box::new(state));
        g_signal_connect_data(
            button,
            c"clicked".as_ptr(),
            reopen_pane as _,
            state.cast(),
            Some(drop_pane_toggle),
            0,
        );
        gtk_widget_show(button);
    }
}

extern "C" fn center_initial_split(split: Object, allocation: *const Allocation, _: Object) {
    unsafe {
        let mut positioned = 0_i32;
        g_object_get(
            split,
            c"position-set".as_ptr(),
            &mut positioned as *mut i32,
            null::<std::ffi::c_char>(),
        );
        if positioned == 0 && (*allocation).width > 1 {
            gtk_paned_set_position(split, (*allocation).width / 2);
        }
    }
}

extern "C" fn activate(app: Object, user_data: Object) {
    unsafe {
        let state = &mut *user_data.cast::<AppState>();
        if !state.main_window.is_null() {
            gtk_window_present(state.main_window);
            return;
        }
        let window = gtk_application_window_new(app);
        state.main_window = window;
        gtk_window_set_title(window, c"X Duo".as_ptr());
        gtk_window_set_default_size(window, 1440, 900);
        let split = gtk_paned_new(HORIZONTAL);
        connect(
            split,
            c"size-allocate",
            center_initial_split as _,
            null_mut(),
        );
        let left_slot = gtk_box_new(VERTICAL, 0);
        let right_slot = gtk_box_new(VERTICAL, 0);
        gtk_paned_pack1(split, left_slot, 1, 0);
        gtk_paned_pack2(split, right_slot, 1, 0);
        gtk_container_add(window, split);
        for (slot, profile, label, show_label, name) in if state.korean {
            [
                (
                    left_slot,
                    &state.left,
                    c"왼쪽 계정",
                    c"왼쪽 계정 연결",
                    c"left",
                ),
                (
                    right_slot,
                    &state.right,
                    c"오른쪽 계정",
                    c"오른쪽 계정 연결",
                    c"right",
                ),
            ]
        } else {
            [
                (
                    left_slot,
                    &state.left,
                    c"Left account",
                    c"Connect left account",
                    c"left",
                ),
                (
                    right_slot,
                    &state.right,
                    c"Right account",
                    c"Connect right account",
                    c"right",
                ),
            ]
        } {
            pane_toggle(
                PaneToggle {
                    app,
                    slot,
                    profile: profile.clone(),
                    label,
                    name,
                    korean: state.korean,
                    content: null_mut(),
                    reopen_button: null_mut(),
                },
                show_label,
            );
        }
        connect(window, c"destroy", reset_window as _, user_data);
        gtk_widget_show_all(window);
    }
}

fn run() -> io::Result<i32> {
    let home =
        PathBuf::from(env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is unavailable"))?);
    let root = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
        .join("xduo");
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let language = fs::read_to_string(config.join("omarchy/language"))
        .ok()
        .or_else(|| env::var("LC_MESSAGES").ok())
        .or_else(|| env::var("LANG").ok())
        .unwrap_or_default();
    let mut state = AppState {
        left: Profile::prepare(&root, "left")?,
        right: Profile::prepare(&root, "right")?,
        main_window: null_mut(),
        korean: language.trim().starts_with("ko"),
    };
    unsafe {
        let app_id = c"local.xduo.App";
        g_set_prgname(app_id.as_ptr());
        let app = gtk_application_new(app_id.as_ptr(), 0);
        connect(
            app,
            c"activate",
            activate as _,
            (&mut state as *mut AppState).cast(),
        );
        let status = g_application_run(app, 0, null_mut());
        g_object_unref(app);
        Ok(status)
    }
}

fn main() -> std::process::ExitCode {
    unsafe {
        log_event(format_args!(
            "X Duo started pid={} webkit={}.{}.{} autoplay=deny cache=moderate page-cache=disabled compositing=software opfs=enabled web-process-memory-target-mb={WEB_PROCESS_MEMORY_LIMIT_MB}",
            std::process::id(),
            webkit_get_major_version(),
            webkit_get_minor_version(),
            webkit_get_micro_version()
        ));
    }
    match run() {
        Ok(status) => {
            log_event(format_args!("X Duo exited status={status}"));
            std::process::ExitCode::from(status as u8)
        }
        Err(error) => {
            log_event(format_args!("X Duo startup error: {error}"));
            std::process::ExitCode::FAILURE
        }
    }
}
