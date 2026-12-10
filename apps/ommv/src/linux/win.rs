use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gdk, gio, glib, prelude::*};
use nsh_platform_linux::{App as NshApp, AppOptions, AppView, Root, gtk4 as gtk};

use crate::{APP_ID, APP_NAME, prefs::Rect};

thread_local! {
    static WINDOW: RefCell<Option<gtk::ApplicationWindow>> = const { RefCell::new(None) };
    static VIEW: RefCell<Option<Rc<AppView>>> = const { RefCell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static CLOSE_REQUEST: Cell<bool> = const { Cell::new(false) };
    static ZOOM_WHEEL: Cell<i32> = const { Cell::new(0) };
}

fn window() -> Option<gtk::ApplicationWindow> {
    WINDOW.with_borrow(Clone::clone)
}

fn open_window(app: &gtk::Application) {
    if let Some(window) = window() {
        window.present();
        return;
    }

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .default_width(1100)
        .default_height(800)
        .build();
    let view = AppView::new(AppOptions {
        app_id: APP_ID.into(),
        title: APP_NAME.into(),
        ..Default::default()
    });
    window.set_child(Some(&view.widget()));
    WINDOW.with_borrow_mut(|current| *current = Some(window.clone()));
    view.load(NshApp::Rust(
        Root::of::<crate::App>().tokens(crate::theme_tokens()),
    ));
    VIEW.with_borrow_mut(|current| *current = Some(view));
    window.present();
}

pub fn run() -> glib::ExitCode {
    glib::set_prgname(Some(APP_ID));
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    let fullscreen = gio::SimpleAction::new("fullscreen", None);
    fullscreen.connect_activate(|_, _| {
        if let Some(window) = window() {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
            }
        }
    });
    app.add_action(&fullscreen);
    app.set_accels_for_action("app.fullscreen", &["F11"]);
    app.connect_activate(open_window);
    app.connect_open(|app, files, _| {
        let paths = files.iter().filter_map(gio::File::path);
        if window().is_some() {
            crate::single::push_paths(crate::pick_launch_files(paths));
        } else {
            let _ = crate::LAUNCH_FILES.set(crate::pick_launch_files(paths));
        }
        open_window(app);
    });
    let files = crate::launch_files()
        .into_iter()
        .map(PathBuf::into_os_string);
    let args: Vec<_> = std::iter::once(APP_NAME.into()).chain(files).collect();
    app.run_with_args_os(&args)
}

pub fn main_window() -> Option<isize> {
    window().map(|_| 1)
}

pub fn set_title(_: isize, title: &str) {
    if let Some(window) = window() {
        window.set_title(Some(title));
    }
}

pub fn restore_and_maximize(_: isize, bounds: Option<Rect>, _: Option<Rect>) {
    if let Some(window) = window() {
        if let Some(bounds) = bounds {
            window.set_default_size(bounds.width, bounds.height);
        }
        window.maximize();
    }
}

pub fn snapshot(_: isize) -> Option<(Rect, Rect)> {
    let window = window()?;
    let monitor = WidgetExt::display(&window)
        .monitor_at_surface(&window.surface()?)?
        .geometry();
    let bounds = Rect {
        x: 0,
        y: 0,
        width: window.default_width(),
        height: window.default_height(),
    };
    let display = Rect {
        x: monitor.x(),
        y: monitor.y(),
        width: monitor.width(),
        height: monitor.height(),
    };
    Some((bounds, display))
}

pub fn install_close_guard(_: isize) {
    let Some(window) = window() else { return };
    window.connect_close_request(|_| {
        if DIRTY.with(Cell::get) {
            CLOSE_REQUEST.with(|pending| pending.set(true));
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    scroll.connect_scroll(|controller, _, dy| {
        if controller
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK)
            && dy != 0.0
        {
            ZOOM_WHEEL.with(|wheel| wheel.set(if dy < 0.0 { 1 } else { -1 }));
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(scroll);
}

pub fn take_zoom_wheel() -> i32 {
    ZOOM_WHEEL.with(|wheel| wheel.replace(0))
}
pub fn set_dirty(dirty: bool) {
    DIRTY.with(|state| state.set(dirty));
}
pub fn take_close_request() -> bool {
    CLOSE_REQUEST.with(|pending| pending.replace(false))
}

pub fn close(_: isize) {
    set_dirty(false);
    if let Some(window) = window() {
        window.close();
    }
}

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

pub async fn ask(_: isize, text: String, buttons: Buttons, icon: Icon) -> Choice {
    let Some(window) = window() else {
        return Choice::Cancel;
    };
    let labels = match buttons {
        Buttons::YesNoCancel => vec!["취소", "아니요", "예"],
        Buttons::OkCancel => vec!["취소", "확인"],
    };
    let title = match icon {
        Icon::Info => APP_NAME,
        Icon::Warning => "확인",
        Icon::Error => "오류",
    };
    let dialog = gtk::AlertDialog::builder()
        .message(title)
        .detail(text)
        .modal(true)
        .buttons(labels)
        .cancel_button(0)
        .default_button(0)
        .build();
    match (buttons, dialog.choose_future(Some(&window)).await) {
        (Buttons::YesNoCancel, Ok(2)) | (Buttons::OkCancel, Ok(1)) => Choice::Yes,
        (Buttons::YesNoCancel, Ok(1)) => Choice::No,
        _ => Choice::Cancel,
    }
}

pub async fn notify(owner: isize, text: String, icon: Icon) {
    ask(owner, text, Buttons::OkCancel, icon).await;
}

fn file_dialog(title: &str) -> gtk::FileDialog {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Markdown"));
    for extension in crate::doc::MD_EXTS {
        filter.add_suffix(extension);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    gtk::FileDialog::builder()
        .title(title)
        .filters(&filters)
        .default_filter(&filter)
        .build()
}

pub async fn pick_markdown(_: isize, directory: Option<PathBuf>) -> Option<PathBuf> {
    let window = window()?;
    let dialog = file_dialog("Markdown 파일 열기");
    if let Some(directory) = directory {
        dialog.set_initial_folder(Some(&gio::File::for_path(directory)));
    }
    dialog.open_future(Some(&window)).await.ok()?.path()
}

pub async fn save_markdown(_: isize, current: Option<PathBuf>) -> Option<PathBuf> {
    let window = window()?;
    let dialog = file_dialog("다른 이름으로 저장");
    if let Some(path) = current {
        dialog.set_initial_file(Some(&gio::File::for_path(path)));
    }
    dialog.save_future(Some(&window)).await.ok()?.path()
}

pub fn reveal(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = gio::AppInfo::launch_default_for_uri(
            &gio::File::for_path(parent).uri(),
            gio::AppLaunchContext::NONE,
        );
    }
}
