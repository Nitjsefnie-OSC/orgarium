use super::notebooks::edit_config;
use super::plus::{Plus, PlusEvent, Step, taken_ids};
use super::registry::{config, roots};
use gpui::{Context, Entity, PathPromptOptions, Window};
use note_page::theme;
use runtime::spine::Key;
use runtime::{ConfigFile, Look, Nesting, Query, Refusal, Sources, Tab};
use std::path::{Path, PathBuf};
use ui_kit::PromptField;

type Answer = (Nesting, bool);

pub(super) enum Plan {
    Make {
        folder: PathBuf,
        look: Look,
    },
    MakeView {
        folder: PathBuf,
        id: String,
        look: Look,
    },
    View {
        folder: PathBuf,
        id: String,
    },
    Track {
        folder: PathBuf,
        views: Vec<Tab>,
    },
}

impl Plus {
    pub(super) fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.path.read(cx).value(cx);
        let folder = self.folders.folder(&text).ok();
        if self.answer.as_ref().map(|(f, _)| f) == folder.as_ref() {
            return;
        }
        self.answer = None;
        let Some(folder) = folder else {
            self.asking = None;
            return cx.notify();
        };
        self.asking = Some(self.nesting(folder, Self::answered, window, cx));
        cx.notify();
    }

    fn nesting(
        &mut self,
        folder: PathBuf,
        then: fn(&mut Self, PathBuf, Answer, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        let (asked, roots) = (folder.clone(), roots(cx));
        let answer = runtime::spawn_io(cx, move || {
            (runtime::nesting(&asked, &roots), asked.exists())
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            _ = this.update_in(cx, |p, window, cx| then(p, folder, answer, window, cx));
        })
    }

    fn answered(
        &mut self,
        folder: PathBuf,
        (answer, there): Answer,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.there = there;
        if matches!(answer, Nesting::Inside(_)) && !self.id_typed {
            let name = match &self.step {
                Step::New => self.name.read(cx).value(cx),
                Step::Existing(_) => file_name(&folder),
            };
            let id = runtime::suggest_id(&name, taken_ids(cx).iter().map(String::as_str));
            self.id.update(cx, |f, cx| f.set_text(&id, w, cx));
        }
        self.answer = Some((folder, answer));
        cx.notify();
    }

    pub(super) fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        self.picking = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = picked.await else {
                return;
            };
            if let Some(folder) = paths.pop() {
                _ = this.update_in(cx, |p, window, cx| p.existing(folder, window, cx));
            }
        }));
    }

    pub(super) fn existing(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        for field in self.fields() {
            field.update(cx, |f, cx| f.wait(cx));
        }
        self.asking = Some(self.nesting(folder, Self::picked, window, cx));
        cx.notify();
    }

    fn picked(&mut self, folder: PathBuf, answer: Answer, w: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        for field in self.fields() {
            field.update(cx, |f, cx| f.resume(cx));
        }
        let (free, inside) = (
            matches!(answer.0, Nesting::Free | Nesting::Tracked),
            matches!(answer.0, Nesting::Inside(_)),
        );
        (self.step, self.id_typed, self.failed) = (Step::Existing(folder.clone()), false, None);
        self.answered(folder.clone(), answer, w, cx);
        match (free, inside) {
            (true, _) => self.run(
                Plan::Track {
                    folder,
                    views: Vec::new(),
                },
                w,
                cx,
            ),
            (_, true) => w.focus(&gpui::Focusable::focus_handle(self.id.read(cx), cx), cx),
            _ => w.focus(&self.buttons[2], cx),
        }
    }

    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            cx.emit(PlusEvent::Closed);
        }
    }

    pub(super) fn offers_view(&self) -> bool {
        let inside = matches!(self.answer, Some((_, Nesting::Inside(_))));
        inside && !(self.step == Step::New && self.there)
    }

    pub(super) fn plan(&self, cx: &gpui::App) -> Option<Plan> {
        let (folder, answer) = self.answer.as_ref()?;
        let folder = folder.clone();
        let field = |f: &Entity<PromptField>| f.read(cx).passes(cx).then(|| f.read(cx).value(cx));
        match (&self.step, answer) {
            (Step::New, _) if self.there => None,
            (Step::New, answer) => {
                let name = field(&self.name)?;
                field(&self.path)?;
                match answer {
                    Nesting::Free => {
                        let theme = self.theme.map(|i| theme::names()[i].to_owned());
                        let name = (name != file_name(&folder)).then_some(name);
                        let look = Look { name, theme };
                        Some(Plan::Make { folder, look })
                    }
                    Nesting::Inside(_) => {
                        let id = field(&self.id)?;
                        let name = (name != id).then_some(name);
                        let look = Look { name, theme: None };
                        Some(Plan::MakeView { folder, id, look })
                    }
                    Nesting::Tracked | Nesting::Holds(_) => None,
                }
            }
            (Step::Existing(_), Nesting::Inside(_)) => Some(Plan::View {
                folder,
                id: field(&self.id)?,
            }),
            (Step::Existing(_), Nesting::Holds(roots)) => {
                let views = turned(roots, cx);
                Some(Plan::Track { folder, views })
            }
            (Step::Existing(_), _) => None,
        }
    }

    pub(super) fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(plan) = self.plan(cx).filter(|_| !self.busy) {
            self.run(plan, window, cx);
        }
    }

    fn run(&mut self, plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        (self.busy, self.failed) = (true, None);
        for field in self.fields() {
            field.update(cx, |f, cx| f.wait(cx));
        }
        let task = edit_config(cx, move |file| act(plan, file));
        self.working = Some(cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            _ = this.update_in(cx, |p, window, cx| p.done(done, window, cx));
        }));
        cx.notify();
    }

    fn fields(&self) -> [Entity<PromptField>; 3] {
        [self.name.clone(), self.path.clone(), self.id.clone()]
    }

    fn done(&mut self, done: Result<Key, Refusal>, window: &mut Window, cx: &mut Context<Self>) {
        let why = match done {
            Ok(key) => return cx.emit(PlusEvent::Show(key)),
            Err(Refusal::Folder(why)) => (Some(self.folder_field()), why),
            Err(Refusal::Then(why)) => (self.then_field(), why),
        };
        self.busy = false;
        for field in self.fields() {
            field.update(cx, |f, cx| f.resume(cx));
        }
        match why {
            (Some(field), why) => field.update(cx, |f, cx| f.refuse(why.into(), window, cx)),
            (None, why) => self.failed = Some(why.into()),
        }
        if self.step == Step::New {
            self.answer = None;
            self.ask(window, cx);
        }
        cx.notify();
    }

    fn folder_field(&self) -> Entity<PromptField> {
        match self.folders.follow.get() {
            true => self.name.clone(),
            false => self.path.clone(),
        }
    }

    fn then_field(&self) -> Option<Entity<PromptField>> {
        let inside = matches!(&self.answer, Some((_, Nesting::Inside(_))));
        match (&self.step, inside) {
            (_, true) => Some(self.id.clone()),
            (Step::New, false) => Some(self.folder_field()),
            (Step::Existing(_), false) => None,
        }
    }
}

fn act(plan: Plan, file: &ConfigFile) -> Result<Key, Refusal> {
    let then = |e: std::io::Error| Refusal::Then(e.to_string());
    let real = |f: &Path| runtime::canonicalize(f).map_err(then);
    let none = Look::default();
    match plan {
        Plan::Make { folder, look } => {
            runtime::make_folder(&folder, || file.track(&folder, &look, &[]))?;
            Ok(Key::Notebook(real(&folder)?))
        }
        Plan::MakeView { folder, id, look } => {
            runtime::make_folder(&folder, || file.add_view(&id, &over(&folder), None, &look))?;
            Ok(Key::View(id))
        }
        Plan::View { folder, id } => {
            file.add_view(&id, &over(&folder), None, &none)
                .map_err(then)?;
            Ok(Key::View(id))
        }
        Plan::Track { folder, views } => {
            file.track(&folder, &none, &views).map_err(then)?;
            Ok(Key::Notebook(real(&folder)?))
        }
    }
}

fn over(folder: &Path) -> Query {
    Query {
        sources: Sources::Folders(vec![folder.to_path_buf()]),
        filter: None,
    }
}

pub(super) fn file_name(folder: &Path) -> String {
    let name = folder.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_default()
}

/// The views the notebooks a folder holds turn into: each keeps its name and its theme.
pub(super) fn turned(roots: &[PathBuf], cx: &gpui::App) -> Vec<Tab> {
    let config = config(cx);
    let mut taken = taken_ids(cx);
    let look = |root: &PathBuf| config.tabs.iter().find(|t| t.root() == Some(root));
    let mut views = Vec::new();
    for root in roots {
        let look = look(root).map(|t| t.look().clone()).unwrap_or_default();
        let folder = file_name(root);
        let name = look.name.unwrap_or_else(|| folder.clone());
        let theme = look.theme.filter(|t| theme::named(t).is_some());
        let theme = theme.unwrap_or_else(|| theme::hue_for(&folder).to_owned());
        let id = runtime::suggest_id(&name, taken.iter().map(String::as_str));
        taken.push(id.clone());
        let look = Look {
            name: Some(name),
            theme: Some(theme),
        };
        let (query, inbox) = (over(root), None);
        views.push(Tab::View {
            id,
            query,
            inbox,
            look,
        });
    }
    views
}
