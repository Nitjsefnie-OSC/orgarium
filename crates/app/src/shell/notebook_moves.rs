use super::notebook_tree::NotebookTree;
use super::paste::{Clip, How};
use gpui::{App, Context, Entity, EntityId, Global, Window};
use notebook::Index;
use runtime::{Move, Moving, Notebook};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ui_kit::Moves;

/// What a drag holds, and the list it came from, until it lands or the next starts.
#[derive(Default)]
struct Dragging(Option<(EntityId, Clip)>);

impl Global for Dragging {}

/// Read on a drop too, which comes once the drag itself is over.
fn dragged(cx: &App) -> Option<(EntityId, Clip)> {
    cx.try_global::<Dragging>().and_then(|d| d.0.clone())
}

pub(super) fn take_dragged(cx: &mut App) -> Option<Clip> {
    let clip = dragged(cx).map(|(_, clip)| clip);
    cx.set_global(Dragging(None));
    clip
}

impl NotebookTree {
    pub(super) fn start_drag(&mut self, id: &str, cx: &mut Context<Self>) {
        let from = self.list.entity_id();
        cx.set_global(Dragging(self.clip(id, How::Drag).map(|clip| (from, clip))));
    }

    /// Whether what is dragged would move into the folder, or ask first there. A list,
    /// which shows no folders, takes only what comes from another tab, and only when it
    /// then shows it.
    pub(super) fn takes_drop(&self, dir: &Path, cx: &App) -> bool {
        if !self.view.tree && !self.keeps(cx) {
            return false;
        }
        dragged(cx).is_some_and(|(from, clip)| {
            let own_list = !self.view.tree && from == self.list.entity_id();
            let answer = self.answer(clip.path(), dir, How::Drag, clip.notebook(), cx);
            !own_list && !matches!(answer, Move::NoOp | Move::Impossible)
        })
    }

    fn keeps(&self, cx: &App) -> bool {
        let spine = super::spine_tabs::spine(cx);
        let put = runtime::spine::find(&self.tab, &spine).put(&spine);
        put.is_some_and(|p| p.tab == self.tab)
    }

    pub(super) fn drop_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(clip) = take_dragged(cx) {
            self.put(clip.to(dir), window, cx);
        }
    }

    pub(super) fn answer(
        &self,
        from: &Path,
        dir: &Path,
        how: How,
        notebook: &Entity<Notebook>,
        cx: &App,
    ) -> Move {
        let (from_index, to_index) = (notebook.read(cx).snapshot(), self.here(cx));
        runtime::check_move(Moving {
            from,
            dir,
            kind: how.kind(),
            from_index: &from_index,
            to_index: &to_index,
        })
    }

    pub(super) fn here(&self, cx: &App) -> Arc<Index> {
        self.notebook().read(cx).snapshot()
    }

    pub(super) fn moves(&self, cx: &mut Context<Self>) -> Moves {
        let this = cx.weak_entity();
        Box::new(move |into, cx| {
            let tree = this.upgrade();
            tree.is_some_and(|t| t.read(cx).takes_drop(&t.read(cx).dir_at(into), cx))
        })
    }
}
