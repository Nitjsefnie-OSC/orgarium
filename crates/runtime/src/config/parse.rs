use super::ConfigFile;
use super::model::{Config, Look, Problem, Query, Sources, Tab};
use super::nest::{left_out, resolve_folder};
use serde::Deserialize;
use serde::de::IntoDeserializer;
use std::io;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

pub(super) struct Loaded {
    pub config: Config,
    pub at: Vec<usize>,
}

#[derive(Deserialize)]
struct Top {
    new_notebooks: Option<String>,
    inbox: Option<String>,
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a tab is a notebook (notebook, name, theme) or a view (id, folders, filter, inbox, name, theme)"
)]
enum RawTab {
    Notebook(RawNotebook),
    View(RawView),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNotebook {
    notebook: String,
    name: Option<String>,
    theme: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawView {
    id: Option<String>,
    folders: Option<Vec<String>>,
    filter: Option<String>,
    inbox: Option<String>,
    name: Option<String>,
    theme: Option<String>,
}

type Root = (PathBuf, PathBuf);

impl ConfigFile {
    pub(super) fn parse(&self, doc: &DocumentMut) -> io::Result<Loaded> {
        let top: Top = toml_edit::de::from_document(doc.clone()).map_err(|e| self.invalid(e))?;
        let path = |key: &str, written: Option<String>| match written {
            Some(w) if w.is_empty() => Err(self.invalid(format!("{key} is an empty path"))),
            w => Ok(w.map(|w| self.expand(&w))),
        };
        let new_notebooks = path("new_notebooks", top.new_notebooks)?;
        let inbox = path("inbox", top.inbox)?;
        let (listed_notebooks, listed_views) = self.listed(doc);
        let entries = self.decode(doc)?;
        let (roots, mut out) = self.nesting(&entries);
        let inbox = inbox.map(|w| locate(&w, &roots).ok_or(w));
        if let Some(Err(outside)) = &inbox {
            out.push((usize::MAX, Problem::Inbox(outside.clone())));
        }
        let (mut tabs, mut at) = (Vec::new(), Vec::new());
        for (i, entry) in entries.into_iter().enumerate() {
            if out.iter().any(|(j, _)| *j == i) {
                continue;
            }
            let tab = entry.and_then(|raw| self.resolve(raw, &roots));
            match tab.and_then(|tab| unique(tab, &tabs, &at)) {
                Ok(tab) => {
                    tabs.push(tab);
                    at.push(i);
                }
                Err(why) => out.push((i, Problem::Tab { n: i + 1, why })),
            }
        }
        out.sort_by_key(|(i, _)| *i);
        let config = Config {
            new_notebooks,
            inbox: inbox.and_then(Result::ok),
            tabs,
            listed_notebooks,
            listed_views,
            problems: out.into_iter().map(|(_, p)| p).collect(),
        };
        Ok(Loaded { config, at })
    }

    /// What the file names, problems and all, so what the app keeps for a tab outlasts a
    /// mistake in its entry.
    fn listed(&self, doc: &DocumentMut) -> (Vec<PathBuf>, Vec<String>) {
        let Some(Item::ArrayOfTables(list)) = doc.get("tab") else {
            return Default::default();
        };
        let written = |key: &'static str| {
            let each = list.iter().filter_map(move |t| t.get(key)?.as_str());
            each.filter(|w| !w.is_empty())
        };
        let notebooks = written("notebook").map(|w| self.expand(w)).collect();
        let views = list.iter().filter(|t| !t.contains_key("notebook"));
        let ids = views.filter_map(|t| Some(t.get("id")?.as_str()?.to_owned()));
        (notebooks, ids.collect())
    }

    fn decode(&self, doc: &DocumentMut) -> io::Result<Vec<Result<RawTab, String>>> {
        let list = match doc.get("tab") {
            None => return Ok(Vec::new()),
            Some(Item::ArrayOfTables(list)) => list,
            Some(_) => return Err(self.invalid("tab: write each tab as a [[tab]] table")),
        };
        let decode = |t: &toml_edit::Table| {
            let value = Value::InlineTable(t.clone().into_inline_table());
            let raw = RawTab::deserialize(value.into_deserializer());
            raw.map_err(|e| e.message().to_owned())
                .and_then(no_empty_path)
        };
        Ok(list.iter().map(decode).collect())
    }

    fn nesting(&self, entries: &[Result<RawTab, String>]) -> (Vec<Root>, Vec<(usize, Problem)>) {
        let notebooks: Vec<_> = (entries.iter().enumerate())
            .filter_map(|(i, e)| match e {
                Ok(RawTab::Notebook(n)) => Some((i, self.expand(&n.notebook))),
                _ => None,
            })
            .collect();
        let folders: Vec<_> = notebooks.iter().map(|n| n.1.clone()).collect();
        let out: Vec<_> = left_out(&folders)
            .into_iter()
            .map(|(k, pair)| (notebooks[k].0, Problem::Nested(pair)))
            .collect();
        let roots = (notebooks.into_iter())
            .filter(|(i, _)| !out.iter().any(|(j, _)| j == i))
            .map(|(_, root)| {
                let real = resolve_folder(&root);
                (root, real)
            })
            .collect();
        (roots, out)
    }

    fn resolve(&self, raw: RawTab, roots: &[Root]) -> Result<Tab, String> {
        let resolve = |written: &String| {
            locate(&self.expand(written), roots)
                .ok_or_else(|| format!("{written:?} is not inside any notebook"))
        };
        let view = match raw {
            RawTab::Notebook(n) => {
                let look = Look {
                    name: n.name,
                    theme: n.theme,
                };
                let root = self.expand(&n.notebook);
                return Ok(Tab::Notebook { root, look });
            }
            RawTab::View(view) => view,
        };
        let id = match view.id {
            None => return Err("a view needs an id".into()),
            Some(id) if !is_id(&id) => {
                return Err(format!(
                    "id {id:?} is not lowercase letters, digits, and dashes"
                ));
            }
            Some(id) => id,
        };
        let sources = match (view.folders, &view.filter) {
            (Some(list), _) if !list.is_empty() => {
                Sources::Folders(list.iter().map(resolve).collect::<Result<_, _>>()?)
            }
            (None, Some(_)) => Sources::All,
            _ => return Err("a view needs folders or filter".into()),
        };
        let inbox = view.inbox.as_ref().map(resolve).transpose()?;
        let query = Query {
            sources,
            filter: view.filter,
        };
        let look = Look {
            name: view.name,
            theme: view.theme,
        };
        Ok(Tab::View {
            id,
            query,
            inbox,
            look,
        })
    }
}

fn is_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !id.is_empty() && id.chars().all(allowed)
}

fn unique(tab: Tab, tabs: &[Tab], at: &[usize]) -> Result<Tab, String> {
    let taken = (tab.id()).and_then(|id| tabs.iter().position(|t| t.id() == Some(id)));
    match taken {
        Some(k) => Err(format!(
            "id {:?} is taken by tab {}",
            tab.id().unwrap_or_default(),
            at[k] + 1
        )),
        None => Ok(tab),
    }
}

fn no_empty_path(raw: RawTab) -> Result<RawTab, String> {
    let empty = match &raw {
        RawTab::Notebook(n) => n.notebook.is_empty().then_some("notebook"),
        RawTab::View(v) if v.folders.iter().flatten().any(String::is_empty) => Some("folders"),
        RawTab::View(v) => v
            .inbox
            .as_ref()
            .is_some_and(String::is_empty)
            .then_some("inbox"),
    };
    match empty {
        Some(key) => Err(format!("{key} names an empty path")),
        None => Ok(raw),
    }
}

/// The folder under its notebook's root as written, so a path through a link reads the same.
fn locate(folder: &Path, roots: &[Root]) -> Option<PathBuf> {
    let resolved = resolve_folder(folder);
    roots
        .iter()
        .find_map(|(root, real)| Some(root.join(resolved.strip_prefix(real).ok()?)))
}
