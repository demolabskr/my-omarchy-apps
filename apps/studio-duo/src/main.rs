mod accounts;
mod browser;
mod native;

use accounts::{Accounts, Channel, STUDIO, channel_url};
use native::*;
use std::env;
use std::ffi::{CStr, CString};
use std::io;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

const ID: &CStr = c"local.studio-duo.App";

#[derive(Clone, Copy)]
struct View {
    id: usize,
    native: browser::WindowId,
    socket: Object,
    removed_handler: std::ffi::c_ulong,
}

struct App {
    app: Object,
    root: PathBuf,
    accounts: Accounts,
    korean: bool,
    window: Object,
    controls: Object,
    placeholders: [Object; 2],
    slots: [Object; 2],
    views: [Option<View>; 2],
    registration: Object,
    registration_status: Object,
    combo_handlers: [std::ffi::c_ulong; 2],
    entry: Object,
    url: Object,
    profiles: Object,
    combos: [Object; 2],
    status: Object,
    busy: bool,
}

impl App {
    fn text<'a>(&self, korean: &'a CStr, english: &'a CStr) -> &'a CStr {
        if self.korean { korean } else { english }
    }

    fn status(&self, text: &CStr) {
        unsafe {
            gtk_label_set_text(self.status, text.as_ptr());
            if text.is_empty() {
                gtk_widget_hide(self.status);
            } else {
                gtk_widget_show(self.status);
            }
        }
    }

    fn registration_message(&self, text: &CStr) {
        unsafe { gtk_label_set_text(self.registration_status, text.as_ptr()) };
    }

    fn error(&self, message: &str) {
        if let Ok(message) = CString::new(message) {
            self.status(&message);
        }
    }

    fn append(&self, name: &CStr) {
        for combo in self.combos {
            unsafe { gtk_combo_box_text_append_text(combo, name.as_ptr()) };
        }
    }

    fn selected(&self) -> [Option<usize>; 2] {
        self.combos.map(|combo| {
            let index = unsafe { gtk_combo_box_get_active(combo) };
            usize::try_from(index - 1).ok()
        })
    }
}

fn connect(
    object: Object,
    signal: &CStr,
    callback: *const std::ffi::c_void,
    data: *mut App,
) -> std::ffi::c_ulong {
    unsafe { g_signal_connect_data(object, signal.as_ptr(), callback, data.cast(), null(), 0) }
}

fn pack(container: Object, child: Object, grow: bool) {
    unsafe { gtk_box_pack_start(container, child, grow.into(), grow.into(), 0) };
}

fn label(text: &CStr) -> Object {
    unsafe {
        let label = gtk_label_new(text.as_ptr());
        gtk_label_set_xalign(label, 0.);
        gtk_label_set_line_wrap(label, 1);
        label
    }
}

extern "C" fn add_channel(_: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<App>() };
    if state.busy {
        return;
    }
    let name = unsafe { CStr::from_ptr(gtk_entry_get_text(state.entry)) }.to_string_lossy();
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        state
            .registration_message(state.text(c"채널 이름을 입력하세요.", c"Enter a channel name."));
        return;
    }
    if state
        .accounts
        .channels
        .iter()
        .any(|channel| channel.name == name)
    {
        state.registration_message(state.text(
            c"이미 등록된 이름입니다.",
            c"This name is already registered.",
        ));
        return;
    }
    let input = unsafe { CStr::from_ptr(gtk_entry_get_text(state.url)) }.to_string_lossy();
    let Some(url) = channel_url(&input) else {
        state.registration_message(state.text(
            c"Studio 채널 주소나 UC로 시작하는 채널 ID를 입력하세요.",
            c"Enter the Studio channel URL or a channel ID beginning with UC.",
        ));
        return;
    };
    let ids = state.accounts.profile_ids();
    let selected = unsafe { gtk_combo_box_get_active(state.profiles) };
    let reuse = usize::try_from(selected - 1)
        .ok()
        .and_then(|index| ids.get(index).copied());
    if reuse.is_some() && url == STUDIO {
        state.registration_message(state.text(
            c"같은 로그인에 채널을 추가하려면 채널 주소가 필요합니다.",
            c"A channel URL is required when reusing a sign-in profile.",
        ));
        return;
    }
    let profile = reuse.unwrap_or_else(|| ids.last().map_or(0, |id| id + 1));
    if state
        .accounts
        .channels
        .iter()
        .any(|channel| channel.profile == profile && channel.url == url)
    {
        state.registration_message(state.text(
            c"이 로그인에 이미 등록된 채널입니다.",
            c"This channel is already registered for that sign-in.",
        ));
        return;
    }
    let mut next = state.accounts.clone();
    next.panels = state.selected();
    next.channels.push(Channel {
        name: name.to_owned(),
        profile,
        url,
    });
    if let Err(error) = next.save(&state.root) {
        state.registration_message(&CString::new(error.to_string()).unwrap_or_default());
        return;
    }
    state.accounts = next;
    let name = CString::new(name).unwrap();
    state.append(&name);
    if reuse.is_none() {
        unsafe { gtk_combo_box_text_append_text(state.profiles, name.as_ptr()) };
    }
    unsafe {
        gtk_entry_set_text(state.entry, c"".as_ptr());
        gtk_entry_set_text(state.url, c"".as_ptr());
        gtk_combo_box_set_active(
            state.profiles,
            state
                .accounts
                .profile_ids()
                .iter()
                .position(|id| *id == profile)
                .map_or(0, |index| index as i32 + 1),
        );
    }
    state.status(state.text(
        c"등록했습니다. 좌우 목록에서 채널을 선택하세요.",
        c"Channel added. Select it in either panel.",
    ));
    let dialog = state.registration;
    unsafe { gtk_widget_destroy(dialog) };
}

struct Completion {
    state: usize,
    opened: [Option<(usize, browser::WindowId)>; 2],
    result: io::Result<()>,
}

extern "C" fn plug_removed(socket: Object, data: Object) -> i32 {
    let state = unsafe { &mut *data.cast::<App>() };
    if let Some(side) = state
        .views
        .iter()
        .position(|view| view.is_some_and(|view| view.socket == socket))
    {
        state.views[side] = None;
        unsafe { gtk_widget_show(state.placeholders[side]) };
    }
    0
}

fn retire(view: View) {
    unsafe { g_signal_handler_disconnect(view.socket, view.removed_handler) };
    browser::close(view.native);
    unsafe { gtk_widget_destroy(view.socket) };
}

fn attach(slot: Object, id: usize, native: browser::WindowId, state: *mut App) -> Option<View> {
    unsafe {
        let socket = gtk_socket_new();
        pack(slot, socket, true);
        gtk_widget_show(socket);
        gtk_socket_add_id(socket, native);
        if gtk_socket_get_plug_window(socket).is_null() {
            gtk_widget_destroy(socket);
            return None;
        }
        let removed_handler = connect(socket, c"plug-removed", plug_removed as _, state);
        Some(View {
            id,
            native,
            socket,
            removed_handler,
        })
    }
}

extern "C" fn opened_complete(data: Object) {
    let completion = unsafe { Box::from_raw(data.cast::<Completion>()) };
    let raw = completion.state as *mut App;
    let state = unsafe { &mut *raw };
    state.busy = false;
    if state.window.is_null() || completion.result.is_err() {
        for (_, window) in completion.opened.into_iter().flatten() {
            browser::close(window);
        }
        if !state.window.is_null()
            && let Err(error) = completion.result
        {
            state.error(&format!(
                "{} {error}",
                state
                    .text(c"Studio를 열지 못했습니다.", c"Could not open Studio.")
                    .to_string_lossy()
            ));
            unsafe { gtk_widget_set_sensitive(state.controls, 1) };
        }
        unsafe { g_application_release(state.app) };
        return;
    }
    let previous = std::mem::take(&mut state.views);
    let mut not_attached = false;
    for (side, selected) in state.accounts.panels.into_iter().enumerate() {
        let Some(id) = selected else { continue };
        let slot = state.slots[side];
        if let Some((old_side, view)) = previous
            .iter()
            .enumerate()
            .find_map(|(index, view)| view.filter(|view| view.id == id).map(|view| (index, view)))
        {
            if side != old_side {
                unsafe {
                    gtk_widget_reparent(view.socket, slot);
                    gtk_box_set_child_packing(slot, view.socket, 1, 1, 0, 0);
                };
            }
            state.views[side] = Some(view);
        } else if let Some((_, window)) = completion.opened[side] {
            state.views[side] = attach(slot, id, window, raw);
            if state.views[side].is_none() {
                not_attached = true;
                browser::close(window);
            }
        }
    }
    for view in previous.into_iter().flatten() {
        if !state
            .views
            .iter()
            .flatten()
            .any(|active| active.socket == view.socket)
        {
            retire(view);
        }
    }
    for (side, placeholder) in state.placeholders.into_iter().enumerate() {
        unsafe {
            if state.views[side].is_some() {
                gtk_widget_hide(placeholder);
            } else {
                gtk_widget_show(placeholder);
            }
        }
    }
    unsafe { gtk_widget_set_sensitive(state.controls, 1) };
    if not_attached {
        state.status(state.text(
            c"브라우저 창 연결에 실패했습니다. 다시 열기를 눌러 주세요.",
            c"Could not attach the browser. Choose Reopen.",
        ));
    } else {
        state.status(c"");
    }
    unsafe { g_application_release(state.app) };
}

fn refresh(state: &mut App) {
    if state.busy || state.window.is_null() {
        return;
    }
    state.busy = true;
    state.status(state.text(c"Studio 패널을 여는 중…", c"Opening Studio panels…"));
    unsafe {
        gtk_widget_set_sensitive(state.controls, 0);
        g_application_hold(state.app);
    }
    let root = state.root.clone();
    let accounts = state.accounts.clone();
    let loaded = state.views.map(|view| view.map(|view| view.id));
    let pointer = state as *mut App as usize;
    std::thread::spawn(move || {
        let mut opened = [None, None];
        let result = (|| {
            for (side, id) in accounts.panels.into_iter().enumerate() {
                if let Some(id) = id
                    && !loaded.contains(&Some(id))
                {
                    opened[side] =
                        Some((id, browser::open_channel(&root, &accounts.channels[id])?));
                }
            }
            Ok(())
        })();
        let completion = Box::new(Completion {
            state: pointer,
            opened,
            result,
        });
        unsafe { g_idle_add_once(opened_complete, Box::into_raw(completion).cast()) };
    });
}

extern "C" fn refresh_clicked(_: Object, data: Object) {
    refresh(unsafe { &mut *data.cast::<App>() });
}

extern "C" fn selection_changed(combo: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<App>() };
    if state.busy {
        return;
    }
    let mut next = state.accounts.clone();
    next.panels = state.selected();
    if next.panels[0].is_some() && next.panels[0] == next.panels[1] {
        let side = usize::from(combo == state.combos[1]);
        next.panels[1 - side] = state.accounts.panels[side];
    }
    let result = next.save(&state.root);
    if result.is_ok() {
        state.accounts = next;
    }
    for ((combo, id), handler) in state
        .combos
        .into_iter()
        .zip(state.accounts.panels)
        .zip(state.combo_handlers)
    {
        unsafe {
            g_signal_handler_block(combo, handler);
            gtk_combo_box_set_active(combo, id.map_or(0, |value| value as i32 + 1));
            g_signal_handler_unblock(combo, handler);
        }
    }
    match result {
        Ok(()) => refresh(state),
        Err(error) => state.error(&error.to_string()),
    }
}

extern "C" fn registration_destroyed(_: Object, data: Object) {
    unsafe { (*data.cast::<App>()).registration = null_mut() };
}

extern "C" fn register_channel(_: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<App>() };
    if !state.registration.is_null() {
        unsafe { gtk_window_present(state.registration) };
        return;
    }
    unsafe {
        let dialog = gtk_application_window_new(state.app);
        state.registration = dialog;
        gtk_window_set_title(
            dialog,
            state.text(c"채널 등록", c"Register a channel").as_ptr(),
        );
        gtk_window_set_transient_for(dialog, state.window);
        gtk_window_set_modal(dialog, 1);
        gtk_window_set_position(dialog, 4);
        gtk_window_set_default_size(dialog, 480, 240);
        connect(dialog, c"destroy", registration_destroyed as _, data.cast());
        let form = gtk_box_new(1, 10);
        gtk_container_set_border_width(form, 20);
        gtk_container_add(dialog, form);
        let heading = label(c"");
        gtk_label_set_markup(
            heading,
            state
                .text(
                    c"<span size='large' weight='bold'>채널 등록</span>",
                    c"<span size='large' weight='bold'>Register a channel</span>",
                )
                .as_ptr(),
        );
        pack(form, heading, false);

        let actions = gtk_box_new(0, 8);
        gtk_widget_set_halign(actions, 2);
        let entry = gtk_entry_new();
        state.entry = entry;
        gtk_entry_set_max_length(entry, 64);
        gtk_entry_set_placeholder_text(entry, state.text(c"채널 이름", c"Channel name").as_ptr());
        let url = gtk_entry_new();
        state.url = url;
        gtk_entry_set_max_length(url, 400);
        gtk_entry_set_placeholder_text(
            url,
            state
                .text(
                    c"Studio 채널 주소 또는 UC… ID",
                    c"Studio channel URL or UC… ID",
                )
                .as_ptr(),
        );
        let profiles = gtk_combo_box_text_new();
        state.profiles = profiles;
        gtk_combo_box_text_append_text(
            profiles,
            state
                .text(c"새 Google 로그인 프로필", c"New Google sign-in profile")
                .as_ptr(),
        );
        for id in state.accounts.profile_ids() {
            if let Some(channel) = state
                .accounts
                .channels
                .iter()
                .find(|channel| channel.profile == id)
                && let Ok(name) = CString::new(channel.name.as_str())
            {
                gtk_combo_box_text_append_text(profiles, name.as_ptr());
            }
        }
        gtk_combo_box_set_active(profiles, 0);
        let add = gtk_button_new_with_label(state.text(c"등록", c"Add").as_ptr());
        let cancel = gtk_button_new_with_label(state.text(c"취소", c"Cancel").as_ptr());
        gtk_style_context_add_class(
            gtk_widget_get_style_context(add),
            c"suggested-action".as_ptr(),
        );
        for (title, field) in [
            (state.text(c"채널 이름", c"Channel name"), entry),
            (
                state.text(c"Studio 주소 또는 채널 ID", c"Studio URL or channel ID"),
                url,
            ),
            (
                state.text(c"Google 로그인 프로필", c"Google sign-in profile"),
                profiles,
            ),
        ] {
            let field_box = gtk_box_new(1, 4);
            pack(field_box, label(title), false);
            pack(field_box, field, false);
            pack(form, field_box, false);
        }
        pack(actions, cancel, false);
        pack(actions, add, false);
        connect(url, c"activate", add_channel as _, data.cast());
        connect(add, c"clicked", add_channel as _, data.cast());
        connect(cancel, c"clicked", cancel_registration as _, data.cast());
        state.registration_status = label(state.text(
            c"같은 Google 계정의 채널은 기존 로그인 프로필을 선택하세요.",
            c"For channels on the same Google account, choose its existing sign-in profile.",
        ));
        gtk_style_context_add_class(
            gtk_widget_get_style_context(state.registration_status),
            c"dim-label".as_ptr(),
        );
        pack(form, state.registration_status, false);
        pack(form, actions, false);
        gtk_widget_show_all(dialog);
        gtk_widget_grab_focus(entry);
    }
}

extern "C" fn cancel_registration(_: Object, data: Object) {
    let dialog = unsafe { (*data.cast::<App>()).registration };
    unsafe { gtk_widget_destroy(dialog) };
}

extern "C" fn destroyed(_: Object, data: Object) {
    let (registration, views) = unsafe {
        let state = &mut *data.cast::<App>();
        state.window = null_mut();
        (state.registration, std::mem::take(&mut state.views))
    };
    for view in views.into_iter().flatten() {
        unsafe { g_signal_handler_disconnect(view.socket, view.removed_handler) };
        browser::close(view.native);
    }
    if !registration.is_null() {
        unsafe { gtk_widget_destroy(registration) };
    }
}

extern "C" fn arrange(data: Object) {
    if let Err(error) = browser::present_workspace() {
        let state = unsafe { &*data.cast::<App>() };
        if !state.window.is_null() {
            state.error(&error.to_string());
        }
    }
}

extern "C" fn initial_split(pane: Object, allocation: *const Allocation, _: Object) {
    unsafe {
        let mut positioned = 0_i32;
        g_object_get(
            pane,
            c"position-set".as_ptr(),
            &mut positioned as *mut i32,
            null::<std::ffi::c_char>(),
        );
        if positioned == 0 && (*allocation).width > 1 {
            gtk_paned_set_position(pane, (*allocation).width / 2);
        }
    }
}

extern "C" fn activate(app: Object, data: Object) {
    let state = unsafe { &mut *data.cast::<App>() };
    if !state.window.is_null() {
        unsafe {
            gtk_window_present(state.window);
            g_idle_add_once(arrange, data);
        }
        return;
    }
    unsafe {
        let window = gtk_application_window_new(app);
        state.window = window;
        gtk_window_set_title(window, c"YouTube Studio Duo".as_ptr());
        gtk_window_set_default_size(window, 1360, 820);
        connect(window, c"destroy", destroyed as _, data.cast());

        let header = gtk_header_bar_new();
        gtk_header_bar_set_title(header, c"YouTube Studio Duo".as_ptr());
        gtk_header_bar_set_show_close_button(header, 1);
        gtk_window_set_titlebar(window, header);
        for (icon, tooltip, callback) in [
            (
                c"list-add-symbolic",
                state.text(c"채널 등록", c"Register channel"),
                register_channel as extern "C" fn(Object, Object),
            ),
            (
                c"view-refresh-symbolic",
                state.text(c"패널 다시 열기", c"Reopen panels"),
                refresh_clicked,
            ),
        ] {
            let button = gtk_button_new_from_icon_name(icon.as_ptr(), 1);
            gtk_widget_set_tooltip_text(button, tooltip.as_ptr());
            gtk_style_context_add_class(gtk_widget_get_style_context(button), c"flat".as_ptr());
            gtk_header_bar_pack_end(header, button);
            connect(button, c"clicked", callback as _, data.cast());
        }

        let content = gtk_box_new(1, 0);
        let selectors = gtk_box_new(0, 12);
        state.controls = selectors;
        gtk_container_set_border_width(selectors, 8);
        gtk_box_set_homogeneous(selectors, 1);
        let panels = gtk_paned_new(0);
        gtk_paned_set_wide_handle(panels, 1);
        connect(panels, c"size-allocate", initial_split as _, data.cast());
        gtk_container_add(window, content);
        pack(content, selectors, false);
        pack(content, gtk_separator_new(0), false);
        pack(content, panels, true);
        for (side, title) in [
            state.text(c"왼쪽", c"Left"),
            state.text(c"오른쪽", c"Right"),
        ]
        .into_iter()
        .enumerate()
        {
            let selector = gtk_box_new(0, 8);
            let combo = gtk_combo_box_text_new();
            state.combos[side] = combo;
            gtk_combo_box_text_append_text(
                combo,
                state.text(c"채널 선택", c"Choose a channel").as_ptr(),
            );
            pack(selectors, selector, true);
            pack(selector, label(title), false);
            pack(selector, combo, true);

            let slot = gtk_box_new(1, 0);
            state.slots[side] = slot;
            let message = gtk_label_new(
                state
                    .text(c"위에서 채널을 선택하세요", c"Choose a channel above")
                    .as_ptr(),
            );
            gtk_style_context_add_class(
                gtk_widget_get_style_context(message),
                c"dim-label".as_ptr(),
            );
            gtk_widget_set_halign(message, 3);
            gtk_widget_set_valign(message, 3);
            state.placeholders[side] = message;
            pack(slot, message, true);
            if side == 0 {
                gtk_paned_pack1(panels, slot, 1, 1);
            } else {
                gtk_paned_pack2(panels, slot, 1, 1);
            }
        }
        for channel in &state.accounts.channels {
            if let Ok(name) = CString::new(channel.name.as_str()) {
                state.append(&name);
            }
        }
        for (side, (combo, id)) in state
            .combos
            .into_iter()
            .zip(state.accounts.panels)
            .enumerate()
        {
            gtk_combo_box_set_active(combo, id.map_or(0, |value| value as i32 + 1));
            state.combo_handlers[side] =
                connect(combo, c"changed", selection_changed as _, data.cast());
        }
        state.status = label(c"");
        gtk_label_set_line_wrap(state.status, 0);
        gtk_label_set_ellipsize(state.status, 3);
        gtk_widget_set_no_show_all(state.status, 1);
        gtk_style_context_add_class(
            gtk_widget_get_style_context(state.status),
            c"dim-label".as_ptr(),
        );
        pack(content, state.status, false);
        gtk_widget_show_all(window);
        g_idle_add_once(arrange, data);
    }
    if state.accounts.panels.iter().any(Option::is_some) {
        refresh(state);
    }
}

fn run() -> io::Result<i32> {
    let home = PathBuf::from(env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is unset"))?);
    let xdg = |variable: &str, fallback: &str| {
        env::var_os(variable)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(fallback))
    };
    let root = xdg("XDG_DATA_HOME", ".local/share").join("studio-duo");
    let language =
        std::fs::read_to_string(xdg("XDG_CONFIG_HOME", ".config").join("omarchy/language"))
            .or_else(|_| env::var("LANG").map_err(io::Error::other))
            .unwrap_or_default();
    let accounts = Accounts::load(&root)?;
    unsafe {
        gdk_set_allowed_backends(c"x11".as_ptr());
        g_set_prgname(ID.as_ptr());
        let app = gtk_application_new(ID.as_ptr(), 0);
        let mut state = App {
            app,
            root,
            accounts,
            korean: language.trim_start().starts_with("ko"),
            window: null_mut(),
            controls: null_mut(),
            placeholders: [null_mut(); 2],
            slots: [null_mut(); 2],
            views: [None; 2],
            registration: null_mut(),
            registration_status: null_mut(),
            combo_handlers: [0; 2],
            entry: null_mut(),
            url: null_mut(),
            profiles: null_mut(),
            combos: [null_mut(); 2],
            status: null_mut(),
            busy: false,
        };
        connect(app, c"activate", activate as _, &mut state);
        let status = g_application_run(app, 0, null_mut());
        g_object_unref(app);
        Ok(status)
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => std::process::ExitCode::from(code as u8),
        Err(error) => {
            eprintln!("YouTube Studio Duo: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
