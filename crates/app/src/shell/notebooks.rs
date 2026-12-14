use super::registry::{config_file, set_config};
use gpui::{App, Task};
use runtime::{Config, ConfigFile, Query, Sources, Tab};
use std::path::{Path, PathBuf};

pub fn read_config() -> Option<Config> {
    read_config_in(ConfigFile::user())
}

pub(super) fn read_config_in(file: Option<ConfigFile>) -> Option<Config> {
    let file = file.filter(|f| f.path.exists())?;
    let config = match file.load() {
        Ok(config) => config,
        Err(e) => {
            crate::report(e);
            return None;
        }
    };
    for problem in &config.problems {
        crate::report(format!("config.toml: {problem}"));
    }
    let roots: Vec<PathBuf> = config.notebooks().map(Path::to_path_buf).collect();
    let listed = config.listed_notebooks.into_iter();
    let real = |folder: PathBuf| under_real_root(folder, &roots);
    Some(Config {
        tabs: (config.tabs.into_iter())
            .filter_map(|tab| checked(tab, &real))
            .collect(),
        inbox: config.inbox.map(real),
        listed_notebooks: listed
            .map(|p| runtime::canonicalize(&p).unwrap_or(p))
            .collect(),
        problems: Vec::new(),
        ..config
    })
}

fn checked(tab: Tab, real: &impl Fn(PathBuf) -> PathBuf) -> Option<Tab> {
    if let Some(theme) = &tab.look().theme
        && note_page::theme::named(theme).is_none()
    {
        crate::report(format!(
            "config.toml: {}: theme {theme:?} is not one of {}",
            label(&tab),
            note_page::theme::names().join(", ")
        ));
    }
    resolved(tab, real)
}

fn label(tab: &Tab) -> String {
    match (tab, &tab.look().name) {
        (Tab::Notebook { root, .. }, _) => root.display().to_string(),
        (Tab::View { id, .. }, name) => name.clone().unwrap_or_else(|| id.clone()),
    }
}

fn resolved(tab: Tab, real: &impl Fn(PathBuf) -> PathBuf) -> Option<Tab> {
    Some(match tab {
        Tab::Notebook { root, look } => Tab::Notebook {
            root: runtime::canonicalize(&root).ok()?,
            look,
        },
        Tab::View {
            id,
            query,
            inbox,
            look,
        } => Tab::View {
            id,
            query: Query {
                sources: match query.sources {
                    Sources::Folders(f) => Sources::Folders(f.into_iter().map(real).collect()),
                    Sources::All => Sources::All,
                },
                ..query
            },
            inbox: inbox.map(real),
            look,
        },
    })
}

/// The folder under its notebook's real root; the folder itself may not be there yet.
fn under_real_root(folder: PathBuf, roots: &[PathBuf]) -> PathBuf {
    let under = roots
        .iter()
        .find_map(|r| Some((r, folder.strip_prefix(r).ok()?)));
    match under {
        Some((root, rest)) => runtime::canonicalize(root).map_or(folder.clone(), |r| r.join(rest)),
        None => folder,
    }
}

pub(super) fn list_folder(folder: PathBuf, cx: &mut App) -> Task<Result<PathBuf, String>> {
    let file = config_file(cx);
    let added = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        file.add_notebook(&folder).map_err(|e| e.to_string())?;
        let root = runtime::canonicalize(&folder).map_err(|e| e.to_string())?;
        Ok::<(PathBuf, Option<Config>), String>((root, read_config_in(Some(file))))
    });
    cx.spawn(async move |cx| {
        let (root, config) = added.await?;
        cx.update(|cx| reread(config, cx));
        Ok(root)
    })
}

pub(super) fn unlist(root: PathBuf, cx: &mut App) -> Task<Result<(), String>> {
    edit_config(cx, move |file| file.remove_notebook(&root).map(drop))
}

fn edit_config(
    cx: &mut App,
    edit: impl FnOnce(&runtime::ConfigFile) -> std::io::Result<()> + Send + 'static,
) -> Task<Result<(), String>> {
    let file = config_file(cx);
    let edited = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        edit(&file).map_err(|e| e.to_string())?;
        Ok::<_, String>(read_config_in(Some(file)))
    });
    cx.spawn(async move |cx| {
        let config = edited.await?;
        cx.update(|cx| reread(config, cx));
        Ok(())
    })
}

fn reread(config: Option<Config>, cx: &mut App) {
    if let Some(config) = config {
        super::ui_state::prune(&config, cx);
        set_config(config, cx);
    }
}
