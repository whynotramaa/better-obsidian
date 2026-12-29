use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};

use crate::lang::{tr, trf, trn};
use crate::sync;
use crate::lock::{self, Pass, Secret};
use crate::md;
use crate::note::{self, Hit, Index, Note, dir, join, stem};

pub enum Cmd {
    Open(PathBuf),
    Save { path: Arc<str>, text: String, base: Arc<str> },
    Create { path: String, text: String, open: bool },
    Append { path: String, line: String, seed: String },
    Sync { folder: Option<PathBuf> },
    Resolve { path: String, folder: Option<PathBuf>, pick: sync::Pick },
    Bytes { path: String, bytes: Vec<u8> },
    Import { from: PathBuf, to: String },
    Add(Vec<(String, Vec<u8>)>),
    Mkdir(String),
    Move { from: String, to: String },
    Merge { from: String, into: String },
    Trash(String),
    TrashList,
    EmptyTrash,
    Untrash(PathBuf),
    Versions(Arc<str>),
    Unlock { path: Arc<str>, pass: Pass },
    Protect { path: Arc<str>, pass: Pass },
    Seal { path: Arc<str>, text: String, secret: Arc<Secret>, plain: bool },
    Head { path: Arc<str>, old: String, new: String },
    Tag { old: String, new: String },
    Prop { old: String, new: Option<String> },
    Retype { key: String, kind: String },
    Replace { find: String, with: String, paths: Vec<Arc<str>> },
    Touched(Vec<PathBuf>),
    Flush(Sender<()>),
}

pub struct Gone {
    pub id: PathBuf,
    pub name: String,
    pub from: String,
    pub time: i64,
}

pub struct Version {
    pub time: i64,
    pub file: PathBuf,
}

pub enum Event {
    Index(Arc<Index>),
    Opened(PathBuf),
    Synced(Result<sync::Report, String>),
    Resolved(Vec<sync::Clash>),
    Saved { path: Arc<str>, text: Arc<str> },
    Failed { path: Arc<str>, why: String },
    Lost { line: String, why: String },
    Conflict { copy: String },
    Created(String),
    Moved(Vec<(String, String)>),
    Trashed(String),
    Trash(Vec<Gone>),
    Versions(Arc<str>, Vec<Version>),
    Unlocked { path: Arc<str>, text: String, secret: Arc<Secret> },
    Refused(Arc<str>),
    Changed { path: String, text: Option<String> },
    Toast(String),
}

pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

pub fn now() -> i64 {
    ms(SystemTime::now())
}

fn ms(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    if let Some(d) = std::env::var_os("MIKE_DATA") {
        return d.into();
    }
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/mike")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map_or(home, PathBuf::from).join("mike")
    } else {
        std::env::var_os("XDG_DATA_HOME").map_or(home.join(".local/share"), PathBuf::from).join("mike")
    }
}

pub fn hash(s: &str) -> u64 {
    sum(s.as_bytes())
}

fn sum(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

pub fn write_atomic(p: &Path, b: &[u8], private: bool) -> io::Result<()> {
    let d = p.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let tmp = d.join(format!(".mike-{}-{:x}.tmp", std::process::id(), hash(&p.to_string_lossy()) ^ now() as u64));
    let r = (|| {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if private {
                f.set_permissions(fs::Permissions::from_mode(0o600))?;
            }
        }
        if !private && let Ok(m) = fs::metadata(p) {
            f.set_permissions(m.permissions())?;
        }
        f.write_all(b)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, p)?;
        #[cfg(unix)]
        fs::File::open(d)?.sync_all()?;
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

fn write_new(p: &Path, b: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(p)?;
    f.write_all(b)?;
    f.sync_all()
}

struct Vault {
    root: PathBuf,
    notes: BTreeMap<Arc<str>, Arc<Note>>,
    files: BTreeSet<Arc<str>>,
    dirs: BTreeSet<Arc<str>>,
    index: Arc<Index>,
    snaps: HashMap<Arc<str>, i64>,
    rev: u64,
    stale: BTreeSet<String>,
    wrote: HashMap<String, u64>,
    _watch: Option<notify::RecommendedWatcher>,
}

pub fn is_note(p: &str) -> bool {
    p.len() > 3 && p[p.len().saturating_sub(3)..].eq_ignore_ascii_case(".md")
}

fn read(root: &Path, rel: &str) -> io::Result<Note> {
    let p = root.join(rel);
    let m = fs::metadata(&p)?;
    let t = String::from_utf8(fs::read(&p)?).map_err(|_| io::ErrorKind::InvalidData)?;
    let mt = m.modified().map_or(0, ms);
    Ok(note::parse(rel.into(), if t.contains('\r') { t.replace("\r\n", "\n").into() } else { t.into() }, mt, m.created().map_or(mt, ms).min(mt)))
}

fn walk(root: &Path, d: &str, notes: &mut Vec<String>, files: &mut BTreeSet<Arc<str>>, dirs: &mut BTreeSet<Arc<str>>) {
    let Ok(rd) = fs::read_dir(root.join(d)) else { return };
    for e in rd.flatten() {
        let Ok(n) = e.file_name().into_string() else { continue };
        if n.starts_with('.') || n.contains('\\') {
            continue;
        }
        let Ok(ty) = e.file_type() else { continue };
        let rel = join(d, &n);
        let (mut is_dir, mut is_file) = (ty.is_dir(), ty.is_file());
        if ty.is_symlink() {
            let Ok(real) = fs::canonicalize(e.path()) else { continue };
            is_file = real.starts_with(root) && real.is_file();
            is_dir = false;
        }
        if is_dir {
            dirs.insert(rel.as_str().into());
            walk(root, &rel, notes, files, dirs);
        } else if is_file {
            if is_note(&rel) {
                notes.push(rel);
            } else {
                files.insert(rel.into());
            }
        }
    }
}

impl Vault {
    fn open(root: &Path, tx: Sender<Cmd>) -> io::Result<Self> {
        let root = fs::canonicalize(root)?;
        let (mut paths, mut files, mut dirs) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
        walk(&root, "", &mut paths, &mut files, &mut dirs);
        let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(paths.len().max(1));
        let step = paths.len().div_ceil(n).max(1);
        let notes = std::thread::scope(|s| {
            let hs: Vec<_> = paths
                .chunks(step)
                .map(|c| s.spawn(|| c.iter().filter_map(|p| read(&root, p).ok()).map(|n| (n.path.clone(), Arc::new(n))).collect::<Vec<_>>()))
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect::<BTreeMap<_, _>>()
        });
        let r2 = root.clone();
        let mut watch = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            if let Ok(e) = e
                && !matches!(e.kind, notify::EventKind::Access(_))
            {
                let v: Vec<_> = e.paths.into_iter().filter(|p| p.strip_prefix(&r2).is_ok_and(|p| !p.iter().any(|c| c.to_string_lossy().starts_with('.')))).collect();
                if !v.is_empty() {
                    let _ = tx.send(Cmd::Touched(v));
                }
            }
        })
        .ok();
        if let Some(w) = &mut watch {
            let _ = w.watch(&root, RecursiveMode::Recursive);
        }
        let mut v = Vault { root, notes, files, dirs, index: Arc::default(), snaps: HashMap::new(), rev: 0, stale: BTreeSet::new(), wrote: HashMap::new(), _watch: watch };
        v.reindex();
        Ok(v)
    }

    fn reindex(&mut self) {
        self.rev += 1;
        let x = &self.index;
        let same = x.notes.len() == self.notes.len() && x.files.iter().eq(&self.files) && x.dirs.iter().eq(&self.dirs);
        let new: Vec<_> = if same { self.notes.values().zip(&x.notes).zip(0..).filter(|((n, o), _)| !Arc::ptr_eq(n, o)).map(|((n, _), i)| (i, n.clone())).collect() } else { Vec::new() };
        let quick = if same { x.patch(&new, self.rev) } else { None };
        self.index = Arc::new(quick.unwrap_or_else(|| Index::build(self.notes.values().cloned().collect(), self.files.iter().cloned().collect(), self.dirs.iter().cloned().collect(), self.rev)));
    }

    fn safe(&self, rel: &str) -> io::Result<PathBuf> {
        let bad = || io::Error::new(io::ErrorKind::InvalidInput, tr("That name cannot be used"));
        let p = Path::new(rel);
        if rel.is_empty() || p.components().any(|c| !matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.'))) || rel.contains(['\\', '\0', '\n']) {
            return Err(bad());
        }
        let full = self.root.join(p);
        let mut up = full.as_path();
        loop {
            match fs::canonicalize(up) {
                Ok(r) if r.starts_with(&self.root) => return Ok(full),
                Ok(_) => return Err(io::Error::new(io::ErrorKind::PermissionDenied, tr("That path is outside the vault"))),
                Err(_) => up = up.parent().ok_or_else(bad)?,
            }
        }
    }

    fn load(&mut self, rel: &str) {
        if let Ok(n) = read(&self.root, rel) {
            self.notes.insert(n.path.clone(), Arc::new(n));
        }
        self.add_dirs(rel);
    }

    fn add_dirs(&mut self, rel: &str) {
        let mut d = dir(rel);
        while !d.is_empty() {
            self.dirs.insert(d.into());
            d = dir(d);
        }
    }

    fn put(&mut self, path: &str, text: &str) -> io::Result<()> {
        let full = self.safe(path)?;
        if let Some(old) = self.notes.get(path).cloned() {
            self.snap(path, &old.text, false);
        }
        write_atomic(&full, text.as_bytes(), false)?;
        self.load(path);
        Ok(())
    }

    fn hist(&self, path: &str) -> PathBuf {
        data_dir().join("history").join(format!("{:016x}", hash(&self.root.to_string_lossy()))).join(format!("{:016x}", hash(path)))
    }

    fn snap(&mut self, path: &str, text: &str, force: bool) {
        let t = now();
        if text.trim().is_empty() || lock::sealed(text) || (!force && self.snaps.get(path).is_some_and(|x| t - x < 300_000)) {
            return;
        }
        let d = self.hist(path);
        if fs::create_dir_all(&d).is_err() {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(data_dir(), fs::Permissions::from_mode(0o700));
        }
        let same = versions(&d).first().and_then(|v| fs::read_to_string(&v.file).ok()).is_some_and(|x| x == text);
        if same || write_atomic(&d.join(format!("{t}.md")), text.as_bytes(), true).is_ok() {
            self.snaps.insert(path.into(), t);
        }
    }

    fn remember(&mut self, path: &str) {
        if let Some(n) = self.notes.get(path).cloned() {
            self.snap(path, &n.text, true);
        }
    }

    fn append(&mut self, path: &str, line: &str, seed: String) -> io::Result<()> {
        let full = self.safe(path)?;
        let old = match fs::read_to_string(&full) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => seed,
            Err(e) => return Err(e),
        };
        if crate::lock::sealed(&old) {
            return Err(io::Error::other(tr("That note is locked")));
        }
        if let Some(d) = full.parent() {
            fs::create_dir_all(d)?;
        }
        write_atomic(&full, crate::capture::append(&old, line).as_bytes(), false)?;
        self.load(path);
        self.add_dirs(path);
        self.reindex();
        Ok(())
    }

    fn free(&self, path: &str) -> String {
        let (base, ext) = match path.rfind('.') {
            Some(i) if i > path.rfind('/').map_or(0, |x| x + 1) => (&path[..i], &path[i..]),
            _ => (path, ""),
        };
        let mut p = path.to_string();
        let mut n = 2;
        while fs::symlink_metadata(self.root.join(&p)).is_ok() {
            p = format!("{base} {n}{ext}");
            n += 1;
        }
        p
    }

    fn save(&mut self, path: &str, text: &str, base: &str) -> io::Result<Option<String>> {
        let full = self.safe(path)?;
        let mut copy = None;
        match fs::read(&full) {
            Ok(disk) => {
                let disk = String::from_utf8_lossy(&disk).replace("\r\n", "\n");
                if disk == text {
                    return Ok(None);
                }
                if disk != base {
                    if lock::sealed(&disk) && !lock::sealed(text) {
                        return Err(io::Error::other(tr("The note was locked in the meantime, so your change was not written")));
                    }
                    self.snap(path, &disk, true);
                    copy = Some(self.keep(path, &disk)?);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Some(d) = full.parent() {
                    fs::create_dir_all(d)?;
                }
            }
            Err(e) => return Err(e),
        }
        self.put(path, text)?;
        Ok(copy)
    }

    fn keep(&mut self, path: &str, disk: &str) -> io::Result<String> {
        let stamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H.%M").to_string();
        let p = self.free(&format!("{} (other version {stamp}).md", path.trim_end_matches(".md")));
        write_new(&self.root.join(&p), disk.as_bytes())?;
        self.load(&p);
        Ok(p)
    }

    fn text_of(&self, path: &str) -> io::Result<String> {
        Ok(fs::read_to_string(self.safe(path)?)?.replace("\r\n", "\n"))
    }

    fn encrypt(text: &str, pass: &str) -> io::Result<String> {
        lock::seal(text, pass).ok_or_else(|| io::Error::other(tr("Could not encrypt the note")))
    }

    fn protect(&mut self, path: &str, pass: &str) -> io::Result<Option<String>> {
        let text = self.text_of(path)?;
        if lock::sealed(&text) {
            return Ok(None);
        }
        write_atomic(&self.safe(path)?, Self::encrypt(&text, pass)?.as_bytes(), false)?;
        self.load(path);
        self.snaps.remove(path);
        match fs::remove_dir_all(self.hist(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io::Error::other(trf("The note is locked, but its older versions could not be deleted. {}", &[&e]))),
            _ => {}
        }
        let copy = format!("{} (other version ", path.trim_end_matches(".md"));
        Ok(self.notes.iter().find(|(p, n)| p.starts_with(&copy) && !lock::sealed(&n.text)).map(|(p, _)| p.to_string()))
    }

    fn seal(&mut self, path: &str, text: &str, secret: &Secret, plain: bool) -> io::Result<Option<String>> {
        let out = if plain { text.to_string() } else { Self::encrypt(text, &secret.pass())? };
        let copy = match self.text_of(path) {
            Ok(disk) if !secret.holds(&disk) => Some(self.keep(path, &disk)?),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => None,
        };
        write_atomic(&self.safe(path)?, out.as_bytes(), false)?;
        secret.wrote(&out);
        self.load(path);
        Ok(copy)
    }

    fn relocate(&mut self, from: &str, to: &str) -> io::Result<Vec<(String, String)>> {
        let (a, b) = (self.safe(from)?, self.safe(to)?);
        if from == to {
            return Ok(Vec::new());
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, tr("A folder cannot go inside itself")));
        }
        let case = from.eq_ignore_ascii_case(to) && fs::canonicalize(&a).ok() == fs::canonicalize(&b).ok();
        if !case && fs::symlink_metadata(&b).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, trf("\"{}\" already exists there", &[&stem(to)])));
        }
        if let Some(d) = b.parent() {
            fs::create_dir_all(d)?;
        }
        let old = self.index.clone();
        let is_dir = a.is_dir();
        fs::rename(&a, &b)?;
        let mv = |p: &str| -> Option<String> {
            if p == from {
                return Some(to.to_string());
            }
            (is_dir && p.len() > from.len() && p.starts_with(from) && p.as_bytes()[from.len()] == b'/').then(|| format!("{to}{}", &p[from.len()..]))
        };
        let mut moved = Vec::new();
        for p in old.notes.iter().map(|n| &n.path).chain(old.files.iter()) {
            if let Some(q) = mv(p) {
                moved.push((p.to_string(), q));
            }
        }
        for (p, q) in &moved {
            if let Some(n) = self.notes.remove(p.as_str()) {
                self.notes.insert(q.as_str().into(), Arc::new(note::parse(q.as_str().into(), n.text.clone(), n.mtime, n.ctime)));
                let (h, g) = (self.hist(p), self.hist(q));
                if h.exists() && !g.exists() {
                    let _ = fs::rename(h, g);
                }
            } else if self.files.remove(p.as_str()) {
                self.files.insert(q.as_str().into());
            }
        }
        let dirs: Vec<_> = self.dirs.iter().filter_map(|d| mv(d).map(|q| (d.clone(), q))).collect();
        for (d, q) in dirs {
            self.dirs.remove(&d);
            self.dirs.insert(q.into());
        }
        self.add_dirs(to);
        self.reindex();
        let map: HashMap<&str, &str> = moved.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let mut writes = Vec::new();
        for n in &old.notes {
            let here = map.get(&*n.path).copied().unwrap_or(&n.path);
            let shifted = dir(here) != dir(&n.path);
            let mut out = String::new();
            let mut last = 0;
            let pic = n.icon();
            if let Some(q) = map.get(pic.as_str())
                && let Some(i) = n.text[..n.body].find(&pic)
            {
                out.push_str(&n.text[..i]);
                out.push_str(q);
                last = i + pic.len();
            }
            for l in &n.links {
                if l.target.is_empty() {
                    continue;
                }
                let Some(hit) = old.resolve(&n.path, l) else { continue };
                let was: &str = match hit {
                    Hit::Note(i) => &old.notes[i as usize].path,
                    Hit::File(i) => &old.files[i as usize],
                };
                let is = map.get(was).copied().unwrap_or(was);
                if is == was && !(l.md && shifted) {
                    continue;
                }
                let new = if l.md {
                    relative(dir(here), is, l.target.ends_with(".md") || !is_note(is)).replace(' ', "%20")
                } else if l.target.contains('/') {
                    if l.target.ends_with(".md") || !is_note(is) { is.to_string() } else { is.trim_end_matches(".md").to_string() }
                } else if is_note(is) {
                    let s = self.index.link_name(is);
                    if l.target.ends_with(".md") { format!("{s}.md") } else { s }
                } else {
                    stem(is).to_string()
                };
                if n.text[l.dest.clone()] == new || l.dest.start < last {
                    continue;
                }
                out.push_str(&n.text[last..l.dest.start]);
                out.push_str(&new);
                last = l.dest.end;
            }
            if last > 0 {
                out.push_str(&n.text[last..]);
                writes.push((here.to_string(), out));
            }
        }
        for (p, t) in writes {
            self.put(&p, &t)?;
        }
        self.reindex();
        if moved.is_empty() {
            moved.push((from.into(), to.into()));
        }
        Ok(moved)
    }

    fn touched(&mut self, paths: Vec<PathBuf>) -> bool {
        let mut any = false;
        for p in paths {
            let Some(rel) = p.strip_prefix(&self.root).ok().and_then(|p| p.to_str()).map(|s| s.replace('\\', "/")) else { continue };
            if rel.is_empty() || rel.split('/').any(|x| x.starts_with('.')) {
                continue;
            }
            if p.is_dir() {
                let (mut ns, mut fs_, mut ds) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
                walk(&self.root.clone(), &rel, &mut ns, &mut fs_, &mut ds);
                any |= self.dirs.insert(rel.as_str().into());
                for n in ns {
                    any |= self.fresh(&n);
                }
                for f in fs_ {
                    any |= self.files.insert(f);
                }
                for d in ds {
                    any |= self.dirs.insert(d);
                }
            } else if p.is_file() {
                any |= if is_note(&rel) {
                    self.fresh(&rel)
                } else {
                    self.stale.insert(rel.clone());
                    self.files.insert(rel.as_str().into())
                };
                self.add_dirs(&rel);
            } else {
                let pre = format!("{rel}/");
                let n = self.notes.len() + self.files.len() + self.dirs.len();
                self.notes.retain(|k, _| **k != *rel && !k.starts_with(&pre));
                self.files.retain(|k| **k != *rel && !k.starts_with(&pre));
                self.dirs.retain(|k| **k != *rel && !k.starts_with(&pre));
                any |= n != self.notes.len() + self.files.len() + self.dirs.len();
            }
        }
        any
    }

    fn fresh(&mut self, rel: &str) -> bool {
        let Ok(n) = read(&self.root, rel) else { return false };
        let same = self.notes.get(rel).is_some_and(|o| o.text == n.text);
        if !same {
            self.notes.insert(n.path.clone(), Arc::new(n));
        }
        !same
    }

    fn edit_all(&mut self, f: impl Fn(&Note, &Index) -> Option<String>) -> io::Result<usize> {
        let idx = self.index.clone();
        let mut n = 0;
        for x in idx.notes.iter().filter(|x| !lock::sealed(&x.text)) {
            if let Some(t) = f(x, &idx).filter(|t| **t != *x.text) {
                self.put(&x.path, &t)?;
                n += 1;
            }
        }
        self.reindex();
        Ok(n)
    }
}

pub fn versions(d: &Path) -> Vec<Version> {
    let mut v: Vec<_> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let time = p.file_stem()?.to_str()?.parse().ok()?;
            Some(Version { time, file: p })
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.time));
    v
}

pub fn relative(from: &str, to: &str, ext: bool) -> String {
    let a: Vec<_> = from.split('/').filter(|x| !x.is_empty()).collect();
    let b: Vec<_> = to.split('/').collect();
    let n = a.iter().zip(&b[..b.len() - 1]).take_while(|(x, y)| x == y).count();
    let mut o = "../".repeat(a.len() - n);
    o.push_str(&b[n..].join("/"));
    if ext { o } else { o.trim_end_matches(".md").to_string() }
}

pub fn replace_ci(t: &str, find: &str, with: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut i = 0;
    for p in crate::find::all(t, find) {
        if p >= i {
            o.push_str(&t[i..p]);
            o.push_str(with);
            i = p + find.len();
        }
    }
    o.push_str(&t[i..]);
    o
}

pub fn start(sink: Sink) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let me = tx.clone();
    std::thread::Builder::new().name("vault".into()).spawn(move || run(rx, me, sink)).expect("vault thread");
    tx
}

fn run(rx: Receiver<Cmd>, me: Sender<Cmd>, out: Sink) {
    let mut v: Option<Vault> = None;
    while let Ok(cmd) = rx.recv() {
        let cmd = match cmd {
            Cmd::Open(p) => {
                match Vault::open(&p, me.clone()) {
                    Ok(x) => {
                        out(Event::Index(x.index.clone()));
                        out(Event::Opened(x.root.clone()));
                        v = Some(x);
                    }
                    Err(e) => out(Event::Toast(trf("Could not open that folder. {}", &[&e]))),
                }
                continue;
            }
            Cmd::Flush(s) => {
                let _ = s.send(());
                continue;
            }
            c => c,
        };
        let Some(v) = &mut v else { continue };
        let rev = v.rev;
        let mut later = Vec::new();
        let r: io::Result<()> = (|| {
            match cmd {
                Cmd::Open(_) | Cmd::Flush(_) => {}
                Cmd::Save { path, text, base } => match v.save(&path, &text, &base) {
                    Ok(copy) => {
                        v.reindex();
                        later.push(Event::Saved { path: path.clone(), text: text.into() });
                        if let Some(copy) = copy {
                            later.push(Event::Conflict { copy });
                        }
                    }
                    Err(e) => later.push(Event::Failed { path, why: e.to_string() }),
                },
                Cmd::Create { path, text, open } => {
                    let full = v.safe(&path)?;
                    if let Some(d) = full.parent() {
                        fs::create_dir_all(d)?;
                    }
                    let path = v.free(&path);
                    write_new(&v.root.join(&path), text.as_bytes())?;
                    v.load(&path);
                    v.reindex();
                    if open {
                        later.push(Event::Created(path));
                    }
                }
                Cmd::Sync { folder } => {
                    let state = sync::state_dir(&v.root);
                    let root = v.root.clone();
                    let mut before = |rel: &str| v.remember(rel);
                    let result = match &folder {
                        Some(other) => sync::password(&root).and_then(|pass| sync::folder(&root, other, &state, pass.as_deref(), &mut before)).map_err(|e| e.to_string()),
                        None => sync::git_join(&root, &state, &mut before),
                    };
                    if let Ok(r) = &result
                        && !r.changed.is_empty()
                        && v.touched(r.changed.clone())
                    {
                        v.reindex();
                    }
                    later.push(Event::Synced(result));
                }
                Cmd::Resolve { path, folder, pick } => {
                    let state = sync::state_dir(&v.root);
                    let root = v.root.clone();
                    v.safe(&path)?;
                    let changed = sync::resolve(&root, folder.as_deref(), &state, &path, pick, &mut |rel| v.remember(rel))?;
                    if v.touched(changed) {
                        v.reindex();
                    }
                    let clashes = sync::clashes(&root, &state)?;
                    later.push(Event::Resolved(clashes));
                }
                Cmd::Append { path, line, seed } => {
                    if let Err(e) = v.append(&path, &line, seed) {
                        later.push(Event::Lost { line, why: e.to_string() });
                    }
                }
                Cmd::Bytes { path, bytes } => {
                    let full = v.safe(&path)?;
                    if let Some(d) = full.parent() {
                        fs::create_dir_all(d)?;
                    }
                    if v.files.contains(path.as_str()) || full.exists() {
                        write_atomic(&full, &bytes, false)?;
                    } else {
                        write_new(&full, &bytes)?;
                    }
                    v.wrote.insert(path.clone(), sum(&bytes));
                    v.files.insert(path.as_str().into());
                    v.add_dirs(&path);
                    v.reindex();
                }
                Cmd::Import { from, to } => {
                    let full = v.safe(&to)?;
                    if let Some(d) = full.parent() {
                        fs::create_dir_all(d)?;
                    }
                    write_new(&full, &fs::read(&from)?)?;
                    if from.starts_with(data_dir()) {
                        fs::remove_file(from)?;
                    }
                    v.touched(vec![full]);
                    v.reindex();
                }
                Cmd::Add(all) => {
                    let mut made = Vec::new();
                    for (path, bytes) in all {
                        let full = v.safe(&path)?;
                        if let Some(d) = full.parent() {
                            fs::create_dir_all(d)?;
                        }
                        write_new(&full, &bytes)?;
                        made.push(full);
                    }
                    v.touched(made);
                    v.reindex();
                }
                Cmd::Mkdir(p) => {
                    fs::create_dir_all(v.safe(&p)?)?;
                    v.dirs.insert(p.as_str().into());
                    v.add_dirs(&p);
                    v.reindex();
                }
                Cmd::Move { from, to } => {
                    let m = v.relocate(&from, &to)?;
                    later.push(Event::Moved(m));
                }
                Cmd::Merge { from, into } => {
                    let (Some(a), Some(b)) = (v.notes.get(from.as_str()).cloned(), v.notes.get(into.as_str()).cloned()) else { return Ok(()) };
                    if lock::sealed(&a.text) || lock::sealed(&b.text) {
                        return Err(io::Error::other(tr("Locked notes cannot be merged")));
                    }
                    v.put(&into, &format!("{}\n\n{}", b.text.trim_end(), a.body().trim_start()))?;
                    let to = v.index.link_name(&into);
                    let idx = v.index.clone();
                    let id = idx.ids[from.as_str()];
                    v.edit_all(|n, _| retarget(n, &idx, id, &to))?;
                    trash::delete(v.safe(&from)?).map_err(io::Error::other)?;
                    v.notes.remove(from.as_str());
                    v.reindex();
                    later.push(Event::Moved(vec![(from, into)]));
                }
                Cmd::Trash(p) => {
                    let full = v.safe(&p)?;
                    v.remember(&p);
                    trash::delete(&full).map_err(io::Error::other)?;
                    v.touched(vec![full]);
                    v.reindex();
                    later.push(Event::Trashed(p));
                }
                Cmd::TrashList => later.push(Event::Trash(bin(&v.root))),
                Cmd::Untrash(id) => {
                    unbin(&id)?;
                    let root = v.root.clone();
                    v.touched(fs::read_dir(&root)?.flatten().map(|e| e.path()).collect());
                    v.reindex();
                    later.push(Event::Trash(bin(&root)));
                    later.push(Event::Toast(tr("Put back").into()));
                }
                Cmd::EmptyTrash => {
                    let n = purge(&v.root)?;
                    later.push(Event::Trash(bin(&v.root)));
                    later.push(Event::Toast(trn(n, "{} item deleted for good", "{} items deleted for good")));
                }
                Cmd::Versions(p) => {
                    let l = versions(&v.hist(&p));
                    later.push(Event::Versions(p, l));
                }
                Cmd::Unlock { path, pass } => {
                    let disk = v.text_of(&path)?;
                    later.push(match lock::open(&disk, &pass) {
                        Some(text) => Event::Unlocked { path, text, secret: Secret::new(pass, &disk) },
                        None => Event::Refused(path),
                    });
                }
                Cmd::Protect { path, pass } => {
                    let left = v.protect(&path, &pass)?;
                    v.reindex();
                    later.push(Event::Toast(match left {
                        Some(p) => trf("Locked. The copy \"{}\" still holds plain text", &[&stem(&p)]),
                        None => tr("Note locked").into(),
                    }));
                }
                Cmd::Seal { path, text, secret, plain } => match v.seal(&path, &text, &secret, plain) {
                    Ok(copy) => {
                        v.reindex();
                        later.push(Event::Saved { path, text: text.into() });
                        if let Some(copy) = copy {
                            later.push(Event::Conflict { copy });
                        }
                    }
                    Err(e) => later.push(Event::Failed { path, why: e.to_string() }),
                },
                Cmd::Head { path, old, new } => {
                    let Some(id) = v.index.ids.get(&path).copied() else { return Ok(()) };
                    let want = old.to_lowercase();
                    let n = v.edit_all(|n, x| {
                        splice(n, |l| {
                            let ok = x.resolve(&n.path, l) == Some(Hit::Note(id)) && note::unesc(&l.sub).trim().to_lowercase() == want;
                            ok.then(|| (l.dest.end + 1..l.dest.end + 1 + l.sub.len(), if l.md { new.replace(' ', "%20") } else { new.clone() }))
                        })
                    })?;
                    if n > 0 {
                        later.push(Event::Toast(trf("Updated links in {}", &[&trn(n, "{} note", "{} notes")])));
                    }
                }
                Cmd::Tag { old, new } => {
                    let n = v.edit_all(|n, _| n.has_tag(&old).then(|| retag(&n.text, n.body, &old, &new)))?;
                    later.push(Event::Toast(trf("Changed #{} in {}", &[&old, &trn(n, "{} note", "{} notes")])));
                }
                Cmd::Prop { old, new } => {
                    let n = v.edit_all(|n, _| {
                        n.prop(&old)?;
                        Some(match &new {
                            Some(k) => note::rename_prop(&n.text, &old, k),
                            None => note::set_prop(&n.text, &old, None),
                        })
                    })?;
                    later.push(Event::Toast(trf("Changed {} in {}", &[&old, &trn(n, "{} note", "{} notes")])));
                }
                Cmd::Retype { key, kind } => {
                    let n = v.edit_all(|n, _| note::retype(&n.text, &key, n.prop(&key)?, &kind))?;
                    later.push(Event::Toast(trf("Changed {} in {}", &[&key, &trn(n, "{} note", "{} notes")])));
                }
                Cmd::Replace { find, with, paths } => {
                    let set: BTreeSet<_> = paths.into_iter().collect();
                    let n = v.edit_all(|n, _| set.contains(&n.path).then(|| replace_ci(&n.text, &find, &with)))?;
                    later.push(Event::Toast(trf("Replaced in {}", &[&trn(n, "{} note", "{} notes")])));
                }
                Cmd::Touched(mut p) => {
                    std::thread::sleep(Duration::from_millis(30));
                    p.sort();
                    p.dedup();
                    if v.touched(p) {
                        v.reindex();
                    }
                    for path in std::mem::take(&mut v.stale) {
                        if !crate::block::opens(&path) && !v.wrote.contains_key(&path) {
                            later.push(Event::Changed { path, text: None });
                            continue;
                        }
                        let Ok(b) = v.safe(&path).and_then(fs::read) else { continue };
                        if v.wrote.get(&path) == Some(&sum(&b)) {
                            continue;
                        }
                        v.wrote.remove(&path);
                        let text = crate::block::opens(&path).then(|| String::from_utf8(b).ok()).flatten();
                        later.push(Event::Changed { path, text });
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            later.push(Event::Toast(e.to_string()));
        }
        if v.rev != rev {
            out(Event::Index(v.index.clone()));
        }
        later.into_iter().for_each(|e| out(e));
    }
}

fn splice(n: &Note, f: impl Fn(&note::LinkRef) -> Option<(md::R, String)>) -> Option<String> {
    let mut o = String::new();
    let mut last = 0;
    for (r, s) in n.links.iter().filter_map(f) {
        if r.start >= last {
            o.push_str(&n.text[last..r.start]);
            o.push_str(&s);
            last = r.end;
        }
    }
    (last > 0).then(|| {
        o.push_str(&n.text[last..]);
        o
    })
}

fn retarget(n: &Note, x: &Index, id: u32, to: &str) -> Option<String> {
    splice(n, |l| (!l.target.is_empty() && x.resolve(&n.path, l) == Some(Hit::Note(id))).then(|| (l.dest.clone(), if l.md { format!("{}.md", to.replace(' ', "%20")) } else { to.to_string() })))
}

fn retag(t: &str, body: usize, old: &str, new: &str) -> String {
    let mut toks = Vec::new();
    for b in md::blocks(t, body) {
        if matches!(b.kind, md::Kind::Code | md::Kind::Math) {
            continue;
        }
        let mut i = b.at.start;
        for l in t[b.at.clone()].split_inclusive('\n') {
            md::inline(t, i..i + l.trim_end_matches('\n').len(), &mut toks);
            i += l.len();
        }
    }
    let hit = |s: &str| s.eq_ignore_ascii_case(old) || s.get(..old.len()).is_some_and(|x| x.eq_ignore_ascii_case(old)) && s.as_bytes()[old.len()] == b'/';
    let mut o = t.to_string();
    for k in toks.iter().rev().filter(|k| k.ink == md::Ink::Tag && hit(&t[k.body.clone()])) {
        o.replace_range(k.body.start..k.body.start + old.len(), new);
    }
    for key in ["tags", "tag"] {
        if let Some((_, v)) = note::props(&o).iter().find(|p| p.0 == key) {
            let l = v.items().into_iter().map(|s| if hit(&s) { format!("{new}{}", &s[old.len()..]) } else { s }).collect();
            o = note::set_prop(&o, key, Some(&note::Val::List(l)));
        }
    }
    o
}

#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
fn bin(root: &Path) -> Vec<Gone> {
    let mut v: Vec<_> = trash::os_limited::list()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| {
            let p = i.original_path();
            let from = p.strip_prefix(root).ok()?.to_string_lossy().into_owned();
            Some(Gone { id: PathBuf::from(&i.id), name: i.name.to_string_lossy().into_owned(), from, time: i.time_deleted * 1000 })
        })
        .collect();
    v.sort_by_key(|g| std::cmp::Reverse(g.time));
    v
}

#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
fn unbin(id: &Path) -> io::Result<()> {
    let items = trash::os_limited::list().map_err(io::Error::other)?;
    let hit: Vec<_> = items.into_iter().filter(|i| Path::new(&i.id) == id).collect();
    trash::os_limited::restore_all(hit).map_err(|e| io::Error::other(trf("Could not put it back. {}", &[&e])))
}

#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
fn purge(root: &Path) -> io::Result<usize> {
    let items = trash::os_limited::list().map_err(io::Error::other)?;
    let ours: Vec<_> = items.into_iter().filter(|i| i.original_path().starts_with(root)).collect();
    let n = ours.len();
    trash::os_limited::purge_all(ours).map_err(io::Error::other)?;
    Ok(n)
}

#[cfg(target_os = "macos")]
fn purge(_: &Path) -> io::Result<usize> {
    Err(io::Error::other(tr("Empty the Trash in Finder")))
}

#[cfg(target_os = "macos")]
fn bin(_: &Path) -> Vec<Gone> {
    Vec::new()
}

#[cfg(target_os = "macos")]
fn unbin(_: &Path) -> io::Result<()> {
    Err(io::Error::other(tr("Open the Trash in Finder to put it back")))
}
