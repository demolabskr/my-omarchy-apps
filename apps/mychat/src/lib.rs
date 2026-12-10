//! Bridges the nested Sway output identity and its Wayland resize notifications.
use std::{
    env,
    ffi::{c_char, c_void},
    os::unix::net::UnixDatagram,
};

type OutputFn = unsafe extern "C" fn(*mut c_void, *const c_char);

/// # Safety
/// Called by Sway with a valid output, allocator and renderer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wlr_output_init_render(
    output: *mut c_void,
    allocator: *mut c_void,
    renderer: *mut c_void,
) -> bool {
    unsafe {
        let init: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool =
            std::mem::transmute(libc::dlsym(
                libc::RTLD_NEXT,
                c"wlr_output_init_render".as_ptr(),
            ));
        let ready = init(output, allocator, renderer);
        let is_wayland = libc::dlsym(libc::RTLD_NEXT, c"wlr_output_is_wl".as_ptr());
        if ready && !is_wayland.is_null() {
            let is_wayland: unsafe extern "C" fn(*mut c_void) -> bool =
                std::mem::transmute(is_wayland);
            if is_wayland(output) {
                for (symbol, value) in [
                    (c"wlr_wl_output_set_title", c"마이채팅"),
                    (c"wlr_wl_output_set_app_id", c"mychat"),
                ] {
                    let address = libc::dlsym(libc::RTLD_NEXT, symbol.as_ptr());
                    if !address.is_null() {
                        let set: OutputFn = std::mem::transmute(address);
                        set(output, value.as_ptr());
                    }
                }
            }
        }
        ready
    }
}

/// # Safety
/// Called by Sway with a valid xdg toplevel.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wlr_xdg_toplevel_set_resizing(
    toplevel: *mut c_void,
    resizing: bool,
) -> u32 {
    let set: unsafe extern "C" fn(*mut c_void, bool) -> u32 = unsafe {
        std::mem::transmute(libc::dlsym(
            libc::RTLD_NEXT,
            c"wlr_xdg_toplevel_set_resizing".as_ptr(),
        ))
    };
    let serial = unsafe { set(toplevel, resizing) };
    if !resizing
        && let Some(path) = env::var_os("MYCHAT_RESIZE_SOCKET")
        && let Ok(socket) = UnixDatagram::unbound()
    {
        let _ = socket.set_nonblocking(true);
        let _ = socket.send_to(b"resize", path);
    }
    serial
}
