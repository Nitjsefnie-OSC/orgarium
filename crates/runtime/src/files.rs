use crate::io::{compare_and_write, hash_bytes, rename_with_retry};
use crate::path::CanonicalPath;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub fn rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
    check_free(from, to)?;
    rename_with_retry(from, to)
}

pub fn move_free(from: &Path, dir: &Path) -> io::Result<PathBuf> {
    let (stem, ext) = crate::copy::stem_and_ext(from);
    let (to, ()) = first_free(dir, &stem, &ext, |path, _| rename_no_overwrite(from, path))?;
    Ok(to)
}

pub fn check_free(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() && !notebook::same_name(from, to) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            notebook::taken(to),
        ));
    }
    Ok(())
}

pub fn create_named_note(dir: &Path, raw: &str) -> Result<(PathBuf, String), String> {
    let path = notebook::renamed_path(&dir.join("_"), raw, true)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let title = notebook::stem(&path);
    let content = notebook::new_note_content(&title);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => notebook::taken(&path),
            _ => e.to_string(),
        })?;
    file.write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| e.to_string())?;
    Ok((path, content))
}

pub fn create_untitled_note(dir: &Path) -> io::Result<(PathBuf, String)> {
    first_free(dir, "Untitled", ".org", |path, stem| {
        let content = notebook::new_note_content(stem);
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(content)
    })
}

/// Makes the folder, refusing one there already, and leaves none it made when `then` fails.
pub fn make_folder<T>(folder: &Path, then: impl FnOnce() -> io::Result<T>) -> Result<T, Refusal> {
    let parent = folder.parent().unwrap_or(folder);
    let missing = parent.ancestors().take_while(|a| !a.exists()).last();
    let made = missing.unwrap_or(folder).to_path_buf();
    fs::create_dir_all(parent).map_err(|e| Refusal::Folder(e.to_string()))?;
    fs::create_dir(folder).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => Refusal::Folder(notebook::taken(folder)),
        _ => Refusal::Folder(e.to_string()),
    })?;
    then().map_err(|e| {
        let made = folder.ancestors().take_while(|a| a.starts_with(&made));
        for dir in made {
            let _ = fs::remove_dir(dir);
        }
        Refusal::Then(e.to_string())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Folder(String),
    Then(String),
}

impl From<&str> for Refusal {
    fn from(why: &str) -> Self {
        Refusal::Then(why.to_owned())
    }
}

pub fn create_folder(dir: &Path) -> io::Result<PathBuf> {
    let (path, ()) = first_free(dir, "Untitled folder", "", |path, _| fs::create_dir(path))?;
    Ok(path)
}

pub(crate) fn first_free<T>(
    dir: &Path,
    stem: &str,
    ext: &str,
    mut create: impl FnMut(&Path, &str) -> io::Result<T>,
) -> io::Result<(PathBuf, T)> {
    for n in 1.. {
        let label = match n {
            1 => stem.to_owned(),
            n => format!("{stem} {n}"),
        };
        let path = dir.join(format!("{label}{ext}"));
        match create(&path, &label) {
            Ok(made) => return Ok((path, made)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name comes before the numbers run out")
}

pub fn to_trash(path: &Path, bin: Option<&Path>) -> Result<(), String> {
    match bin {
        Some(bin) => fs::rename(path, bin.join(name(path))).map_err(|e| e.to_string()),
        None => trash::delete(path).map_err(|e| e.to_string()),
    }
}

pub fn rewrite_closed_title(path: &Path, new_title: &str) -> io::Result<Option<String>> {
    let src = fs::read_to_string(path)?;
    let edits = notebook::set_title_edits(&src, new_title);
    if edits.is_empty() {
        return Ok(None);
    }
    let hash = hash_bytes(src.as_bytes());
    let updated = notebook::apply_edits(&src, &edits);
    let canon = CanonicalPath::resolve(path)?;
    match compare_and_write(&canon, Some(hash), &updated)? {
        Ok(_) => Ok(Some(updated)),
        Err(_) => Err(io::Error::other("file changed on disk while renaming")),
    }
}

pub fn rewrite_closed_links(
    notes: Vec<(PathBuf, PathBuf)>,
    from: &Path,
    to: &Path,
    home: Option<&Path>,
) -> Vec<(PathBuf, String)> {
    let mut rewritten = Vec::new();
    for (old_path, new_path) in notes {
        let Ok(src) = fs::read_to_string(&new_path) else {
            continue;
        };
        let edits = notebook::rewrite_links_edits(&src, &old_path, from, to, home);
        if edits.is_empty() {
            continue;
        }
        let hash = hash_bytes(src.as_bytes());
        let updated = notebook::apply_edits(&src, &edits);
        let canon = CanonicalPath::from_resolved(new_path.clone());
        if matches!(compare_and_write(&canon, Some(hash), &updated), Ok(Ok(_))) {
            rewritten.push((new_path, updated));
        }
    }
    rewritten
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
