use super::registry::{config, config_file};
use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Task, Window, div, px,
};
use note_page::style;
use runtime::Nesting;
use runtime::spine::Key;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use ui_kit::{Check, Hint, InputEvent, PromptEvent, PromptField};

pub(super) const PLUS: &str = "plus";

pub(super) enum PlusEvent {
    Closed,
    Show(Key),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    New,
    Existing(PathBuf),
}

#[derive(Clone)]
pub(super) struct Folders {
    pub home: Option<PathBuf>,
    pub base: PathBuf,
    pub there: Rc<RefCell<HashSet<String>>>,
    pub follow: Rc<Cell<bool>>,
}

pub struct Plus {
    pub(super) step: Step,
    pub(super) name: Entity<PromptField>,
    pub(super) path: Entity<PromptField>,
    pub(super) id: Entity<PromptField>,
    pub(super) theme: Option<usize>,
    pub(super) answer: Option<(PathBuf, Nesting)>,
    pub(super) there: bool,
    pub(super) busy: bool,
    pub(super) failed: Option<SharedString>,
    pub(super) folders: Folders,
    pub(super) id_typed: bool,
    pub(super) buttons: [FocusHandle; 3],
    pub(super) asking: Option<Task<()>>,
    pub(super) picking: Option<Task<()>>,
    pub(super) working: Option<Task<()>>,
    _listing: Task<()>,
    _events: Vec<Subscription>,
}

impl EventEmitter<PlusEvent> for Plus {}

impl Folders {
    pub fn shown(&self, folder: &Path) -> String {
        super::shown::folder(folder, self.home.as_deref())
    }

    pub fn folder(&self, text: &str) -> Result<PathBuf, String> {
        let rest = (text.strip_prefix('~'))
            .filter(|r| r.is_empty() || r.starts_with(['/', '\\']))
            .map(|r| r.trim_start_matches(['/', '\\']));
        let (path, typed) = match (rest, &self.home) {
            (Some(rest), Some(home)) => (home.join(rest), PathBuf::from(rest)),
            _ => (PathBuf::from(text), PathBuf::from(text)),
        };
        if text.is_empty() {
            return Err("A folder cannot be empty.".into());
        }
        if !path.is_absolute() {
            return Err("Write the folder in full, from ~ or the top.".into());
        }
        for part in typed.components() {
            if let Component::Normal(name) = part {
                notebook::check_name(&name.to_string_lossy())?;
            }
        }
        if path.file_name().is_none() {
            return Err("A folder needs a name.".into());
        }
        self.free(&path)?;
        Ok(path)
    }

    fn free(&self, path: &Path) -> Result<(), String> {
        let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let listed = path.parent() == Some(self.base.as_path());
        match listed && name.is_some_and(|n| self.there.borrow().contains(&n)) {
            true => Err(notebook::taken(path)),
            false => Ok(()),
        }
    }

    fn name(&self, text: &str) -> Result<(), String> {
        if !self.follow.get() {
            return notebook::check_title(text).map(drop);
        }
        let name = notebook::check_name(text)?;
        self.free(&self.base.join(name))
    }
}

fn check(f: impl Fn(&str) -> Result<(), String> + 'static) -> Check {
    Rc::new(move |text| f(text).map_err(Into::into))
}

impl Plus {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = config_file(cx).and_then(|f| f.home);
        let base = (config(cx).new_notebooks.clone())
            .unwrap_or_else(|| home.clone().unwrap_or_default().join("Notes"));
        let folders = Folders {
            home,
            base,
            there: Default::default(),
            follow: Rc::new(Cell::new(true)),
        };
        let ids = taken_ids(cx);
        let id_check = check(move |id| runtime::check_id(id, ids.iter().map(String::as_str)));
        let id = cx.new(|cx| PromptField::new("", hint("Id", "add"), id_check, window, cx));
        let (f, start) = (folders.clone(), folders.shown(&folders.base));
        let path_check = check(move |text| f.folder(text).map(drop));
        let start = format!("{start}{}", std::path::MAIN_SEPARATOR);
        let path =
            cx.new(|cx| PromptField::new(&start, hint("Folder", "create"), path_check, window, cx));
        let f = folders.clone();
        let name_check = check(move |text| f.name(text));
        let name =
            cx.new(|cx| PromptField::new("", hint("Name", "create"), name_check, window, cx));
        let mut events = Vec::new();
        for (field, on) in [
            (&name, Self::on_name as Changed),
            (&path, Self::on_path),
            (&id, Self::on_id),
        ] {
            let input = field.read(cx).input().clone();
            events.push(
                cx.subscribe_in(&input, window, move |p, _, e: &InputEvent, w, cx| {
                    if matches!(e, InputEvent::Change) {
                        on(p, w, cx)
                    }
                }),
            );
            events.push(
                cx.subscribe_in(field, window, |p, _, e: &PromptEvent, w, cx| match e {
                    PromptEvent::Commit(_) => p.create(w, cx),
                    PromptEvent::Cancel => p.close(cx),
                }),
            );
        }
        let _listing = list(&folders, &[&name, &path], cx);
        Plus {
            step: Step::New,
            name,
            path,
            id,
            theme: None,
            answer: None,
            there: false,
            busy: false,
            failed: None,
            folders,
            id_typed: false,
            buttons: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
            asking: None,
            picking: None,
            working: None,
            _listing,
            _events: events,
        }
    }

    fn on_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folders.follow.get() {
            let name = self.name.read(cx).value(cx);
            let shown = self.folders.shown(&self.folders.base.join(&name));
            self.path.update(cx, |f, cx| f.set_text(&shown, window, cx));
            match name.is_empty() {
                true => (self.answer, self.asking) = (None, None),
                false => self.ask(window, cx),
            }
        }
        cx.notify();
    }

    fn on_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.folders.follow.set(false);
        self.name.update(cx, |f, cx| f.recheck(cx));
        self.ask(window, cx);
    }

    fn on_id(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.id_typed = true;
        cx.notify();
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.name.focus_handle(cx), cx);
    }
}

type Changed = fn(&mut Plus, &mut Window, &mut Context<Plus>);

fn hint(what: &str, commit: &str) -> Hint {
    Hint::new(what.to_owned(), commit.to_owned(), "cancel").in_form()
}

pub(super) fn taken_ids(cx: &gpui::App) -> Vec<String> {
    let config = config(cx);
    let ids = config.tabs.iter().filter_map(|t| t.id().map(str::to_owned));
    ids.chain(config.listed_views.iter().cloned()).collect()
}

/// What the folder for new notebooks holds, read once, so a name is checked as it is typed.
fn list(folders: &Folders, fields: &[&Entity<PromptField>], cx: &mut Context<Plus>) -> Task<()> {
    let base = folders.base.clone();
    let read = runtime::spawn_io(cx, move || {
        let entries = std::fs::read_dir(base).into_iter().flatten().flatten();
        let names = entries.map(|e| e.file_name().to_string_lossy().to_lowercase());
        names.collect::<HashSet<_>>()
    });
    let (there, fields) = (
        folders.there.clone(),
        fields.iter().map(|f| (*f).clone()).collect::<Vec<_>>(),
    );
    cx.spawn(async move |this, cx| {
        *there.borrow_mut() = read.await;
        _ = this.update(cx, |_, cx| {
            for field in fields {
                field.update(cx, |f, cx| f.recheck(cx));
            }
            cx.notify();
        });
    })
}

impl Render for Plus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let weak = cx.weak_entity();
        let mut stops = Vec::new();
        let body = super::plus_view::body(self, &mut stops, cx);
        stops.extend(self.buttons.iter().cloned());
        ui_kit::modal(PLUS, "Add a tab", p)
            .width(px(460.))
            .stops(stops)
            .on_close(move |_, cx| _ = weak.update(cx, |p, cx| p.close(cx)))
            .child(div().flex().flex_col().gap(px(10.)).child(body))
    }
}

pub(super) type Open = (Entity<Plus>, Subscription);

impl super::frame::Frame {
    pub(super) fn open_plus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let plus = cx.new(|cx| Plus::new(window, cx));
        let events = cx.subscribe_in(&plus, window, |f, _, e: &PlusEvent, window, cx| {
            f.plus = None;
            match e {
                PlusEvent::Closed => f.focus_page(window, cx),
                PlusEvent::Show(key) => f.show_page(key.clone(), window, cx),
            }
            cx.notify();
        });
        plus.update(cx, |p, cx| p.focus(window, cx));
        self.plus = Some((plus, events));
        cx.notify();
    }

    pub(super) fn plus_card(&self) -> Option<Entity<Plus>> {
        self.plus.as_ref().map(|(p, _)| p.clone())
    }
}
