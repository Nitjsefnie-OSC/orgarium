use gpui::{App, AppContext, Context, Entity, EventEmitter, Global};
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

    pub(super) fn has_reach(&self, tab: &Key) -> bool {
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
