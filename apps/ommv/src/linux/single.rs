use std::{cell::RefCell, path::PathBuf};

thread_local! {
    static PATHS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

pub fn push_paths(paths: impl IntoIterator<Item = PathBuf>) {
    PATHS.with_borrow_mut(|pending| pending.extend(paths));
}

pub fn take_paths() -> Vec<PathBuf> {
    PATHS.with_borrow_mut(std::mem::take)
}

pub fn mark_main(_: isize) {}
