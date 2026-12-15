use super::nest::{Nested, resolve_folder};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub new_notebooks: Option<PathBuf>,
    pub inbox: Option<PathBuf>,
    pub tabs: Vec<Tab>,
    pub listed_notebooks: Vec<PathBuf>,
    pub listed_views: Vec<String>,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    /// A tracked folder: new notes go where they are put in its tree, else its root.
    Notebook { root: PathBuf, look: Look },
    /// The notes a query keeps, as a list; new notes go to its inbox, else the Inbox. Its id
    /// is what the app keeps its state by, and its name unless it has one.
    View {
        id: String,
        query: Query,
        inbox: Option<PathBuf>,
        look: Look,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub name: Option<String>,
    pub theme: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub sources: Sources,
    pub filter: Option<String>,
}

/// Folders are inside tracked notebooks, which never nest, so each names its notebook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sources {
    Folders(Vec<PathBuf>),
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Nested(Nested),
    Tab { n: usize, why: String },
    Inbox(PathBuf),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Nested(pair) => pair.fmt(f),
            Problem::Tab { n, why } => write!(f, "tab {n}: {why}"),
            Problem::Inbox(path) => write!(f, "inbox {path:?} is not inside any notebook"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    pub tab: Tab,
    pub views_gone: Vec<Tab>,
    pub views_changed: Vec<(Tab, Tab)>,
    pub inbox_moves: bool,
}

impl Tab {
    pub fn root(&self) -> Option<&Path> {
        match self {
            Tab::Notebook { root, .. } => Some(root),
            Tab::View { .. } => None,
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Tab::Notebook { .. } => None,
            Tab::View { id, .. } => Some(id),
        }
    }

    pub fn look(&self) -> &Look {
        match self {
            Tab::Notebook { look, .. } | Tab::View { look, .. } => look,
        }
    }

    pub fn own_inbox(&self) -> Option<&Path> {
        match self {
            Tab::Notebook { root, .. } => Some(root),
            Tab::View { inbox, .. } => inbox.as_deref(),
        }
    }
}

impl Config {
    pub fn notebooks(&self) -> impl Iterator<Item = &Path> {
        self.tabs.iter().filter_map(Tab::root)
    }

    pub fn inbox_folder(&self) -> Option<PathBuf> {
        let tracked = |f: &PathBuf| notebook::listed_root(f, self.notebooks()).is_some();
        let first = || Some(self.notebooks().next()?.join("inbox"));
        self.inbox.clone().filter(tracked).or_else(first)
    }
}

pub(super) fn inside(path: &Path, root: &Path) -> bool {
    resolve_folder(path).starts_with(resolve_folder(root))
}
