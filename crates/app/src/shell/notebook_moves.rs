use super::notebook_tree::NotebookTree;
use super::paste::{How, Put};
use gpui::{App, Context, Entity, Window};
use notebook::Index;
use runtime::{Move, Moving, Notebook};
use std::path::Path;
use std::sync::Arc;
use ui_kit::Moves;

impl NotebookTree {
    pub(super) fn offered(&self, id: &str, into: Option<&str>, cx: &App) -> bool {
        let Some(row) = self.row(id) else {
            return false;
        };
        matches!(
            self.answer(
                row.path(),
                &self.dir_at(into),
                How::Drag,
                self.notebook(),
                cx
            ),
            Move::Ok(_) | Move::Clash { .. }
        )
    }

    pub(super) fn move_row(
        &mut self,
        id: &str,
        into: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.row(id) {
            let put = Put {
                row,
                notebook: self.notebook().clone(),
                dir: self.dir_at(into),
                how: How::Drag,
            };
            self.put(put, window, cx);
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

    pub(super) fn moves(&self, cx: &mut Context<Self>) -> Option<Moves> {
        let this = cx.weak_entity();
        self.view.tree.then(|| -> Moves {
            Box::new(move |id, into, cx| {
                this.upgrade()
                    .is_some_and(|t| t.read(cx).offered(id, into, cx))
            })
        })
    }
}
