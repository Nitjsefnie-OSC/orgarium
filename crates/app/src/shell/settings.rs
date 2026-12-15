use super::doc::offer;
use super::drawer::Drawer;
use super::frame::{Frame, Shown};
use super::history::{Listing, Rescoped, Screen};
use super::{Shell, spine_tabs};
use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, Window};
use notebook::Scope;
use runtime::spine::{Key, Tab};
use runtime::{Config, ConfigFile};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Held(Entity<Settings>);
impl Global for Held {}

pub(super) struct Settings {
    config: Arc<Config>,
    file: Option<ConfigFile>,
}

#[derive(Clone, Debug)]
pub(super) struct ConfigChanged {
    pub before: Arc<Config>,
    pub now: Arc<Config>,
    before_spine: Vec<Tab>,
    now_spine: Vec<Tab>,
}

impl EventEmitter<ConfigChanged> for Settings {}

impl ConfigChanged {
    fn new(before: Arc<Config>, now: Arc<Config>) -> Self {
        let before_spine = runtime::spine::spine(&before);
        let now_spine = runtime::spine::spine(&now);
        Self {
            before,
            now,
            before_spine,
            now_spine,
        }
    }

    pub fn roots_changed(&self) -> bool {
        roots_differ(&self.before, &self.now)
    }

    pub fn root_removed(&self, root: &Path) -> bool {
        self.before.notebooks().any(|r| r == root) && !self.now.notebooks().any(|r| r == root)
    }

    /// On the spine before and not now.
    pub fn left(&self, tab: &Key) -> bool {
        self.before_spine.iter().any(|t| t.key() == tab)
            && !self.now_spine.iter().any(|t| t.key() == tab)
    }

    /// On the spine before, and now gone or with another entry or reach.
    pub fn changed(&self, tab: &Key) -> bool {
        let Some(was) = self.before_spine.iter().find(|t| t.key() == tab) else {
            return false;
        };
        let Some(is) = self.now_spine.iter().find(|t| t.key() == tab) else {
            return true;
        };
        was.user() != is.user() || was.reach(&self.before_spine) != is.reach(&self.now_spine)
    }

    fn has_reach(&self, tab: &Key) -> bool {
        runtime::spine::find(tab, &self.now_spine)
            .reach(&self.now_spine)
            .is_some()
    }
}

impl Settings {
    pub(super) fn init(config: Option<Config>, cx: &mut App) -> Option<Entity<Settings>> {
        if cx.try_global::<Held>().is_some() {
            return None;
        }
        let entity = cx.new(|_| Settings {
            config: Arc::new(config.unwrap_or_default()),
            file: None,
        });
        cx.set_global(Held(entity.clone()));
        Some(entity)
    }

    pub(super) fn set(&mut self, config: Config, cx: &mut Context<Self>) {
        if *self.config == config {
            return;
        }
        let now = Arc::new(config);
        let before = std::mem::replace(&mut self.config, Arc::clone(&now));
        cx.emit(ConfigChanged::new(before, now));
    }
}

pub(super) fn roots_differ(a: &Config, b: &Config) -> bool {
    let a: BTreeSet<&Path> = a.notebooks().collect();
    let b: BTreeSet<&Path> = b.notebooks().collect();
    a != b
}

pub(super) fn settings(cx: &App) -> Entity<Settings> {
    cx.global::<Held>().0.clone()
}

pub(super) fn config(cx: &App) -> Arc<Config> {
    cx.try_global::<Held>()
        .map(|h| Arc::clone(&h.0.read(cx).config))
        .unwrap_or_default()
}

pub(super) fn roots(cx: &App) -> Vec<PathBuf> {
    config(cx).notebooks().map(PathBuf::from).collect()
}

pub(super) fn names(cx: &App) -> HashMap<PathBuf, String> {
    let config = config(cx);
    let named = config
        .tabs
        .iter()
        .filter_map(|t| Some((t.root()?.to_path_buf(), t.look().name.clone()?)));
    named.collect()
}

pub(super) fn config_file(cx: &App) -> Option<ConfigFile> {
    let given = cx
        .try_global::<Held>()
        .and_then(|h| h.0.read(cx).file.clone());
    given.or_else(ConfigFile::user)
}

#[cfg(test)]
pub(super) fn set_config_file_for_test(file: ConfigFile, cx: &mut App) {
    if let Some(entity) = cx.try_global::<Held>().map(|h| h.0.clone()) {
        entity.update(cx, |s, _| s.file = Some(file));
    }
}

impl Shell {
    pub(super) fn on_config(
        &mut self,
        _: Entity<Settings>,
        change: &ConfigChanged,
        cx: &mut Context<Self>,
    ) {
        if change.roots_changed() {
            self.rescope(cx);
        }
    }

    pub(super) fn rescoping(&self) -> bool {
        self.pending_rescope.is_some()
    }

    pub(super) fn rescope_if_stale(
        &mut self,
        loaded: &Arc<Config>,
        cx: &mut Context<Self>,
    ) -> bool {
        let current = config(cx);
        if !Arc::ptr_eq(loaded, &current) && roots_differ(loaded, &current) {
            self.rescope(cx);
            return true;
        }
        false
    }

    pub(super) fn rescope(&mut self, cx: &mut Context<Self>) {
        self.pending_rescope = None;
        let roots = roots(cx);
        if let Some(root) = notebook::listed_root(self.path.as_path(), &roots) {
            return self.apply_scope(Scope::Folder(root.to_path_buf()), cx);
        }
        let path = self.path.as_path().to_path_buf();
        let check = runtime::spawn_io(cx, move || Scope::for_note(&path, &roots));
        self.pending_rescope = Some(cx.spawn(async move |this, cx| {
            let scope = check.await;
            let _ = this.update(cx, |s, cx| {
                s.pending_rescope = None;
                s.apply_scope(scope, cx);
            });
        }));
    }

    fn apply_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if self.switch_notebook(scope, cx) {
            let snap = self.notebook.read(cx).snapshot();
            let path = self.path.as_path().to_path_buf();
            self.page.update(cx, |p, cx| offer(p, &snap, &path, cx));
        }
        cx.emit(Rescoped);
    }
}

impl Drawer {
    fn drop_changed(&mut self, change: &ConfigChanged) {
        self.trees.retain(|k, _| !change.changed(k));
        if self.from.as_ref().is_some_and(|(_, k)| change.left(k)) {
            self.from = None;
        }
        self.left_on_note.retain(|k, _| !change.left(k));
        if self.spring.as_ref().is_some_and(|(k, _)| change.left(k)) {
            self.spring = None;
        }
        if self.hovered.as_ref().is_some_and(|k| change.left(k)) {
            self.hovered = None;
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|k| change.left(k) || (*k != Key::Home && !change.has_reach(k)))
        {
            self.preview = None;
        }
        if self
            .parting
            .borrow()
            .as_ref()
            .is_some_and(|k| change.left(k))
        {
            *self.parting.borrow_mut() = None;
        }
    }
}

impl Frame {
    pub(super) fn light_tab(&mut self, tab: Key, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.last_lit = tab.clone();
        let spine = spine_tabs::spine(cx);
        let kept = |k: &Key| *k == tab || spine.iter().any(|t| t.key() == k);
        self.drawer.trees.retain(|k, _| kept(k));
        self.drawer.left_on_note.retain(|k, _| kept(k));
        match &self.shown {
            Shown::Note(shell) if tab != Key::Home => {
                let note = shell.read(cx).path.as_path().to_path_buf();
                self.drawer.left_on_note.insert(tab.clone(), note);
            }
            _ => _ = self.drawer.left_on_note.remove(&tab),
        }
        self.choose(&tab, window, cx);
        if let (Some(tree), Shown::Note(shell)) = (self.drawer.tree(), &self.shown) {
            let path = shell.read(cx).path.as_path().to_path_buf();
            tree.update(cx, |t, cx| t.reveal_note(&path, cx));
        }
    }

    pub(super) fn on_config(
        &mut self,
        _: &Entity<Settings>,
        change: &ConfigChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waits = matches!(
            &self.shown,
            Shown::Note(shell) if change.roots_changed() || shell.read(cx).rescoping()
        );
        self.drawer.awaiting_rescope = waits;
        if self
            .tab_menu
            .as_ref()
            .is_some_and(|m| change.changed(&m.tab))
        {
            self.dismiss_tab_menu(window, cx);
        }
        self.drawer.drop_changed(change);
        self.refresh_shown_for_config(change, window, cx);
        if !waits {
            self.relight(window, cx);
        } else {
            self.keys_back_if_hidden(window, cx);
            cx.notify();
        }
    }

    fn refresh_shown_for_config(
        &mut self,
        change: &ConfigChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &self.shown {
            Shown::Note(_) | Shown::Dashboard(_) => {}
            Shown::Notebook(page) => {
                let listing = page.read(cx).listing(cx);
                if change.left(&listing.tab) {
                    self.go_home(window, cx);
                } else if change.changed(&listing.tab) {
                    let shown = self.page_of(listing.clone(), window, cx);
                    self.replace_shown(shown, Screen::Notebook(listing), window, cx);
                }
            }
            Shown::Empty(tab) => {
                let tab = tab.clone();
                if change.left(&tab) {
                    self.go_home(window, cx);
                } else if change.changed(&tab) || change.has_reach(&tab) {
                    let listing = Listing::of(tab);
                    let shown = self.page_of(listing.clone(), window, cx);
                    self.replace_shown(shown, Screen::Notebook(listing), window, cx);
                }
            }
        }
    }

    pub(super) fn on_rescoped(
        &mut self,
        _: &Entity<Shell>,
        _: &Rescoped,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drawer.awaiting_rescope = false;
        self.relight(window, cx);
    }

    fn relight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.lit(cx);
        let spine = spine_tabs::spine(cx);
        let chosen_valid = self.drawer.chosen == tab
            || self.drawer.chosen == Key::Home
            || spine
                .iter()
                .find(|t| t.key() == &self.drawer.chosen)
                .is_some_and(|t| t.reach(&spine).is_some());
        if tab != self.drawer.last_lit || !chosen_valid {
            self.light_tab(tab, window, cx);
        } else {
            let chosen = self.drawer.chosen.clone();
            self.ensure_drawer_view(&chosen, window, cx);
            if let Some(preview) = self.drawer.preview.clone() {
                self.ensure_drawer_view(&preview, window, cx);
            }
        }
        if !self.drawer.has_view(&self.drawer.chosen) {
            (self.drawer.open, self.drawer.peeking) = (false, false);
        }
        self.keys_back_if_hidden(window, cx);
        cx.notify();
    }

    fn ensure_drawer_view(&mut self, tab: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let had_tree = self.drawer.trees.contains_key(tab);
        self.view_of(tab, window, cx);
        if !had_tree
            && let (Some((tree, _)), Shown::Note(shell)) = (self.drawer.trees.get(tab), &self.shown)
        {
            let tree = tree.clone();
            let path = shell.read(cx).path.as_path().to_path_buf();
            tree.update(cx, |t, cx| t.reveal_note(&path, cx));
        }
    }
}
