use crate::marks::Marks;
use notebook::{Index, Listed, Note, Scope};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrivals {
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub others: Vec<PathBuf>,
}

type Shared = Vec<Arc<Note>>;

#[derive(Clone, Debug, PartialEq)]
enum State {
    Listed(Option<SystemTime>),
    Read(Shared),
    Gone,
}

impl State {
    fn shown(&self) -> Option<&Self> {
        (*self != State::Gone).then_some(self)
    }
}

#[derive(Clone, Debug)]
pub struct LiveIndex {
    scope: Scope,
    files: BTreeMap<PathBuf, (u64, State)>,
    folders: Marks,
    others: Marks,
    gen_seq: u64,
    scan_floor: u64,
    listed: bool,
    ready: bool,
}

impl LiveIndex {
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            files: BTreeMap::new(),
            folders: Marks::default(),
            others: Marks::default(),
            gen_seq: 0,
            scan_floor: 0,
            listed: false,
            ready: false,
        }
    }

    pub fn root(&self) -> &Path {
        self.scope.root()
    }

    fn holds_folder(&self, dir: &Path) -> bool {
        matches!(self.scope, Scope::Folder(_)) && self.scope.holds(dir) && dir != self.root()
    }

    pub fn next_gen(&mut self) -> u64 {
        self.gen_seq += 1;
        self.gen_seq
    }

    fn floor(&self, path: &Path) -> u64 {
        let at = self.files.get(path).map_or(0, |(g, _)| *g);
        at.max(self.scan_floor)
    }

    fn set(&mut self, path: PathBuf, op_gen: u64, next: State) -> bool {
        if let Some((at, state)) = self.files.get_mut(&path)
            && *state == next
        {
            *at = op_gen;
            return false;
        }
        let before = self.files.get(&path).and_then(|(_, s)| s.shown());
        let changed = before != next.shown();
        self.files.insert(path, (op_gen, next));
        changed
    }

    pub fn upsert(&mut self, path: PathBuf, entries: Vec<Note>) -> bool {
        self.upsert_read(path, entries, None)
    }

    pub fn upsert_read(
        &mut self,
        path: PathBuf,
        mut entries: Vec<Note>,
        read_at: Option<SystemTime>,
    ) -> bool {
        let known = match self.files.get(&path).map(|(_, s)| s) {
            Some(State::Read(notes)) => notes.first().and_then(|n| n.modified),
            Some(State::Listed(at)) => *at,
            Some(State::Gone) | None => None,
        };
        let modified = read_at.max(known);
        entries.iter_mut().for_each(|n| n.modified = modified);
        let g = self.next_gen();
        self.apply_changes(g, vec![(path, entries)], Vec::new())
    }

    pub fn remove(&mut self, path: PathBuf) -> bool {
        let g = self.next_gen();
        self.apply_changes(g, Vec::new(), vec![path])
    }

    pub fn apply_changes(
        &mut self,
        op_gen: u64,
        parsed: Vec<(PathBuf, Vec<Note>)>,
        removed: Vec<PathBuf>,
    ) -> bool {
        let updates = (parsed.into_iter())
            .map(|(p, v)| (p, State::Read(v.into_iter().map(Arc::new).collect())))
            .chain(removed.into_iter().map(|p| (p, State::Gone)));
        let mut changed = false;
        for (path, next) in updates {
            if self.floor(&path) <= op_gen {
                changed |= self.set(path, op_gen, next);
            }
        }
        changed
    }

    pub fn list(&mut self, op_gen: u64, listed: &[Listed]) -> bool {
        let mut changed = !std::mem::replace(&mut self.listed, true);
        for note in listed {
            let read = matches!(self.files.get(&note.path), Some((_, State::Read(_))));
            if self.floor(&note.path) <= op_gen && !read {
                changed |= self.set(note.path.clone(), op_gen, State::Listed(note.modified));
            }
        }
        changed
    }

    pub fn add_folder(&mut self, dir: PathBuf) -> bool {
        if !self.holds_folder(&dir) {
            return false;
        }
        let g = self.next_gen();
        let mut changed = false;
        let mut cur = dir.as_path();
        while self.holds_folder(cur) {
            changed |= self.folders.mark(cur.to_path_buf(), g, true);
            let Some(parent) = cur.parent() else { break };
            cur = parent;
        }
        changed
    }

    pub fn mark_other(&mut self, path: PathBuf, on: bool) -> bool {
        if !self.scope.holds(&path) {
            return false;
        }
        let g = self.next_gen();
        self.others.mark(path, g, on)
    }

    pub fn moved(&mut self, from: &Path, to: &Path) -> (bool, Arrivals, Vec<PathBuf>) {
        let g = self.next_gen();
        let mut out = Arrivals::default();
        let (moved_files, reread) = self.remap_files(from, to, g, &mut out);
        let dirs = self.folders.remap(from, to, g);
        let others = self.others.remap(from, to, g);
        let changed = moved_files || !dirs.is_empty() || !others.is_empty();
        for next in dirs {
            match self.scope.holds(&next) {
                true if self.holds_folder(&next) => _ = self.folders.mark(next, g, true),
                true => {}
                false => out.folders.push(next),
            }
        }
        for next in others {
            match self.scope.holds(&next) {
                true => _ = self.others.mark(next, g, true),
                false => out.others.push(next),
            }
        }
        (changed, out, reread)
    }

    fn remap_files(
        &mut self,
        from: &Path,
        to: &Path,
        g: u64,
        out: &mut Arrivals,
    ) -> (bool, Vec<PathBuf>) {
        let moved: Vec<(PathBuf, PathBuf, Option<Shared>)> = (self.files.iter())
            .filter_map(|(p, (_, state))| {
                let next = notebook::remap_path(p, from, to)?;
                let notes = match state {
                    State::Read(notes) => Some(moved_notes(notes, p, &next)),
                    State::Listed(_) => None,
                    State::Gone => return None,
                };
                Some((p.clone(), next, notes))
            })
            .collect();
        let mut reread = Vec::new();
        for (old, next, notes) in &moved {
            self.files.insert(old.clone(), (g, State::Gone));
            match (self.scope.holds(next), notes) {
                (true, Some(notes)) => {
                    _ = self
                        .files
                        .insert(next.clone(), (g, State::Read(notes.clone())))
                }
                (true, None) => reread.push(next.clone()),
                (false, _) => out.files.push(next.clone()),
            }
        }
        (!moved.is_empty(), reread)
    }

    pub fn remove_under(&mut self, path: &Path) -> bool {
        let g = self.next_gen();
        let there: Vec<PathBuf> = (self.files.iter())
            .filter(|(p, (_, state))| state.shown().is_some() && p.starts_with(path))
            .map(|(p, _)| p.clone())
            .collect();
        let mut changed = !there.is_empty();
        for p in there {
            self.files.insert(p, (g, State::Gone));
        }
        changed |= self.folders.remove_under(path, g);
        changed | self.others.remove_under(path, g)
    }

    pub fn set_folders(&mut self, op_gen: u64, folders: Vec<PathBuf>) -> bool {
        self.folders.set_seen(op_gen, self.scan_floor, folders)
    }

    pub fn set_others(&mut self, op_gen: u64, others: Vec<PathBuf>) -> bool {
        self.others.set_seen(op_gen, self.scan_floor, others)
    }

    pub fn finish_scan(&mut self, scan_gen: u64, seen: &HashSet<PathBuf>) -> bool {
        let mut changed = false;
        self.scan_floor = self.scan_floor.max(scan_gen);
        self.files.retain(|p, (g, state)| {
            let keep = *g > scan_gen || matches!(state, State::Read(_)) && seen.contains(p);
            changed |= !keep && state.shown().is_some();
            keep
        });
        if !self.ready {
            self.ready = true;
            changed = true;
        }
        changed
    }

    pub fn snapshot(&self) -> Arc<Index> {
        let (mut notes, mut unread) = (Vec::new(), Vec::new());
        for (path, (_, state)) in &self.files {
            match state {
                State::Read(read) => notes.extend(read.iter().cloned()),
                State::Listed(modified) => unread.push(Listed {
                    path: path.clone(),
                    modified: *modified,
                }),
                State::Gone => {}
            }
        }
        let folders = self.folders.on().cloned().collect();
        let others = self.others.on().cloned().collect();
        let index = Index::from_shared(self.root().to_path_buf(), notes, self.ready)
            .with_unread(self.listed, unread);
        Arc::new(index.with_folders(folders).with_others(others))
    }
}

fn moved_notes(notes: &[Arc<Note>], from: &Path, to: &Path) -> Shared {
    let moved = |n: &Arc<Note>| {
        let mut n = Note::clone(n);
        n.links = n.links.iter().map(|l| l.moved(from, to)).collect();
        n.path = to.to_path_buf();
        if !n.heading && !n.titled {
            n.title = notebook::stem(to);
        }
        Arc::new(n)
    };
    notes.iter().map(moved).collect()
}
