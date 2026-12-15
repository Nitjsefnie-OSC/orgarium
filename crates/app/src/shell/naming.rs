use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::{acquire_notebook, roots};
use gpui::{App, Context, Entity, SharedString, Subscription, Task, Window};
use notebook::{Index, Scope};
use runtime::Notebook;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use ui_kit::{Check, Hint};

pub(super) struct Held {
    scope: Scope,
    index: Rc<RefCell<Arc<Index>>>,
    _notebook: Entity<Notebook>,
    _events: Subscription,
}

impl NotebookTree {
    pub(super) fn holding(
        notebook: &Entity<Notebook>,
        inbox: &Path,
        cx: &mut Context<Self>,
    ) -> Vec<Held> {
        let own = Self::follow(notebook.clone(), cx);
        let roots = roots(cx);
        let other = (!own.scope.holds(inbox))
            .then(|| notebook::listed_root(inbox, &roots))
            .flatten()
            .map(|root| Scope::Folder(root.to_path_buf()))
            .map(|scope| Self::follow(acquire_notebook(scope, cx), cx));
        std::iter::once(own).chain(other).collect()
    }

    fn follow(notebook: Entity<Notebook>, cx: &mut Context<Self>) -> Held {
        let scope = notebook.read(cx).scope().clone();
        let index = Rc::new(RefCell::new(notebook.read(cx).snapshot()));
        let kept = index.clone();
        let _events = cx.subscribe(&notebook, move |_, _, now: &Arc<Index>, _| {
            *kept.borrow_mut() = now.clone()
        });
        Held {
            scope,
            index,
            _notebook: notebook,
            _events,
        }
    }

    pub(super) fn ask_name(
        &mut self,
        id: &str,
        name: &str,
        hint: Hint,
        check: Check,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.list.update(cx, |l, cx| {
            l.edit(id.to_owned().into(), name, hint, check, window, cx)
        });
        cx.emit(NotebookEvent::Lock(true));
    }

    pub(super) fn name_check(&self, path: PathBuf, note: bool) -> Check {
        let dir = path.parent().unwrap_or(&path);
        let index = self.held.iter().find(|h| h.scope.holds(dir));
        let index = index.map(|h| h.index.clone()).unwrap_or_default();
        Rc::new(move |name| {
            let taken = |to: &Path| held(&index.borrow(), to);
            let free = notebook::free_path(&path, name, note, taken);
            free.map(|_| ()).map_err(Into::into)
        })
    }

    pub(super) fn waiting(&self, cx: &App) -> bool {
        self.list.read(cx).waiting(cx)
    }

    pub(super) fn settle(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.list.clone();
        if list.update(cx, |l, cx| l.answer(id, Ok(()), window, cx)) {
            cx.emit(NotebookEvent::Lock(false));
        }
    }

    pub(super) fn answered<E: std::fmt::Display + 'static>(
        &mut self,
        id: &str,
        task: Task<Result<PathBuf, E>>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = id.to_owned();
        self._naming = Some(cx.spawn_in(window, async move |this, cx| {
            let done = task.await.map_err(|e| e.to_string());
            _ = this.update_in(cx, |p, window, cx| {
                let answer = done.as_ref().map(|_| ()).map_err(SharedString::from);
                let list = p.list.clone();
                let open = list.update(cx, |l, cx| l.answer(&id, answer, window, cx));
                match done {
                    Ok(path) => {
                        if open {
                            cx.emit(NotebookEvent::Lock(false));
                        }
                        then(p, path, cx);
                        cx.notify();
                    }
                    Err(why) if !open => p.fail(why, cx),
                    Err(_) => {}
                }
            });
        }));
    }
}

fn held(index: &Index, to: &Path) -> bool {
    let dirs = index
        .folders()
        .iter()
        .chain(index.others())
        .map(PathBuf::as_path);
    let mut near = index.note_files().chain(dirs);
    near.any(|p| notebook::same_name(p, to))
}

pub(super) fn title_check() -> Check {
    Rc::new(|title| notebook::check_title(title).map(|_| ()).map_err(Into::into))
}
