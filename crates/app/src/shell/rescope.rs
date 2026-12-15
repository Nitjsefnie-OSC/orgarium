use super::Shell;
use super::doc::offer;
use super::history::Rescoped;
use super::settings::{ConfigChanged, Settings, config, roots, roots_differ};
use gpui::{Context, Entity};
use notebook::Scope;
use runtime::Config;
use std::sync::Arc;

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
