use crate::{Config, Look, Query, Sources};
use notebook::Index;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Home,
    Inbox,
    Notebook(PathBuf),
    View(String),
}

#[derive(Clone, Debug)]
pub struct Tab {
    key: Key,
    user: Option<crate::Tab>,
}

#[derive(Clone, Copy)]
pub struct Note<'a> {
    pub path: &'a Path,
    pub notebook: Option<&'a Path>,
    pub indexed: Option<&'a notebook::Note>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub root: PathBuf,
    pub folders: Vec<PathBuf>,
    pub notebooks: Vec<PathBuf>,
    pub filter: Option<String>,
    pub inbox: PathBuf,
    /// A notebook shows a tree of its folders; a view lists its notes.
    pub tree: bool,
}

/// Where a tab puts its new notes and what is dropped on it, the notebook that folder is
/// in, and the tab that then shows them: itself when it lists that folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    pub dir: PathBuf,
    pub root: PathBuf,
    pub tab: Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name<'a> {
    Home,
    Text(String),
    Notebook(&'a Path),
}

impl Tab {
    pub const HOME: Tab = Tab {
        key: Key::Home,
        user: None,
    };

    fn notebook(root: PathBuf) -> Tab {
        let user = crate::Tab::Notebook {
            root: root.clone(),
            look: Look::default(),
        };
        Tab {
            key: Key::Notebook(root),
            user: Some(user),
        }
    }

    /// The built-in view of the Inbox folder, which is its own inbox.
    pub fn inbox(folder: Option<PathBuf>) -> Tab {
        let user = crate::Tab::View {
            id: "inbox".to_owned(),
            query: Query {
                sources: Sources::Folders(folder.iter().cloned().collect()),
                filter: None,
            },
            inbox: folder,
            look: Look {
                name: Some("Inbox".to_owned()),
                theme: Some("warm".to_owned()),
            },
        };
        Tab {
            key: Key::Inbox,
            user: Some(user),
        }
    }

    pub fn of_config(tab: crate::Tab) -> Tab {
        let key = match &tab {
            crate::Tab::Notebook { root, .. } => Key::Notebook(root.clone()),
            crate::Tab::View { id, .. } => Key::View(id.clone()),
        };
        Tab {
            key,
            user: Some(tab),
        }
    }

    pub fn key(&self) -> &Key {
        &self.key
    }

    pub fn root(&self) -> Option<&Path> {
        self.key.root()
    }

    pub fn user(&self) -> Option<&crate::Tab> {
        self.user.as_ref()
    }

    pub fn shows(&self, note: Note, spine: &[Tab]) -> bool {
        let (Some(tab), Some(notebook)) = (&self.user, note.notebook) else {
            return false;
        };
        match tab {
            crate::Tab::Notebook { root, .. } => root == notebook,
            crate::Tab::View { query, .. } => {
                let mut folders = read(&query.sources, spine).into_iter();
                folders.any(|f| note.path.starts_with(f)) && keeps(&query.filter, note.indexed)
            }
        }
    }

    pub fn own_inbox(&self) -> Option<&Path> {
        self.user.as_ref().and_then(crate::Tab::own_inbox)
    }

    pub fn inbox_in(&self, spine: &[Tab]) -> Option<PathBuf> {
        let inbox = || spine.iter().find(|t| t.key == Key::Inbox)?.own_inbox();
        self.own_inbox().or_else(inbox).map(Path::to_path_buf)
    }

    pub fn put(&self, spine: &[Tab]) -> Option<Put> {
        let dir = self.inbox_in(spine)?;
        let root = notebook_of(&dir, spine)?.to_path_buf();
        let note = Note {
            path: &dir,
            notebook: Some(&root),
            indexed: None,
        };
        let tab = match self.shows(note, spine) {
            true => self.key.clone(),
            false => lit(note, None, spine).key,
        };
        Some(Put { dir, root, tab })
    }

    pub fn reach(&self, spine: &[Tab]) -> Option<Reach> {
        let inbox = self.inbox_in(spine)?;
        let (root, folders, filter, tree) = match self.user.as_ref()? {
            crate::Tab::Notebook { root, .. } => (root.clone(), vec![root.clone()], None, true),
            crate::Tab::View { query, .. } => {
                let root = notebook_of(&inbox, spine)?.to_path_buf();
                let folders = read(&query.sources, spine)
                    .into_iter()
                    .map(Path::to_path_buf);
                (root, folders.collect(), query.filter.clone(), false)
            }
        };
        let mut notebooks: Vec<PathBuf> = Vec::new();
        for folder in &folders {
            let root = notebook_of(folder, spine).unwrap_or(&root).to_path_buf();
            if !notebooks.contains(&root) {
                notebooks.push(root);
            }
        }
        (!folders.is_empty()).then_some(Reach {
            root,
            folders,
            notebooks,
            filter,
            inbox,
            tree,
        })
    }

    pub fn name(&self) -> Name<'_> {
        let Some(tab) = &self.user else {
            return Name::Home;
        };
        match (&tab.look().name, tab) {
            (Some(name), _) => Name::Text(name.clone()),
            (None, crate::Tab::Notebook { root, .. }) => Name::Notebook(root),
            (None, crate::Tab::View { id, .. }) => Name::Text(id.clone()),
        }
    }

    pub fn borrows(&self, spine: &[Tab]) -> Option<Tab> {
        let Some(crate::Tab::View { query, .. }) = &self.user else {
            return None;
        };
        let Sources::Folders(folders) = &query.sources else {
            return None;
        };
        let mut roots = folders.iter().map(|f| notebook_of(f, spine));
        let one = roots.next().flatten()?;
        roots
            .all(|r| r == Some(one))
            .then(|| find(&Key::Notebook(one.to_path_buf()), spine))
    }
}

impl Reach {
    pub fn folder(&self) -> Option<&Path> {
        match &self.folders[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    pub fn folder_of(&self, path: &Path) -> &Path {
        let folder = self.folders.iter().find(|f| path.starts_with(f));
        folder.unwrap_or(&self.root)
    }

    pub fn shows(&self, path: &Path, indexed: Option<&notebook::Note>) -> bool {
        self.folders.iter().any(|f| path.starts_with(f)) && keeps(&self.filter, indexed)
    }

    pub fn notes<'a>(&'a self, index: &'a Index) -> impl Iterator<Item = &'a notebook::Note> {
        let reads = self.notebooks.iter().any(|r| r == index.root());
        let notes = if reads { index.notes() } else { &[] };
        notes
            .iter()
            .filter(|n| !n.heading && self.shows(&n.path, Some(n)))
    }
}

pub fn matches(filter: &str, title: &str, path: &Path, tags: &[String]) -> bool {
    let title = title.to_lowercase();
    let file = path.file_name().unwrap_or_default();
    let file = file.to_string_lossy().to_lowercase();
    filter.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        match word.strip_prefix('#') {
            Some(tag) => tags.iter().any(|t| t.to_lowercase().starts_with(tag)),
            None => title.contains(&word) || file.contains(&word),
        }
    })
}

fn keeps(filter: &Option<String>, indexed: Option<&notebook::Note>) -> bool {
    match filter {
        None => true,
        Some(filter) => indexed.is_some_and(|n| matches(filter, &n.title, &n.path, &n.tags)),
    }
}

fn read<'a>(sources: &'a Sources, spine: &'a [Tab]) -> Vec<&'a Path> {
    match sources {
        Sources::Folders(folders) => folders
            .iter()
            .filter(|f| notebook_of(f, spine).is_some())
            .map(PathBuf::as_path)
            .collect(),
        Sources::All => spine.iter().filter_map(Tab::root).collect(),
    }
}

impl Key {
    pub fn root(&self) -> Option<&Path> {
        match self {
            Key::Notebook(root) => Some(root),
            Key::Home | Key::Inbox | Key::View(_) => None,
        }
    }
}

pub fn lit(note: Note, from: Option<&Tab>, spine: &[Tab]) -> Tab {
    from.into_iter()
        .chain(spine)
        .find(|t| t.shows(note, spine))
        .cloned()
        .or_else(|| note.notebook.map(|n| Tab::notebook(n.to_path_buf())))
        .unwrap_or(Tab::HOME)
}

fn notebook_of<'a>(folder: &Path, spine: &'a [Tab]) -> Option<&'a Path> {
    let mut roots = spine.iter().filter_map(Tab::root);
    roots.find(|root| folder.starts_with(root))
}

pub fn find(key: &Key, spine: &[Tab]) -> Tab {
    let on_spine = spine.iter().find(|t| t.key == *key).cloned();
    on_spine.unwrap_or_else(|| match key.root() {
        Some(root) => Tab::notebook(root.to_path_buf()),
        None => Tab::HOME,
    })
}

/// Home, the Inbox, and the user's tabs in order: each notebook, and each view its drawer
/// can list.
pub fn spine(config: &Config) -> Vec<Tab> {
    let tabs: Vec<_> = config.tabs.iter().cloned().map(Tab::of_config).collect();
    let inbox = Tab::inbox(config.inbox_folder());
    let notebooks = tabs.iter().filter(|t| t.root().is_some()).cloned();
    let base: Vec<_> = std::iter::once(inbox.clone()).chain(notebooks).collect();
    let lists = |t: &Tab| t.root().is_some() || t.reach(&base).is_some();
    let shown = tabs.into_iter().filter(lists);
    [Tab::HOME, inbox].into_iter().chain(shown).collect()
}
