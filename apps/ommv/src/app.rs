//! 화면 구성과 동작.

use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, time::Duration};

use nsh_base::{
    context_menu,
    editor::{Editor, EditorApi, EditorCommand, EditorSearch, EditorSearchResult, editor},
    input, menu_item, menu_separator, resize_handle, HandleEdge, text_view,
    text_view::{Block, CustomNode, Document, TextViewLinkPressEvent, TextViewMath, TextViewPart, TextViewParts},
    theme,
};
use nsh_core::{
    element::ambient::{component_ref, dark, element_ref, set_color_scheme},
    prelude::*,
};

use crate::{
    copybtn::{self, Gesture},
    doc::{self, Enc, Eol, Link, Parsed, Sig},
    prefs::{self, Prefs, Theme, Width},
    table, tex, web,
    win::{self, Buttons, Choice, Icon},
};

const TOOLBAR_H: f32 = 44.0;
const TAB_H: f32 = 32.0;
#[cfg(windows)]
const ICON_FONT: &str = "Segoe MDL2 Assets";

#[cfg(target_os = "linux")]
const ICON_FONT: &str = "sans-serif";

fn icon(windows: &'static str, linux: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { linux }
}

/* ───────────────────────── 상태 ───────────────────────── */

/// 열려 있는 문서. 바꾸지 않고 통째로 갈아 끼운다.
pub(crate) struct Loaded {
    path: PathBuf,
    name: String,
    /// 마지막으로 읽거나 저장한 본문 (줄바꿈 `\n`).
    text: String,
    enc: Enc,
    eol: Eol,
    sig: Sig,
    parsed: Parsed,
    /// 찾기용 소문자 본문 (조각별).
    haystack: Vec<String>,
}

impl Loaded {
    fn new(path: PathBuf, text: String, enc: Enc, eol: Eol, sig: Sig) -> Self {
        let dir = path.parent().map(PathBuf::from).unwrap_or_default();
        let parsed = doc::parse(&text, &dir);
        let haystack = parsed
            .chunks
            .iter()
            .map(|c| nsh_base::TextView::plain_text(c.clone()).to_lowercase())
            .collect();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Loaded {
            path,
            name,
            text,
            enc,
            eol,
            sig,
            parsed,
            haystack,
        }
    }
}

/// `Loaded` 를 가리키는 공유 핸들 (같은 문서인지는 포인터로 비교).
#[derive(Clone)]
struct DocRef(Rc<Loaded>);

impl PartialEq for DocRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for DocRef {
    type Target = Loaded;
    fn deref(&self) -> &Loaded {
        &self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Render,
    Edit,
}

#[derive(Clone, Default, PartialEq)]
struct History {
    list: Vec<PathBuf>,
    idx: usize,
}

/// 탭 하나의 상태. 지금 보고 있는 탭의 진짜 상태는 `Model` 의 신호들에 있고,
/// 다른 탭으로 옮길 때 여기에 보관했다가 돌아올 때 되돌린다.
#[derive(Clone, PartialEq)]
struct Tab {
    loaded: Option<DocRef>,
    hist: History,
    mode: Mode,
    draft: SharedString,
    dirty: bool,
    scroll_y: f32,
    active: usize,
}

impl Tab {
    fn empty() -> Self {
        Tab {
            loaded: None,
            hist: History::default(),
            mode: Mode::Render,
            draft: SharedString::default(),
            dirty: false,
            scroll_y: 0.0,
            active: 0,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Toast {
    msg: String,
    error: bool,
}

thread_local! {
    /// 조각(제목)마다 본문 안에서의 세로 위치.
    static CHUNK_Y: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    /// 문서마다 마지막 스크롤 위치 (뒤로/앞으로 이동할 때 되돌린다).
    static SCROLL_POS: RefCell<HashMap<PathBuf, f32>> = RefCell::new(HashMap::new());
    static SCROLL_Y: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    static WINDOW: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Model {
    prefs: Signal<Prefs>,
    loaded: Signal<Option<DocRef>>,
    hist: Signal<History>,
    mode: Signal<Mode>,
    /// 편집 중인 본문.
    draft: Signal<SharedString>,
    dirty: Signal<bool>,
    active: Signal<usize>,
    notice: Signal<Option<String>>,
    toast: Signal<Option<Toast>>,
    find_open: Signal<bool>,
    find_query: Signal<String>,
    find_idx: Signal<usize>,
    find_count: Signal<usize>,
    editor_find: Signal<Option<EditorSearch>>,
    saving: Signal<bool>,
    #[cfg(target_os = "linux")]
    exporting_pdf: Signal<bool>,
    /// 열린 탭들 (비어 있으면 열린 문서가 없는 것). `cur` 번째 항목은 낡은 자리표시이고 진짜 상태는 신호들에 있다.
    tabs: Signal<Vec<Tab>>,
    cur: Signal<usize>,
    scroll: ElementRef,
    editor: ComponentRef<Editor>,
}

impl Model {
    fn new() -> Self {
        Model {
            prefs: signal(prefs::load()),
            loaded: signal(None),
            hist: signal(History::default()),
            mode: signal(Mode::Render),
            draft: signal(SharedString::default()),
            dirty: signal(false),
            active: signal(0),
            notice: signal(None),
            toast: signal(None),
            find_open: signal(false),
            find_query: signal(String::new()),
            find_idx: signal(0),
            find_count: signal(0),
            editor_find: signal(None),
            saving: signal(false),
            #[cfg(target_os = "linux")]
            exporting_pdf: signal(false),
            tabs: signal(Vec::new()),
            cur: signal(0),
            scroll: element_ref(),
            editor: component_ref::<Editor>(),
        }
    }

    fn window(self) -> Option<isize> {
        WINDOW.with(|w| w.get())
    }

    fn owner(self) -> isize {
        self.window().unwrap_or(0)
    }

    fn say(self, msg: impl Into<String>, error: bool) {
        let msg = msg.into();
        self.toast.set(Some(Toast {
            msg: msg.clone(),
            error,
        }));
        set_timeout(Duration::from_millis(if error { 4000 } else { 1800 }), move || {
            if self.toast.get().is_some_and(|t| t.msg == msg) {
                self.toast.set(None);
            }
        });
    }

    /// 문서 전체를 Markdown 원문으로 복사한다.
    fn copy_all(self) {
        if self.loaded.get().is_none() {
            return;
        }
        set_clipboard(self.current_text());
        self.say("문서 전체를 복사했어요 (Markdown 원문)", false);
    }

    /// 본문에서 드래그·더블클릭·Ctrl+A 로 글을 선택했을 법할 때, 선택 영역 위에 복사 단추를 띄운다.
    fn on_gesture(self, g: Gesture) {
        if self.mode.get() != Mode::Render || self.loaded.get().is_none() {
            return;
        }
        let Some(owner) = self.window() else { return };
        spawn(async move {
            let Some(area) = self.scroll.measure().await else {
                return;
            };
            let ratio = pixel_ratio();
            let (left, top) = (area.page.x.0 * ratio, area.page.y.0 * ratio);
            let (width, height) = (area.frame.size.width.0 * ratio, area.frame.size.height.0 * ratio);
            let inside = |x: i32, y: i32| {
                let (x, y) = (x as f32, y as f32);
                x >= left && x < left + width && y >= top && y < top + height
            };
            let side = copybtn::size_px(owner) as f32;
            let (x, y) = match g {
                Gesture::Drag { x0, y0, x1, y1 } => {
                    if !inside(x0, y0) {
                        return;
                    }
                    // 선택의 위쪽 끝 바로 위에, 자리가 없으면 아래쪽 끝 아래에 둔다
                    let ((tx, ty), (bx, by)) = if y0 <= y1 {
                        ((x0, y0), (x1, y1))
                    } else {
                        ((x1, y1), (x0, y0))
                    };
                    let above = ty as f32 - side - 14.0 * ratio;
                    let (cx, cy) = if above >= top {
                        (tx as f32, above)
                    } else {
                        (bx as f32, by as f32 + 18.0 * ratio)
                    };
                    (cx - side / 2.0, cy)
                }
                Gesture::SelectAll => (left + width - side - 28.0 * ratio, top + 12.0 * ratio),
            };
            let x = x.clamp(left, (left + width - side).max(left));
            copybtn::show(owner, x as i32, y as i32, dark());
        });
    }

    fn fail(self, text: impl Into<String>) {
        let owner = self.owner();
        let text = text.into();
        spawn(async move { win::notify(owner, text, Icon::Error).await });
    }

    fn update_prefs(self, f: impl FnOnce(&mut Prefs)) {
        let mut p = self.prefs.get();
        f(&mut p);
        prefs::save(&p);
        self.prefs.set(p);
    }

    fn set_theme(self, theme: Theme) {
        self.update_prefs(|p| p.theme = theme);
        self.apply_theme();
        self.say(
            match theme {
                Theme::System => "테마: 시스템 설정을 따라요",
                Theme::Light => "테마: 라이트",
                Theme::Dark => "테마: 다크",
            },
            false,
        );
    }

    /// 지금 화면에 보이는 모드의 반대로 한 번에 바꾼다 (시스템 설정을 따르던 중이어도 눈에 보이게 바뀐다).
    fn toggle_theme(self) {
        self.set_theme(if dark() { Theme::Light } else { Theme::Dark });
    }

    fn apply_theme(self) {
        set_color_scheme(match self.prefs.get().theme {
            Theme::System => Appearance::System,
            Theme::Light => Appearance::Light,
            Theme::Dark => Appearance::Dark,
        });
    }

    fn current_text(self) -> String {
        match (self.mode.get(), self.loaded.get()) {
            (Mode::Edit, _) => self.draft.get().to_string(),
            (_, Some(l)) => l.text.clone(),
            _ => String::new(),
        }
    }

    fn set_dirty(self, dirty: bool) {
        if self.dirty.get() != dirty {
            self.dirty.set(dirty);
        }
        self.update_dirty_flag();
        self.refresh_title();
    }

    /// 창을 닫을 때 확인해야 하는지(어느 탭이든 저장 안 한 변경이 있는지)를 Win32 쪽에 알린다.
    fn update_dirty_flag(self) {
        let cur = self.cur.get();
        let others = self.tabs.get().iter().enumerate().any(|(i, t)| i != cur && t.dirty);
        win::set_dirty(self.dirty.get() || others);
    }

    /* ───── 탭 ───── */

    fn snapshot(self) -> Tab {
        Tab {
            loaded: self.loaded.get(),
            hist: self.hist.get(),
            mode: self.mode.get(),
            draft: self.draft.get(),
            dirty: self.dirty.get(),
            scroll_y: SCROLL_Y.with(|y| y.get()),
            active: self.active.get(),
        }
    }

    fn restore(self, t: Tab) {
        copybtn::hide();
        self.close_find();
        CHUNK_Y.with(|v| *v.borrow_mut() = vec![0.0; t.loaded.as_ref().map_or(0, |l| l.parsed.chunks.len())]);
        let y = t.scroll_y;
        self.hist.set(t.hist);
        self.mode.set(t.mode);
        self.draft.set(t.draft);
        self.active.set(t.active);
        self.notice.set(None);
        self.loaded.set(t.loaded);
        self.set_dirty(t.dirty);
        self.after_layout(move || self.scroll_to_y(y, false));
    }

    /// 열린 문서가 없는 상태로 되돌린다.
    fn clear_live(self) {
        self.restore(Tab::empty());
    }

    fn switch_to(self, i: usize) {
        let cur = self.cur.get();
        if i >= self.tabs.get().len() || i == cur {
            return;
        }
        let snap = self.snapshot();
        self.tabs.update(|t| t[cur] = snap);
        let next = self.tabs.get()[i].clone();
        self.cur.set(i);
        self.restore(next);
    }

    fn switch_by(self, step: isize) {
        let n = self.tabs.get().len() as isize;
        if n > 1 {
            self.switch_to((self.cur.get() as isize + step).rem_euclid(n) as usize);
        }
    }

    /// 파일을 새 탭으로 연다. 이미 열려 있으면 그 탭으로 옮긴다.
    fn open_tab(self, path: PathBuf) {
        let path = doc::absolute(&path);
        if !doc::is_markdown(&path) {
            return self.fail(format!("Markdown(.md) 파일만 열 수 있어요\n\n{}", path.display()));
        }
        let tabs = self.tabs.get();
        let cur = self.cur.get();
        let existing = tabs.iter().enumerate().position(|(i, t)| {
            let l = if i == cur { self.loaded.get() } else { t.loaded.clone() };
            l.is_some_and(|l| doc::same_file(&l.path, &path))
        });
        if let Some(i) = existing {
            return self.switch_to(i);
        }
        if tabs.is_empty() {
            self.navigate(path, None, true);
            if self.loaded.get().is_some() {
                self.tabs.set(vec![Tab::empty()]);
                self.cur.set(0);
            }
            return;
        }
        // 지금 탭을 보관하고 빈 탭을 만든 뒤 연다. 열기에 실패하면 되돌린다.
        let prev = self.snapshot();
        let new_index = tabs.len();
        self.tabs.update(|t| {
            t[cur] = prev.clone();
            t.push(Tab::empty());
        });
        self.cur.set(new_index);
        self.clear_live();
        self.navigate(path, None, true);
        if self.loaded.get().is_none() {
            self.tabs.update(|t| {
                t.pop();
            });
            self.cur.set(cur);
            self.restore(prev);
        }
    }

    fn close_tab(self, i: usize) {
        let tabs = self.tabs.get();
        if i >= tabs.len() {
            return;
        }
        if i == self.cur.get() {
            return self.guard("닫을", move || self.remove_tab(i));
        }
        if tabs[i].dirty {
            let name = tabs[i].loaded.as_ref().map(|l| l.name.clone()).unwrap_or_default();
            let owner = self.owner();
            spawn(async move {
                let text = format!("'{name}' 에 저장하지 않은 변경 사항이 있어요.\n저장하지 않고 닫을까요?");
                if win::ask(owner, text, Buttons::OkCancel, Icon::Warning).await == Choice::Yes {
                    self.remove_tab(i);
                }
            });
        } else {
            self.remove_tab(i);
        }
    }

    fn remove_tab(self, i: usize) {
        let mut tabs = self.tabs.get();
        let cur = self.cur.get();
        if i >= tabs.len() {
            return;
        }
        if tabs.len() == 1 {
            self.tabs.set(Vec::new());
            self.cur.set(0);
            return self.clear_live();
        }
        tabs.remove(i);
        if i == cur {
            let next = i.saturating_sub(1).min(tabs.len() - 1);
            let target = tabs[next].clone();
            self.tabs.set(tabs);
            self.cur.set(next);
            self.restore(target);
        } else {
            self.cur.set(if i < cur { cur - 1 } else { cur });
            self.tabs.set(tabs);
            self.update_dirty_flag();
        }
    }

    /// 저장 안 한 문서의 이름들 (지금 탭 포함).
    fn dirty_names(self) -> Vec<String> {
        let cur = self.cur.get();
        let mut names = Vec::new();
        for (i, t) in self.tabs.get().iter().enumerate() {
            let (dirty, loaded) = if i == cur {
                (self.dirty.get(), self.loaded.get())
            } else {
                (t.dirty, t.loaded.clone())
            };
            if dirty {
                names.push(loaded.map(|l| l.name.clone()).unwrap_or_default());
            }
        }
        names
    }

    /// 지금 보고 있지 않은 탭들의 저장 안 한 변경을 파일에 쓴다. 하나라도 못 쓰면 이유를 돌려준다.
    fn save_other_tabs(self) -> Result<(), String> {
        let cur = self.cur.get();
        let mut tabs = self.tabs.get();
        let mut errors = Vec::new();
        for (i, t) in tabs.iter_mut().enumerate() {
            if i == cur || !t.dirty {
                continue;
            }
            let Some(l) = t.loaded.clone() else { continue };
            if l.enc == Enc::EucKr {
                errors.push(format!("{}: EUC-KR 문서는 그 탭에서 직접 저장해 주세요", l.name));
            } else if doc::signature(&l.path).is_some_and(|s| s != l.sig) {
                errors.push(format!("{}: 디스크의 파일이 열어둔 뒤에 바뀌었어요", l.name));
            } else {
                match doc::save_doc(&l.path, t.draft.as_str(), l.enc, l.eol) {
                    Ok(sig) => {
                        let saved = Loaded::new(l.path.clone(), t.draft.to_string(), l.enc, l.eol, sig);
                        t.loaded = Some(DocRef(Rc::new(saved)));
                        t.dirty = false;
                    }
                    Err(e) => errors.push(format!("{}: {e}", l.name)),
                }
            }
        }
        self.tabs.set(tabs);
        self.update_dirty_flag();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    fn refresh_title(self) {
        let Some(w) = self.window() else { return };
        let title = match self.loaded.get() {
            Some(l) => format!(
                "{}{} — {}",
                if self.dirty.get() { "● " } else { "" },
                l.name,
                crate::APP_NAME
            ),
            None => crate::APP_NAME.to_owned(),
        };
        win::set_title(w, &title);
    }

    /* ───── 문서 열기 / 이동 ───── */

    /// 저장하지 않은 변경이 있으면 버릴지 묻고, 괜찮으면 `then` 을 실행한다.
    fn guard(self, what: &'static str, then: impl FnOnce() + 'static) {
        if !self.dirty.get() {
            return then();
        }
        let owner = self.owner();
        spawn(async move {
            let text = format!("저장하지 않은 변경 사항이 있어요.\n저장하지 않고 {what}까요?");
            if win::ask(owner, text, Buttons::OkCancel, Icon::Warning).await == Choice::Yes {
                self.set_dirty(false);
                then();
            }
        });
    }

    fn open_dialog(self) {
        let owner = self.owner();
        let dir = self.loaded.get().and_then(|l| l.path.parent().map(PathBuf::from));
        spawn(async move {
            if let Some(p) = win::pick_markdown(owner, dir).await {
                self.open_tab(p);
            }
        });
    }

    /// 다른 문서로 이동 (기록에 쌓는다).
    fn open(self, path: PathBuf, anchor: Option<String>) {
        self.guard("이동할", move || self.navigate(path, anchor, true));
    }

    fn navigate(self, path: PathBuf, anchor: Option<String>, push: bool) {
        let path = doc::absolute(&path);
        if !doc::is_markdown(&path) {
            return self.fail(format!("Markdown(.md) 파일만 열 수 있어요\n\n{}", path.display()));
        }
        if let Some(cur) = self.loaded.get() {
            if doc::same_file(&cur.path, &path) {
                if let Some(a) = anchor {
                    self.jump_to_anchor(&a);
                }
                return;
            }
            SCROLL_POS.with(|m| m.borrow_mut().insert(cur.path.clone(), SCROLL_Y.with(|y| y.get())));
        }
        let raw = match doc::read_doc(&path) {
            Ok(r) => r,
            Err(e) => return self.fail(format!("파일을 열 수 없어요\n\n{}\n{e}", path.display())),
        };
        if push {
            self.hist.update(|h| {
                if h.list.get(h.idx) != Some(&path) {
                    h.list.truncate(h.idx + usize::from(!h.list.is_empty()));
                    h.list.push(path.clone());
                    h.idx = h.list.len() - 1;
                }
            });
        }
        self.update_prefs(|p| p.push_recent(&path.to_string_lossy()));
        self.show(Loaded::new(path.clone(), raw.text, raw.enc, raw.eol, raw.sig));
        self.mode.set(Mode::Render);
        self.notice.set(None);
        let restore = if push {
            0.0
        } else {
            SCROLL_POS.with(|m| m.borrow().get(&path).copied().unwrap_or(0.0))
        };
        self.after_layout(move || match anchor {
            Some(a) => self.jump_to_anchor(&a),
            None => self.scroll_to_y(restore, false),
        });
    }

    fn show(self, loaded: Loaded) {
        copybtn::hide();
        CHUNK_Y.with(|v| *v.borrow_mut() = vec![0.0; loaded.parsed.chunks.len()]);
        self.active.set(0);
        self.draft.set(SharedString::from(loaded.text.clone()));
        self.loaded.set(Some(DocRef(Rc::new(loaded))));
        self.set_dirty(false);
        self.refresh_find();
    }

    fn nav(self, back: bool) {
        let h = self.hist.get();
        let next = if back {
            h.idx.checked_sub(1)
        } else {
            Some(h.idx + 1).filter(|i| *i < h.list.len())
        };
        let Some(i) = next else { return };
        let path = h.list[i].clone();
        self.guard("이동할", move || {
            self.hist.update(|h| h.idx = i);
            self.navigate(path, None, false);
        });
    }

    /// 디스크의 파일이 바뀌었는지 보고, 안 고친 문서면 바로 다시 불러온다.
    fn check_disk(self) {
        let Some(cur) = self.loaded.get() else { return };
        match doc::signature(&cur.path) {
            Some(sig) if sig != cur.sig => {
                if self.dirty.get() {
                    self.notice.set(Some(
                        "디스크의 파일이 바뀌었어요. 편집 중인 내용은 그대로 두었어요.".into(),
                    ));
                } else {
                    self.reload(false);
                }
            }
            _ => {}
        }
    }

    fn reload(self, force: bool) {
        let Some(cur) = self.loaded.get() else { return };
        let go = move || {
            let Ok(raw) = doc::read_doc(&cur.path) else { return };
            let y = SCROLL_Y.with(|y| y.get());
            let was_edit = self.mode.get() == Mode::Edit;
            self.show(Loaded::new(cur.path.clone(), raw.text, raw.enc, raw.eol, raw.sig));
            self.notice.set(None);
            if was_edit {
                self.mode.set(Mode::Render);
                self.mode.set(Mode::Edit);
            }
            self.after_layout(move || self.scroll_to_y(y, false));
        };
        if force {
            self.guard("다시 불러올", go)
        } else {
            go()
        }
    }

    /* ───── 스크롤 ───── */

    fn scroll_to_y(self, y: f32, animated: bool) {
        self.scroll.scroll_to(Point::new(px(0.0), px(y)), animated);
    }

    fn after_layout(self, f: impl FnOnce() + 'static) {
        set_timeout(Duration::from_millis(60), f);
    }

    fn jump_to_chunk(self, chunk: usize) {
        let y = CHUNK_Y.with(|v| v.borrow().get(chunk).copied().unwrap_or(0.0));
        self.scroll_to_y((y - 8.0).max(0.0), true);
    }

    fn jump_to_heading(self, idx: usize) {
        if let Some(l) = self.loaded.get() {
            if let Some(h) = l.parsed.headings.get(idx) {
                self.active.set(idx);
                self.jump_to_chunk(h.chunk);
            }
        }
    }

    fn jump_to_anchor(self, anchor: &str) {
        let Some(l) = self.loaded.get() else { return };
        let key = anchor.trim_start_matches('#');
        if let Some(i) = l
            .parsed
            .headings
            .iter()
            .position(|h| h.anchor.eq_ignore_ascii_case(key))
        {
            return self.jump_to_heading(i);
        }
        if key.starts_with("footnote-") {
            self.jump_to_chunk(l.parsed.chunks.len().saturating_sub(1));
        }
    }

    fn on_scroll(self, y: f32) {
        SCROLL_Y.with(|c| c.set(y));
        let Some(l) = self.loaded.get() else { return };
        let limit = y + 40.0;
        let active = CHUNK_Y.with(|v| {
            let v = v.borrow();
            l.parsed
                .headings
                .iter()
                .rposition(|h| v.get(h.chunk).is_some_and(|cy| *cy <= limit))
                .unwrap_or(0)
        });
        if active != self.active.get() {
            self.active.set(active);
        }
    }

    /* ───── 링크 ───── */

    fn on_link(self, url: &str) {
        let cur = self.loaded.get().map(|l| l.path.clone());
        match doc::classify_link(url, cur.as_deref()) {
            Link::External(u) => {
                let _ = open_url(u);
            }
            Link::Anchor(a) => self.jump_to_anchor(&a),
            Link::File { path, anchor } => {
                if path.is_file() {
                    self.open(path, anchor);
                } else {
                    self.fail(format!("링크한 파일이 없어요\n\n{}", path.display()));
                }
            }
            Link::Ignore => {}
        }
    }

    /* ───── 편집 · 저장 ───── */

    fn set_mode(self, next: Mode) {
        if self.loaded.get().is_none() || self.mode.get() == next {
            return;
        }
        copybtn::hide();
        match next {
            Mode::Edit => {
                let l = self.loaded.get().expect("checked");
                if self.draft.get().as_str() != l.text {
                    self.draft.set(SharedString::from(l.text.clone()));
                }
                self.close_find();
                self.mode.set(Mode::Edit);
            }
            Mode::Render => {
                let text = self.draft.get().to_string();
                let Some(l) = self.loaded.get() else { return };
                if text != l.text {
                    // 저장 전 내용도 미리보기에 바로 반영한다.
                    let (path, enc, eol, sig) = (l.path.clone(), l.enc, l.eol, l.sig);
                    let y = SCROLL_Y.with(|y| y.get());
                    CHUNK_Y.with(|v| v.borrow_mut().clear());
                    let preview = Loaded::new(path, text, enc, eol, sig);
                    CHUNK_Y.with(|v| *v.borrow_mut() = vec![0.0; preview.parsed.chunks.len()]);
                    self.loaded.set(Some(DocRef(Rc::new(preview))));
                    self.after_layout(move || self.scroll_to_y(y, false));
                }
                self.close_find();
                self.mode.set(Mode::Render);
            }
        }
    }

    fn toggle_edit(self) {
        self.set_mode(if self.mode.get() == Mode::Edit {
            Mode::Render
        } else {
            Mode::Edit
        });
    }

    fn save(self) {
        self.save_to(None);
    }

    #[cfg(target_os = "linux")]
    fn export_pdf(self) {
        use nsh_platform_linux::gtk4::gio;

        let Some(doc) = self.loaded.get() else { return };
        if self.exporting_pdf.get() {
            return;
        }
        let path = doc.path.clone();
        let text = self.current_text();
        self.exporting_pdf.set(true);
        self.say("PDF를 만드는 중이에요", false);
        spawn(async move {
            let result = gio::spawn_blocking(move || crate::pdf::export(&path, &text)).await;
            self.exporting_pdf.set(false);
            match result {
                Ok(Ok(path)) => self.say(format!("PDF를 저장했어요: {}", path.display()), false),
                Ok(Err(error)) => self.say(format!("PDF를 저장하지 못했어요: {error}"), true),
                Err(_) => self.say("PDF를 만드는 중 오류가 발생했어요.", true),
            }
        });
    }

    fn save_as(self) {
        let Some(l) = self.loaded.get() else { return };
        let owner = self.owner();
        let cur = l.path.clone();
        spawn(async move {
            if let Some(mut p) = win::save_markdown(owner, Some(cur)).await {
                if !doc::is_markdown(&p) {
                    p.set_extension("md");
                }
                self.save_to(Some(p));
            }
        });
    }

    /// `target` 이 없으면 열어 둔 파일에 덮어쓴다.
    fn save_to(self, target: Option<PathBuf>) {
        let Some(cur) = self.loaded.get() else { return };
        if self.saving.get() {
            return;
        }
        let as_new = target.is_some();
        let path = target.unwrap_or_else(|| cur.path.clone());
        if !as_new && !self.dirty.get() {
            return self.say("변경 사항이 없어요", false);
        }
        let text = self.current_text();
        let owner = self.owner();
        self.saving.set(true);
        spawn(async move {
            let go = async {
                // 열어 둔 뒤에 디스크에서 바뀌었는지 확인
                if !as_new && doc::signature(&path).is_some_and(|s| s != cur.sig) {
                    let msg = "디스크의 파일이 열어둔 뒤에 바뀌었어요.\n덮어쓰면 바뀐 내용이 사라져요. 덮어쓸까요?"
                        .to_owned();
                    if win::ask(owner, msg, Buttons::OkCancel, Icon::Warning).await != Choice::Yes {
                        return None;
                    }
                }
                let mut enc = cur.enc;
                if enc == Enc::EucKr {
                    let msg = "이 파일은 EUC-KR(CP949) 인코딩이에요.\n저장하면 UTF-8로 바뀌어요(한글은 그대로 보존돼요). 저장할까요?".to_owned();
                    if win::ask(owner, msg, Buttons::OkCancel, Icon::Warning).await != Choice::Yes {
                        return None;
                    }
                    enc = Enc::Utf8;
                }
                Some(doc::save_doc(&path, &text, enc, cur.eol).map(|sig| (enc, sig)))
            };
            let result = go.await;
            self.saving.set(false);
            match result {
                None => {}
                Some(Err(e)) => self.say(format!("저장하지 못했어요: {e}"), true),
                Some(Ok((enc, sig))) => {
                    let y = SCROLL_Y.with(|y| y.get());
                    let edited = self.mode.get() == Mode::Edit;
                    if as_new {
                        self.update_prefs(|p| p.push_recent(&path.to_string_lossy()));
                        self.hist.update(|h| {
                            h.list.truncate(h.idx + 1);
                            h.list.push(path.clone());
                            h.idx = h.list.len() - 1;
                        });
                    }
                    let saved = Loaded::new(path, text, enc, cur.eol, sig);
                    CHUNK_Y.with(|v| *v.borrow_mut() = vec![0.0; saved.parsed.chunks.len()]);
                    self.loaded.set(Some(DocRef(Rc::new(saved))));
                    self.notice.set(None);
                    self.set_dirty(false);
                    self.say(
                        if enc == cur.enc {
                            "저장했어요"
                        } else {
                            "저장했어요 · UTF-8로 저장됨"
                        },
                        false,
                    );
                    if !edited {
                        self.after_layout(move || self.scroll_to_y(y, false));
                    }
                }
            }
        });
    }

    /* ───── 찾기 ───── */

    fn open_find(self) {
        if self.loaded.get().is_none() {
            return;
        }
        self.find_open.set(true);
        self.refresh_find();
    }

    fn close_find(self) {
        self.find_open.set(false);
        self.editor_find.set(None);
    }

    /// 본문(보기 모드) 또는 에디터(편집 모드)에서 찾는다.
    fn refresh_find(self) {
        let q = self.find_query.get();
        if self.mode.get() == Mode::Edit {
            self.editor_find
                .set((!q.is_empty()).then(|| EditorSearch::new(q.clone())));
            return;
        }
        let needle = q.to_lowercase();
        let Some(l) = self.loaded.get() else { return };
        let total: usize = if needle.is_empty() {
            0
        } else {
            l.haystack.iter().map(|h| h.matches(needle.as_str()).count()).sum()
        };
        self.find_count.set(total);
        self.find_idx.set(0);
        if total > 0 {
            self.goto_match(0);
        }
    }

    fn goto_match(self, i: usize) {
        let needle = self.find_query.get().to_lowercase();
        let Some(l) = self.loaded.get() else { return };
        let total = self.find_count.get();
        if total == 0 || needle.is_empty() {
            return;
        }
        let i = i % total;
        self.find_idx.set(i);
        let mut seen = 0;
        for (chunk, h) in l.haystack.iter().enumerate() {
            let n = h.matches(needle.as_str()).count();
            if i < seen + n {
                return self.jump_to_chunk(chunk);
            }
            seen += n;
        }
    }

    fn find_step(self, forward: bool) {
        if self.mode.get() == Mode::Edit {
            if let Some(api) = self.editor.api::<EditorApi>() {
                api.run(if forward {
                    EditorCommand::FindNext
                } else {
                    EditorCommand::FindPrevious
                });
            }
            return;
        }
        let total = self.find_count.get();
        if total > 0 {
            let cur = self.find_idx.get();
            self.goto_match(if forward { cur + 1 } else { (cur + total - 1) % total });
        }
    }
}

/* ───────────────────────── 화면 ───────────────────────── */

fn icon_button(
    glyph: &'static str,
    tip: &'static str,
    enabled: impl Fn() -> bool + Clone + 'static,
    active: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let en = enabled.clone();
    view()
        .w(px(32.0))
        .h(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .opacity(move || if en() { 1.0_f32 } else { 0.35_f32 })
        .bg(move || {
            if active() {
                theme().accent
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|s| s.bg(move || theme().accent))
        .tooltip(tip_view(tip))
        .on_press(move || {
            if enabled() {
                on_press()
            }
        })
        .child(
            text(glyph)
                .font_family(ICON_FONT)
                .text_size(px(15.0))
                .text_color(move || theme().foreground),
        )
}

/// 툴바의 파일 이름 자리에 들어가는 탭 묶음: 열린 문서마다 탭 하나. 눌러서 옮기고, ×로 닫고, +로 파일을 더 연다.
/// 열린 문서가 없으면 앱 이름만 보여 준다.
fn tabs_strip(m: Model) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .ml(px(8.0))
        .child(dynamic(move || {
            let tabs = m.tabs.get();
            if tabs.is_empty() {
                return vec![
                    text(crate::APP_NAME)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .into_element(),
                ];
            }
            let cur = m.cur.get();
            let items: Vec<_> = tabs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let (loaded, dirty) = if i == cur {
                        (m.loaded.get(), m.dirty.get())
                    } else {
                        (t.loaded.clone(), t.dirty)
                    };
                    let name = loaded.as_ref().map_or_else(|| "새 탭".to_owned(), |l| l.name.clone());
                    let path = loaded
                        .as_ref()
                        .map(|l| l.path.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    tab_item(m, i, name, path, dirty, i == cur).into_element()
                })
                .collect();
            vec![
                scroll()
                    .horizontal()
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .child(view().flex_row().items_center().gap(px(2.0)).children(items))
                    .into_element(),
                icon_button(
                    icon("\u{E710}", "+"),
                    "파일을 새 탭으로 열기 (Ctrl+T)",
                    || true,
                    || false,
                    move || m.open_dialog(),
                )
                .into_element(),
            ]
        }))
}

fn tab_item(m: Model, index: usize, name: String, path: String, dirty: bool, active: bool) -> impl IntoElement {
    let (reveal_path, copy_path) = (path.clone(), path.clone());
    context_menu()
        .popup_class(Some(SharedString::from(
            "bg-popover text-popover-foreground border border-border rounded-lg shadow-lg p-1",
        )))
        .trigger(tab_chip(m, index, name, path, dirty, active))
        .child(
            menu_item()
                .on_select(move || win::reveal(std::path::Path::new(&reveal_path)))
                .child(menu_row("탐색기에서 위치 열기")),
        )
        .child(
            menu_item()
                .on_select(move || {
                    set_clipboard(copy_path.clone());
                    m.say("파일 경로를 복사했어요", false);
                })
                .child(menu_row("파일 경로 복사")),
        )
        .child(menu_separator())
        .child(
            menu_item()
                .on_select(move || m.close_tab(index))
                .child(menu_row("탭 닫기 (Ctrl+W)")),
        )
}

fn menu_row_text(label: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .min_w(px(190.0))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(|s| s.bg(move || theme().accent))
        .child(text(label).text_size(px(13.0)))
}

fn menu_row(label: &'static str) -> impl IntoElement {
    view()
        .min_w(px(190.0))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(|s| s.bg(move || theme().accent))
        .child(text(label).text_size(px(13.0)))
}

fn tab_chip(m: Model, index: usize, name: String, path: String, dirty: bool, active: bool) -> impl IntoElement {
    view()
        .h(px(TAB_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(12.0))
        .pr(px(4.0))
        .max_w(px(220.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(move || {
            if active {
                theme().border
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .bg(move || {
            if active {
                theme().background
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|s| s.bg(move || theme().accent))
        .cursor_pointer()
        .tooltip(tip_text(path))
        .on_press(move || m.switch_to(index))
        .child(
            text(if dirty { format!("● {name}") } else { name })
                .number_of_lines(1u32)
                .text_size(px(12.5))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(move || {
                    if active {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
        .child(
            view()
                .w(px(22.0))
                .h(px(22.0))
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .hover(|s| s.bg(move || theme().accent))
                .tooltip(tip_view("탭 닫기 (Ctrl+W)"))
                .on_press(move || m.close_tab(index))
                .child(text(icon("\u{E711}", "×")).font_family(ICON_FONT).text_size(px(10.0))),
        )
}

fn tip_text(label: String) -> AnyElement {
    view()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .bg(move || theme().foreground)
        .child(text(label).text_size(px(12.0)).text_color(move || theme().background))
        .into_element()
}

fn tip_view(label: &'static str) -> AnyElement {
    view()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .bg(move || theme().foreground)
        .child(text(label).text_size(px(12.0)).text_color(move || theme().background))
        .into_element()
}

fn separator() -> impl IntoElement {
    view().w(px(1.0)).h(px(20.0)).mx(px(6.0)).bg(move || theme().border)
}

fn text_button(label: &'static str, primary: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    view()
        .px(px(12.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .bg(move || if primary { theme().primary } else { theme().muted })
        .active(|s| s.opacity(0.7))
        .on_press(on_press)
        .child(text(label).text_size(px(13.0)).text_color(move || {
            if primary {
                theme().primary_foreground
            } else {
                theme().foreground
            }
        }))
}

fn segment(m: Model) -> impl IntoElement {
    let seg = move |label: &'static str, mode: Mode, tip: &'static str| {
        view()
            .px(px(12.0))
            .h(px(26.0))
            .items_center()
            .justify_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .tooltip(tip_view(tip))
            .bg(move || {
                if m.mode.get() == mode {
                    theme().background
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .on_press(move || m.set_mode(mode))
            .child(text(label).text_size(px(12.5)).text_color(move || {
                if m.mode.get() == mode {
                    theme().foreground
                } else {
                    theme().muted_foreground
                }
            }))
    };
    view()
        .flex_row()
        .p(px(2.0))
        .rounded(px(7.0))
        .bg(move || theme().muted)
        .child(seg("보기", Mode::Render, "보기 모드 (Shift+Alt+V)"))
        .child(seg("편집", Mode::Edit, "편집 모드 (Shift+Alt+E)"))
}

fn toolbar(m: Model) -> impl IntoElement {
    let has_doc = move || m.loaded.get().is_some();
    let can_back = move || m.hist.get().idx > 0;
    let can_fwd = move || {
        let h = m.hist.get();
        h.idx + 1 < h.list.len()
    };
    view()
        .h(px(TOOLBAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .px(px(10.0))
        .bg(move || theme().card)
        .border_b_1()
        .border_color(move || theme().border)
        .child(icon_button(
            icon("\u{E700}", "☰"),
            "목차 (Ctrl+B)",
            || true,
            move || m.prefs.get().toc,
            move || m.update_prefs(|p| p.toc = !p.toc),
        ))
        .child(separator())
        .child(icon_button(
            icon("\u{E72B}", "←"),
            "뒤로 (Alt+←)",
            can_back,
            || false,
            move || m.nav(true),
        ))
        .child(icon_button(
            icon("\u{E72A}", "→"),
            "앞으로 (Alt+→)",
            can_fwd,
            || false,
            move || m.nav(false),
        ))
        .child(tabs_strip(m))
        .child(dynamic(move || has_doc().then(|| segment(m))))
        .child(dynamic(move || {
            (has_doc() && m.mode.get() == Mode::Edit).then(|| {
                icon_button(
                    icon("\u{E74E}", "▣"),
                    "저장 (Ctrl+S)",
                    || true,
                    move || m.dirty.get(),
                    move || m.save(),
                )
            })
        }))
        .child(separator())
        .child({
            #[cfg(target_os = "linux")]
            let export = Some(icon_button(
                "PDF",
                "PDF로 내보내기 (Ctrl+P)",
                move || has_doc() && !m.exporting_pdf.get(),
                || false,
                move || m.export_pdf(),
            ));
            #[cfg(not(target_os = "linux"))]
            let export: Option<AnyElement> = None;
            export
        })
        .child(icon_button(
            icon("\u{E8C8}", "⧉"),
            "문서 전체 복사 (Ctrl+Shift+C)",
            has_doc,
            || false,
            move || m.copy_all(),
        ))
        .child(icon_button(
            icon("\u{E721}", "⌕"),
            "찾기 (Ctrl+F)",
            has_doc,
            move || m.find_open.get(),
            move || {
                if m.find_open.get() {
                    m.close_find()
                } else {
                    m.open_find()
                }
            },
        ))
        .child(icon_button(
            icon("\u{E9A6}", "✎"),
            "본문 너비 (클릭하면 변경)",
            || true,
            || false,
            move || {
                m.update_prefs(|p| {
                    let i = Width::ALL.iter().position(|w| *w == p.width).unwrap_or(1);
                    p.width = Width::ALL[(i + 1) % Width::ALL.len()];
                });
                m.say(format!("본문 너비: {}", m.prefs.get().width.label()), false);
            },
        ))
        .child(theme_button(m))
        .child(icon_button(
            icon("\u{E838}", "↔"),
            "열기 (Ctrl+O)",
            || true,
            || false,
            move || m.open_dialog(),
        ))
}

/// 테마 단추: 누르면 지금 보이는 모드의 반대로 바뀌고(아이콘은 바뀔 모드를 보여 준다),
/// 오른쪽 버튼으로 누르면 라이트·다크·시스템 설정 중에서 고른다.
fn theme_button(m: Model) -> impl IntoElement {
    let item = move |label: &'static str, theme: Theme| {
        menu_item()
            .on_select(move || m.set_theme(theme))
            .child(menu_row_text(move || {
                format!("{}{label}", if m.prefs.get().theme == theme { "✓ " } else { "    " })
            }))
    };
    context_menu()
        .popup_class(Some(SharedString::from(
            "bg-popover text-popover-foreground border border-border rounded-lg shadow-lg p-1",
        )))
        .trigger(view().child(dynamic(move || {
            // 어두우면 해(라이트로 전환), 밝으면 달(다크로 전환)
            let glyph = if dark() { icon("\u{E706}", "☀") } else { icon("\u{E708}", "☾") };
            vec![
                icon_button(
                    glyph,
                    "라이트 ↔ 다크 전환 (오른쪽 버튼: 시스템 설정 따르기 등)",
                    || true,
                    || false,
                    move || m.toggle_theme(),
                )
                .into_element(),
            ]
        })))
        .child(item("시스템 설정 따르기", Theme::System))
        .child(item("라이트", Theme::Light))
        .child(item("다크", Theme::Dark))
}

fn toc(m: Model) -> impl IntoElement {
    let draft_width = signal(None::<f32>);
    let drag_width = move |offset: &Points| {
        prefs::clamp_toc_width(m.prefs.get_untracked().toc_width + offset.0)
    };
    view()
        .w(move || px(draft_width.get().unwrap_or_else(|| m.prefs.get().toc_width)))
        .flex_row()
        .flex_none()
        .border_r_1()
        .border_color(move || theme().border)
        .bg(move || theme().sidebar)
        .child(scroll().flex_1().min_w(px(0.0)).child(dynamic(move || {
            let Some(l) = m.loaded.get() else { return Vec::new() };
            let min = l.parsed.headings.iter().map(|h| h.level).min().unwrap_or(1);
            let rows: Vec<_> = l
                .parsed
                .headings
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    let indent = f32::from((h.level - min).min(4)) * 12.0;
                    view()
                        .mx(px(8.0))
                        .pl(px(8.0 + indent))
                        .pr(px(8.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .bg(move || {
                            if m.active.get() == i {
                                theme().sidebar_accent
                            } else {
                                AdaptiveColor::TRANSPARENT
                            }
                        })
                        .hover(|s| s.bg(move || theme().sidebar_accent))
                        .on_press(move || m.jump_to_heading(i))
                        .child(
                            text(h.title.clone())
                                .number_of_lines(1u32)
                                .text_size(px(13.0))
                                .line_height(px(21.0))
                                .text_color(move || {
                                    if m.active.get() == i {
                                        theme().foreground
                                    } else {
                                        theme().muted_foreground
                                    }
                                }),
                        )
                })
                .collect();
            vec![view().py(px(10.0)).children(rows)]
        })))
        .child(
            resize_handle()
                .edge(HandleEdge::Trailing)
                .accessibility_label("목차 너비 조절")
                .on_drag_move(move |offset: &Points| draft_width.set(Some(drag_width(offset))))
                .on_drag_end(move |offset: &Points| {
                    let width = drag_width(offset);
                    if width != m.prefs.get_untracked().toc_width {
                        m.update_prefs(|p| p.toc_width = width);
                    }
                    draft_width.set(None);
                })
                .child(view().w(px(1.0)).hover(|s| s.bg(move || theme().muted_foreground))),
        )
}

/// 확대·축소에 맞춰 글자 크기를 조절하는 TextView 부분 스타일.
fn zoom_parts(scale: f32) -> TextViewParts {
    let mut parts = TextViewParts::new()
        .part(TextViewPart::Root, move |s| s.text_size(px(15.0 * scale)))
        .part(TextViewPart::ListItemContent, move |s| {
            s.line_height(px(28.5 * scale))
        })
        .part(TextViewPart::ListItem, move |s| {
            // Keep first-line ink away from the row edge. The entire row moves
            // together so the marker stays aligned with the first line.
            s.pt(px(3.0 * scale))
        });
    for (part, size, line) in [
        (TextViewPart::Heading1, 27.0, 1.25),
        (TextViewPart::Heading2, 20.0, 1.35),
        (TextViewPart::Heading3, 17.0, 1.35),
        (TextViewPart::Heading4, 15.0, 1.35),
        (TextViewPart::Heading5, 15.0, 1.35),
        (TextViewPart::Heading6, 15.0, 1.35),
    ] {
        parts = parts.part(part, move |s| {
            s.text_size(px(size * scale)).line_height(px(size * line * scale))
        });
    }
    for (part, size) in [
        (TextViewPart::Code, 13.0),
        (TextViewPart::CodeBlockCode, 13.0),
        (TextViewPart::TableCell, 14.0),
        (TextViewPart::TableHeaderCell, 14.0),
    ] {
        parts = parts.part(part, move |s| s.text_size(px(size * scale)));
    }
    parts
}

#[cfg(all(target_os = "linux", not(feature = "linux-webview")))]
fn diagram(_: web::Kind, source: String) -> AnyElement {
    code_box(source)
}

/// Size the embedded diagram and math view to its rendered content.
#[cfg(any(windows, feature = "linux-webview"))]
fn diagram(kind: web::Kind, source: String) -> AnyElement {
    let height = signal(if kind == web::Kind::Mermaid {
        160.0_f32
    } else {
        40.0_f32
    });
    let Some(url) = web::page_url(kind, &source, dark()) else {
        return code_box(source);
    };
    view()
        .w_full()
        .my(px(10.0))
        .h(move || px(height.get()))
        .child(
            web_view(url)
                .on_message(move |msg: &str| {
                    let h = serde_json::from_str::<serde_json::Value>(msg)
                        .ok()
                        .and_then(|v| v["h"].as_f64());
                    if let Some(h) = h {
                        height.set((h as f32).max(24.0) + 4.0);
                    }
                })
                .size_full(),
        )
        .into_element()
}

fn code_box(body: String) -> AnyElement {
    view()
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().muted)
        .child(
            text(body)
                .font_family(icon("Cascadia Mono", "monospace"))
                .text_size(px(12.5))
                .text_color(move || theme().muted_foreground),
        )
        .into_element()
}

fn render_math(math: &TextViewMath) -> AnyElement {
    if math.display {
        diagram(web::Kind::Math, math.tex.to_string())
    } else {
        text(tex::to_unicode(&math.tex))
            .font_family(icon("Cambria Math", "serif"))
            .into_element()
    }
}

fn render_custom(m: Model, node: &CustomNode) -> AnyElement {
    if node.name == "table" {
        if let Ok(Block::Table(t)) = serde_json::from_value::<Block>(node.data.clone()) {
            return table::render(t, m.prefs.get().scale(), move |url: &str| m.on_link(url), render_math);
        }
    }
    if node.name == "mermaid" {
        return diagram(web::Kind::Mermaid, node.text.clone());
    }
    // 앞머리(front matter) 는 흐린 코드 상자로 보여 준다.
    let body = node.text.clone();
    view()
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().muted)
        .child(
            text(body)
                .font_family(icon("Cascadia Mono", "monospace"))
                .text_size(px(12.5))
                .text_color(move || theme().muted_foreground),
        )
        .into_element()
}

fn reader(m: Model) -> impl IntoElement {
    scroll()
        .element_ref(&m.scroll)
        .flex_1()
        .on_scroll(move |e: &ScrollEvent| m.on_scroll(e.offset.y.0))
        .child(dynamic(move || {
            let Some(l) = m.loaded.get() else { return Vec::new() };
            provide_context(zoom_parts(m.prefs.get().scale()));
            let max = m.prefs.get().width.max_points();
            let chunks: Vec<_> = l
                .parsed
                .chunks
                .iter()
                .enumerate()
                .map(|(i, c)| chunk(m, i, c.clone()))
                .collect();
            let mut column = view().w_full().px(px(32.0)).py(px(24.0));
            if let Some(max) = max {
                column = column.max_w(px(max + 64.0));
            }
            // 바깥 뷰를 선택 영역으로 해서, 조각(TextView)을 가로질러 문서 전체를 한 번에 드래그해 선택할 수 있다
            vec![
                view()
                    .w_full()
                    .items_center()
                    .selectable(true)
                    .child(column.children(chunks)),
            ]
        }))
}

fn chunk(m: Model, index: usize, document: Document) -> impl IntoElement {
    view()
        .w_full()
        .mt(px(if index == 0 { 0.0 } else { 16.0 }))
        .on_layout(move |b: &Bounds<Points>| {
            CHUNK_Y.with(|v| {
                if let Some(y) = v.borrow_mut().get_mut(index) {
                    *y = b.origin.y.0;
                }
            })
        })
        .child(
            text_view()
                .document(document)
                .render_custom(move |n: &CustomNode| render_custom(m, n))
                .render_math(render_math)
                .on_link_press(move |e: &TextViewLinkPressEvent| m.on_link(&e.url)),
        )
}

fn editor_pane(m: Model) -> impl IntoElement {
    let initial = m.draft.get();
    editor()
        .language(Some(SharedString::from("markdown")))
        .default_value(initial)
        .soft_wrap(true)
        .line_numbers(true)
        .auto_focus(true)
        .font_size(px(14.0 * m.prefs.get().scale()))
        .search(move || m.editor_find.get())
        .on_change(move |value: &SharedString| {
            m.draft.set(value.clone());
            let dirty = m.loaded.get().is_none_or(|l| l.text != value.as_str());
            if dirty != m.dirty.get() {
                m.set_dirty(dirty);
            }
        })
        .on_search_change(move |r: &EditorSearchResult| {
            m.find_count.set(r.count as usize);
            m.find_idx.set(r.current.map_or(0, |c| c as usize));
        })
        .component_ref(&m.editor)
        .size_full()
}

fn find_bar(m: Model) -> impl IntoElement {
    view()
        .absolute()
        .top(px(TOOLBAR_H + 8.0))
        .right(px(24.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .p(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_md()
        .child(
            input()
                .w(px(220.0))
                .placeholder("문서에서 찾기")
                .auto_focus(true)
                .on_change(move |q: &str| {
                    m.find_query.set(q.to_owned());
                    m.refresh_find();
                })
                .on_submit(move |_: &str| m.find_step(true)),
        )
        .child(
            text(move || {
                let (n, i) = (m.find_count.get(), m.find_idx.get());
                if m.find_query.get().is_empty() {
                    String::new()
                } else if n == 0 {
                    "없음".into()
                } else {
                    format!("{}/{n}", i + 1)
                }
            })
            .text_size(px(12.0))
            .text_color(move || theme().muted_foreground),
        )
        .child(icon_button(
            icon("\u{E70E}", "↓"),
            "이전",
            || true,
            || false,
            move || m.find_step(false),
        ))
        .child(icon_button(
            icon("\u{E70D}", "↑"),
            "다음 (Enter)",
            || true,
            || false,
            move || m.find_step(true),
        ))
        .child(icon_button(
            icon("\u{E711}", "×"),
            "닫기 (Esc)",
            || true,
            || false,
            move || m.close_find(),
        ))
}

fn empty_state(m: Model) -> impl IntoElement {
    view().flex_1().items_center().justify_center().child(dynamic(move || {
        let recent: Vec<_> = m
            .prefs
            .get()
            .recent
            .iter()
            .filter(|p| std::path::Path::new(p).exists())
            .take(8)
            .map(|p| {
                let path = PathBuf::from(p);
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dir = path
                    .parent()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default();
                view()
                    .w_full()
                    .px(px(12.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(move || theme().accent))
                    .on_press(move || m.open_tab(path.clone()))
                    .child(text(name).text_size(px(13.5)).font_weight(FontWeight::MEDIUM))
                    .child(
                        text(dir)
                            .number_of_lines(1u32)
                            .text_size(px(11.5))
                            .text_color(move || theme().muted_foreground),
                    )
            })
            .collect();
        let mut card = view()
            .w(px(460.0))
            .items_center()
            .gap(px(10.0))
            .p(px(32.0))
            .child(
                text("M↓")
                    .text_size(px(44.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || theme().primary),
            )
            .child(text("OMMV").text_size(px(26.0)).font_weight(FontWeight::BOLD))
            .child(
                text("oh-my-md-viewer")
                    .text_size(px(12.5))
                    .text_color(move || theme().muted_foreground),
            )
            .child(
                text("Markdown 파일을 여기로 끌어다 놓거나 Ctrl+O")
                    .text_size(px(13.0))
                    .text_color(move || theme().muted_foreground),
            )
            .child(text_button("파일 열기", true, move || m.open_dialog()));
        if !recent.is_empty() {
            card = card
                .child(view().h(px(8.0)))
                .child(
                    text("최근 파일")
                        .text_size(px(12.0))
                        .text_color(move || theme().muted_foreground),
                )
                .child(view().w_full().children(recent));
        }
        vec![card]
    }))
}

fn overlays(m: Model) -> impl IntoElement {
    view().child(dynamic(move || {
        m.notice.get().map(|msg| {
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .px(px(14.0))
                .py(px(8.0))
                .bg(move || theme().muted)
                .border_b_1()
                .border_color(move || theme().border)
                .child(text(msg).flex_1().text_size(px(13.0)))
                .child(text_button("다시 불러오기", true, move || {
                    m.set_dirty(false);
                    m.reload(false);
                }))
                .child(text_button("무시", false, move || m.notice.set(None)))
        })
    }))
}

fn toast_layer(m: Model) -> impl IntoElement {
    dynamic(move || {
        m.toast.get().map(|t| {
            view()
                .absolute()
                .bottom(px(28.0))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .child(
                    view()
                        .px(px(16.0))
                        .py(px(9.0))
                        .rounded(px(8.0))
                        .shadow_md()
                        .bg(move || {
                            if t.error {
                                theme().destructive
                            } else {
                                theme().foreground
                            }
                        })
                        .child(
                            text(t.msg.clone())
                                .text_size(px(13.0))
                                .text_color(move || theme().background),
                        ),
                )
        })
    })
}

fn bind_keys(m: Model) {
    on_key("mod+o", move |_| m.open_dialog());
    #[cfg(target_os = "linux")]
    on_key("mod+p", move |_| m.export_pdf());
    on_key("mod+s", move |_| m.save());
    on_key("mod+shift+s", move |_| m.save_as());
    on_key("mod+shift+c", move |_| m.copy_all());
    on_key("mod+t", move |_| m.open_dialog());
    on_key("mod+w", move |_| m.close_tab(m.cur.get()));
    on_key("mod+tab", move |_| m.switch_by(1));
    on_key("mod+shift+tab", move |_| m.switch_by(-1));
    on_key("f5", move |_| m.reload(true));
    on_key("mod+r", move |_| m.reload(true));
    on_key("mod+f", move |_| m.open_find());
    on_key("escape", move |_| m.close_find());
    on_key("mod+b", move |_| m.update_prefs(|p| p.toc = !p.toc));
    on_key("alt+left", move |_| m.nav(true));
    on_key("alt+right", move |_| m.nav(false));
    on_key("mod+=", move |_| m.update_prefs(|p| p.zoom_by(0.5)));
    on_key("mod+-", move |_| m.update_prefs(|p| p.zoom_by(-0.5)));
    on_key("mod+0", move |_| m.update_prefs(|p| p.zoom = 0.0));
    on_key("shift+alt+v", move |_| m.set_mode(Mode::Render));
    on_key("shift+alt+e", move |_| m.toggle_edit());
}

/// 창 만들기가 끝난 뒤 한 번 하는 일: 창 핸들 찾기, 최대화, 닫기 방지.
fn setup_window(m: Model) {
    let tries = Rc::new(std::cell::Cell::new(0));
    set_interval(Duration::from_millis(50), move || {
        if m.window().is_some() {
            return;
        }
        tries.set(tries.get() + 1);
        if let Some(w) = win::main_window() {
            WINDOW.with(|c| c.set(Some(w)));
            let p = m.prefs.get();
            win::restore_and_maximize(w, p.bounds, p.display);
            win::install_close_guard(w);
            crate::single::mark_main(w);
            m.refresh_title();
        }
    });
}

/// 주기적으로: 창 위치 기억, 닫기 요청 처리, 디스크 변경 감시.
fn background_tasks(m: Model) {
    set_interval(Duration::from_millis(150), move || {
        for path in crate::single::take_paths() {
            m.open_tab(path);
        }
        if let Some(g) = copybtn::take_gesture() {
            m.on_gesture(g);
        }
        match copybtn::take_result() {
            1 => m.say("선택한 글을 복사했어요", false),
            2 => m.say("선택된 글이 없어요", true),
            _ => {}
        }
        let wheel = win::take_zoom_wheel();
        if wheel != 0 {
            m.update_prefs(|p| p.zoom_by(if wheel > 0 { 0.5 } else { -0.5 }));
        }
        if win::take_close_request() {
            let Some(w) = m.window() else { return };
            spawn(async move {
                let names = m.dirty_names();
                let list = if names.is_empty() {
                    String::new()
                } else {
                    format!("\n\n{}", names.join("\n"))
                };
                let msg = format!(
                    "저장하지 않은 변경 사항이 있어요.{list}\n\n저장하고 닫을까요?\n('아니요'는 저장하지 않고 닫기)"
                );
                match win::ask(w, msg, Buttons::YesNoCancel, Icon::Warning).await {
                    Choice::Yes => {
                        if let Err(e) = m.save_other_tabs() {
                            return m.fail(format!("다른 탭을 저장하지 못해서 닫지 않았어요\n\n{e}"));
                        }
                        if m.dirty.get() {
                            m.save();
                            // 저장이 끝나면 (dirty 가 풀리면) 닫는다.
                            let mut waited = 0;
                            while m.dirty.get() && waited < 100 {
                                timer(Duration::from_millis(100)).await;
                                waited += 1;
                            }
                        }
                        if !m.dirty.get() {
                            win::close(w);
                        }
                    }
                    Choice::No => win::close(w),
                    Choice::Cancel => {}
                }
            });
        }
    });
    let tick = Rc::new(std::cell::Cell::new(0u32));
    set_interval(Duration::from_millis(1000), move || {
        m.check_disk();
        tick.set(tick.get() + 1);
        if tick.get() % 2 == 0 {
            if let Some((bounds, display)) = m.window().and_then(win::snapshot) {
                let p = m.prefs.get();
                if p.bounds != Some(bounds) || p.display != Some(display) {
                    m.update_prefs(|p| {
                        p.bounds = Some(bounds);
                        p.display = Some(display);
                    });
                }
            }
        }
    });
}

#[component]
pub fn App() -> impl IntoElement {
    let m = Model::new();
    m.apply_theme();
    bind_keys(m);
    setup_window(m);
    background_tasks(m);
    for file in crate::launch_files() {
        m.open_tab(file);
    }

    let body = move || {
        let has_doc = m.loaded.get().is_some();
        let mut row = view().flex_1().flex_row().min_h(px(0.0));
        if !has_doc {
            return row.child(empty_state(m));
        }
        let show_toc = m.prefs.get().toc
            && m.mode.get() == Mode::Render
            && m.loaded.get().is_some_and(|l| !l.parsed.headings.is_empty());
        if show_toc {
            row = row.child(toc(m));
        }
        row.child(match m.mode.get() {
            Mode::Render => reader(m).into_element(),
            Mode::Edit => editor_pane(m).into_element(),
        })
    };

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .on_file_drop(move |e: &FileDropEvent| {
            for p in e
                .uris
                .iter()
                .filter_map(|u| doc::file_url_to_path(u).or_else(|| Some(PathBuf::from(u))))
                .filter(|p| doc::is_markdown(p))
            {
                m.open_tab(p);
            }
        })
        .child(toolbar(m))
        .child(overlays(m))
        .child(dynamic(body))
        .child(dynamic(move || m.find_open.get().then(|| find_bar(m))))
        .child(toast_layer(m))
}
