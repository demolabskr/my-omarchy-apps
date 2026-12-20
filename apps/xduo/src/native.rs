use std::ffi::{c_char, c_int, c_ulong, c_void};

pub type Object = *mut c_void;
pub type Str = *const c_char;

#[repr(C)]
pub struct Allocation {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

#[repr(C)]
pub struct GError {
    pub domain: u32,
    pub code: c_int,
    pub message: Str,
}

#[link(name = "gtk-3")]
unsafe extern "C" {
    pub fn gtk_application_new(id: Str, flags: c_int) -> Object;
    pub fn gtk_application_window_new(app: Object) -> Object;
    pub fn gtk_window_set_title(window: Object, title: Str);
    pub fn gtk_window_set_default_size(window: Object, width: c_int, height: c_int);
    pub fn gtk_window_present(window: Object);
    pub fn gtk_container_add(container: Object, widget: Object);
    pub fn gtk_widget_add_events(widget: Object, events: c_int);
    pub fn gtk_widget_show_all(widget: Object);
    pub fn gtk_widget_show(widget: Object);
    pub fn gtk_widget_hide(widget: Object);
    pub fn gtk_widget_set_no_show_all(widget: Object, no_show_all: c_int);
    pub fn gtk_widget_destroy(widget: Object);
    pub fn gtk_widget_set_halign(widget: Object, align: c_int);
    pub fn gtk_widget_set_valign(widget: Object, align: c_int);
    pub fn gtk_widget_get_clipboard(widget: Object, selection: Object) -> Object;
    pub fn gtk_clipboard_set_text(clipboard: Object, text: Str, len: c_int);
    pub fn gtk_widget_grab_focus(widget: Object);
    pub fn gtk_paned_new(orientation: c_int) -> Object;
    pub fn gtk_paned_set_position(paned: Object, position: c_int);
    pub fn gtk_paned_pack1(paned: Object, child: Object, resize: c_int, shrink: c_int);
    pub fn gtk_paned_pack2(paned: Object, child: Object, resize: c_int, shrink: c_int);
    pub fn gtk_box_new(orientation: c_int, spacing: c_int) -> Object;
    pub fn gtk_box_pack_start(
        container: Object,
        child: Object,
        expand: c_int,
        fill: c_int,
        padding: u32,
    );
    pub fn gtk_widget_set_margin_start(widget: Object, margin: c_int);
    pub fn gtk_style_context_add_class(context: Object, class: Str);
    pub fn gtk_widget_get_style_context(widget: Object) -> Object;
    pub fn gtk_label_new(text: Str) -> Object;
    pub fn gtk_button_new_with_label(text: Str) -> Object;
    pub fn gtk_button_set_label(button: Object, text: Str);
}

#[link(name = "gdk-3")]
unsafe extern "C" {
    pub fn gdk_atom_intern_static_string(name: Str) -> Object;
    pub fn gdk_event_get_button(event: Object, button: *mut u32) -> c_int;
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    pub fn g_set_prgname(name: Str);
    pub fn g_date_time_new_now_local() -> Object;
    pub fn g_date_time_format_iso8601(time: Object) -> *mut c_char;
    pub fn g_date_time_unref(time: Object);
    pub fn g_free(memory: Object);
    pub fn g_quark_to_string(quark: u32) -> Str;
    pub fn g_source_remove(id: u32) -> c_int;
    pub fn g_timeout_add_full(
        priority: c_int,
        interval: u32,
        callback: extern "C" fn(Object) -> c_int,
        data: Object,
        notify: unsafe extern "C" fn(Object),
    ) -> u32;
}

#[link(name = "gio-2.0")]
unsafe extern "C" {
    pub fn webkit_get_major_version() -> u32;
    pub fn webkit_get_minor_version() -> u32;
    pub fn webkit_get_micro_version() -> u32;
    pub fn g_application_run(app: Object, argc: c_int, argv: *mut Str) -> c_int;
}

#[link(name = "gobject-2.0")]
unsafe extern "C" {
    pub fn g_object_new(object_type: usize, first_property_name: Str, ...) -> Object;
    pub fn g_object_ref(object: Object) -> Object;
    pub fn g_object_get_data(object: Object, key: Str) -> Object;
    pub fn g_object_set_data(object: Object, key: Str, data: Object);
    pub fn g_object_get(object: Object, property: Str, ...);
    pub fn g_object_unref(object: Object);
    pub fn g_signal_connect_data(
        object: Object,
        signal: Str,
        callback: *const c_void,
        data: Object,
        destroy: Option<extern "C" fn(Object, Object)>,
        flags: c_int,
    ) -> c_ulong;
    pub fn g_signal_connect_object(
        object: Object,
        signal: Str,
        callback: *const c_void,
        other: Object,
        flags: c_int,
    ) -> c_ulong;
}

#[link(name = "webkit2gtk-4.1")]
unsafe extern "C" {
    pub fn webkit_website_data_manager_new(first_option: Str, ...) -> Object;
    pub fn webkit_web_context_get_type() -> usize;
    pub fn webkit_memory_pressure_settings_new() -> Object;
    pub fn webkit_memory_pressure_settings_set_memory_limit(settings: Object, limit: u32);
    pub fn webkit_memory_pressure_settings_set_kill_threshold(settings: Object, threshold: f64);
    pub fn webkit_memory_pressure_settings_free(settings: Object);
    pub fn webkit_web_context_set_cache_model(context: Object, model: c_int);
    pub fn webkit_web_context_get_cookie_manager(context: Object) -> Object;
    pub fn webkit_cookie_manager_set_persistent_storage(
        manager: Object,
        filename: Str,
        storage: c_int,
    );
    pub fn webkit_web_view_get_type() -> usize;
    pub fn webkit_website_policies_new_with_policies(first_policy: Str, ...) -> Object;
    pub fn webkit_web_view_new_with_related_view(view: Object) -> Object;
    pub fn webkit_web_view_get_settings(view: Object) -> Object;
    pub fn webkit_settings_set_hardware_acceleration_policy(settings: Object, policy: c_int);
    pub fn webkit_settings_set_media_playback_requires_user_gesture(
        settings: Object,
        enabled: c_int,
    );
    pub fn webkit_settings_set_enable_page_cache(settings: Object, enabled: c_int);
    pub fn webkit_settings_get_all_features() -> Object;
    pub fn webkit_feature_list_find(features: Object, identifier: Str) -> Object;
    pub fn webkit_settings_set_feature_enabled(settings: Object, feature: Object, enabled: c_int);
    pub fn webkit_feature_list_unref(features: Object);
    pub fn webkit_web_view_get_uri(view: Object) -> Str;
    pub fn webkit_web_view_get_page_id(view: Object) -> u64;
    pub fn webkit_web_view_load_uri(view: Object, uri: Str);
    pub fn webkit_web_view_can_go_back(view: Object) -> c_int;
    pub fn webkit_web_view_go_back(view: Object);
    pub fn webkit_web_view_reload(view: Object);
}
