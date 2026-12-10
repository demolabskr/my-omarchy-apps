//! Linux uses the NSH text selection and clipboard shortcuts directly.
#[allow(dead_code)]
pub enum Gesture {
    Drag { x0: i32, y0: i32, x1: i32, y1: i32 },
    SelectAll,
}
pub fn take_gesture() -> Option<Gesture> {
    None
}
pub fn take_result() -> u8 {
    0
}
pub fn size_px(_: isize) -> i32 {
    0
}
pub fn show(_: isize, _: i32, _: i32, _: bool) {}
pub fn hide() {}
