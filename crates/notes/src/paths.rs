use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};

pub fn home_dir() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    (!home.is_empty()).then(|| PathBuf::from(home))
}

fn after_home(written: &str) -> Option<&str> {
    let rest = written.strip_prefix('~')?;
    match rest.strip_prefix(['/', MAIN_SEPARATOR]) {
        Some(rest) => Some(rest.trim_start_matches(['/', MAIN_SEPARATOR])),
        None => rest.is_empty().then_some(rest),
    }
}

pub fn expand_home(written: &str, home: Option<&Path>) -> Option<PathBuf> {
    Some(home?.join(after_home(written)?))
}

pub fn tilde(path: &Path, home: Option<&Path>, sep: char) -> Option<String> {
    let rest = path.strip_prefix(home?).ok()?;
    let parts: Vec<_> = rest.iter().map(|p| p.to_string_lossy()).collect();
    Some(match parts.is_empty() {
        true => "~".to_owned(),
        false => format!("~{sep}{}", parts.join(&sep.to_string())),
    })
}

pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => _ = out.pop(),
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    out.extend(std::iter::repeat_n("..", b.len() - common));
    out.extend(&p[common..]);
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style {
    Home,
    Absolute,
    Relative,
}

pub(crate) fn resolve_file(file: &str, note: &Path, home: Option<&Path>) -> (Style, PathBuf) {
    if let Some(rest) = after_home(file) {
        let path = home.map_or_else(|| PathBuf::from(file), |h| h.join(rest));
        return (Style::Home, normalize(&path));
    }
    let path = Path::new(file);
    if path.is_absolute() {
        return (Style::Absolute, normalize(path));
    }
    let base = note.parent().unwrap_or(Path::new("."));
    (Style::Relative, normalize(&base.join(path)))
}
