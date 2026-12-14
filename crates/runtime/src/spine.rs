use crate::{Config, Look, Query, Sources};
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub root: PathBuf,
    pub folder: PathBuf,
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
            crate::Tab::View { query, .. } if query.filter.is_some() => false,
            crate::Tab::View { query, .. } => match &query.sources {
                Sources::Folders(folders) => folders.iter().any(|f| note.path.starts_with(f)),
                Sources::All => spine.iter().any(|t| t.root() == Some(notebook)),
            },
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
        };
        let tab = match self.shows(note, spine) {
            true => self.key.clone(),
            false => lit(note, None, spine).key,
        };
        Some(Put { dir, root, tab })
    }

    /// What a tab's drawer and page can show: a notebook's tree, or the list of a view
    /// over one folder with no filter.
    pub fn reach(&self, spine: &[Tab]) -> Option<Reach> {
        let (root, folder, tree) = match self.user.as_ref()? {
            crate::Tab::Notebook { root, .. } => (root.as_path(), root, true),
            crate::Tab::View { query, .. } => match (&query.sources, &query.filter) {
                (Sources::Folders(one), None) if one.len() == 1 => {
                    (notebook_of(&one[0], spine)?, &one[0], false)
                }
                _ => return None,
            },
        };
        Some(Reach {
            root: root.to_path_buf(),
            folder: folder.clone(),
            inbox: self.inbox_in(spine)?,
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
