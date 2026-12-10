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

#[link(name = "gtk-3")]
unsafe extern "C" {
    pub fn gtk_application_new(id: Str, flags: c_int) -> Object;
    pub fn gtk_application_window_new(app: Object) -> Object;
    pub fn gtk_window_set_title(window: Object, title: Str);
    pub fn gtk_window_set_default_size(window: Object, width: c_int, height: c_int);
    pub fn gtk_window_present(window: Object);
    pub fn gtk_window_set_titlebar(window: Object, titlebar: Object);
    pub fn gtk_header_bar_new() -> Object;
    pub fn gtk_header_bar_set_title(bar: Object, title: Str);
    pub fn gtk_header_bar_set_show_close_button(bar: Object, shown: c_int);
    pub fn gtk_header_bar_pack_end(bar: Object, child: Object);
    pub fn gtk_window_set_transient_for(window: Object, parent: Object);
    pub fn gtk_window_set_modal(window: Object, modal: c_int);
    pub fn gtk_window_set_position(window: Object, position: c_int);
    pub fn gtk_paned_new(orientation: c_int) -> Object;
    pub fn gtk_paned_set_position(pane: Object, position: c_int);
    pub fn gtk_paned_set_wide_handle(pane: Object, wide: c_int);
    pub fn gtk_paned_pack1(pane: Object, child: Object, resize: c_int, shrink: c_int);
    pub fn gtk_paned_pack2(pane: Object, child: Object, resize: c_int, shrink: c_int);
    pub fn gtk_container_add(container: Object, child: Object);
    pub fn gtk_container_set_border_width(container: Object, width: u32);
    pub fn gtk_box_new(orientation: c_int, spacing: c_int) -> Object;
    pub fn gtk_box_set_homogeneous(container: Object, homogeneous: c_int);
    pub fn gtk_box_set_child_packing(
        container: Object,
        child: Object,
        expand: c_int,
        fill: c_int,
        padding: u32,
        pack_type: c_int,
    );
    pub fn gtk_box_pack_start(
        container: Object,
        child: Object,
        expand: c_int,
        fill: c_int,
        padding: u32,
    );
    pub fn gtk_button_new_with_label(label: Str) -> Object;
    pub fn gtk_button_new_from_icon_name(icon: Str, size: c_int) -> Object;
    pub fn gtk_separator_new(orientation: c_int) -> Object;
    pub fn gtk_widget_set_tooltip_text(widget: Object, text: Str);
    pub fn gtk_widget_set_no_show_all(widget: Object, enabled: c_int);
    pub fn gtk_widget_reparent(widget: Object, new_parent: Object);
    pub fn gtk_widget_grab_focus(widget: Object);
    pub fn gtk_widget_show(widget: Object);
    pub fn gtk_socket_new() -> Object;
    pub fn gtk_socket_add_id(socket: Object, window: c_ulong);
    pub fn gtk_socket_get_plug_window(socket: Object) -> Object;
    pub fn gtk_combo_box_text_new() -> Object;
    pub fn gtk_combo_box_text_append_text(combo: Object, text: Str);
    pub fn gtk_combo_box_get_active(combo: Object) -> c_int;
    pub fn gtk_combo_box_set_active(combo: Object, index: c_int);
    pub fn gtk_entry_new() -> Object;
    pub fn gtk_entry_get_text(entry: Object) -> Str;
    pub fn gtk_entry_set_text(entry: Object, text: Str);
    pub fn gtk_entry_set_placeholder_text(entry: Object, text: Str);
    pub fn gtk_entry_set_max_length(entry: Object, length: c_int);
    pub fn gtk_label_new(label: Str) -> Object;
    pub fn gtk_label_set_text(label: Object, text: Str);
    pub fn gtk_label_set_markup(label: Object, markup: Str);
    pub fn gtk_label_set_xalign(label: Object, xalign: f32);
    pub fn gtk_label_set_line_wrap(label: Object, wrap: c_int);
    pub fn gtk_widget_set_sensitive(widget: Object, sensitive: c_int);
    pub fn gtk_widget_get_style_context(widget: Object) -> Object;
    pub fn gtk_style_context_add_class(context: Object, class: Str);
    pub fn gtk_widget_show_all(widget: Object);
    pub fn gtk_widget_hide(widget: Object);
    pub fn gtk_widget_destroy(widget: Object);
    pub fn gtk_widget_set_halign(widget: Object, align: c_int);
    pub fn gtk_widget_set_valign(widget: Object, align: c_int);
    pub fn gtk_label_set_ellipsize(label: Object, mode: c_int);
}

#[link(name = "gdk-3")]
unsafe extern "C" {
    pub fn gdk_set_allowed_backends(backends: Str);
    pub fn gdk_display_get_default() -> Object;
    pub fn gdk_x11_display_get_xdisplay(display: Object) -> Object;
    pub fn gdk_x11_display_error_trap_push(display: Object);
    pub fn gdk_x11_display_error_trap_pop_ignored(display: Object);
}

#[link(name = "gio-2.0")]
unsafe extern "C" {
    pub fn g_application_run(app: Object, argc: c_int, argv: *mut Str) -> c_int;
    pub fn g_application_hold(app: Object);
    pub fn g_application_release(app: Object);
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    pub fn g_set_prgname(name: Str);
    pub fn g_idle_add_once(function: extern "C" fn(Object), data: Object) -> u32;
}

#[link(name = "gobject-2.0")]
unsafe extern "C" {
    pub fn g_object_unref(object: Object);
    pub fn g_object_get(object: Object, property: Str, ...);
    pub fn g_signal_handler_block(object: Object, handler: c_ulong);
    pub fn g_signal_handler_disconnect(object: Object, handler: c_ulong);
    pub fn g_signal_handler_unblock(object: Object, handler: c_ulong);
    pub fn g_signal_connect_data(
        object: Object,
        signal: Str,
        callback: *const c_void,
        data: Object,
        destroy: *const c_void,
        flags: c_int,
    ) -> c_ulong;
}
