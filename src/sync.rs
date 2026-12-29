use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use rune::{El, FileDialogOptions, TextEdit, Tx, col, row, text};
use serde::{Deserialize, Serialize};

use crate::lang::{tr, trf, trn};
use crate::app::{App, View};
use crate::block::seg;
use crate::merge;
use crate::shared::Shared;
use crate::theme::{SMALL, UI, Wt};
use crate::ui::field;
use crate::vault::{Cmd, data_dir, hash, write_atomic};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    Folder,
    Git,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mode: Mode,
    pub folder: PathBuf,
}

#[derive(Default)]
pub struct State {
    pub busy: bool,
    pub status: String,
    pub clashes: Vec<Clash>,
    pub key: TextEdit,
    locked: bool,
    ticking: bool,
}

#[derive(Clone, Copy)]
pub enum Pick {
    Mine,
    Theirs,
    Both,
}

#[derive(Default)]
pub struct Report {
    pub changed: Vec<PathBuf>,
    pub sent: usize,
    pub got: usize,
    pub clashes: Vec<Clash>,
}

pub struct Clash {
    pub path: String,
    pub diff: Vec<(char, String)>,
}

pub type Before<'a> = &'a mut dyn FnMut(&str);

pub fn state_dir(root: &Path) -> PathBuf {
    data_dir().join("sync").join(format!("{:x}", hash(&root.to_string_lossy())))
}

fn pass_file(root: &Path) -> PathBuf {
    state_dir(root).with_extension("pass")
}

pub fn password(root: &Path) -> io::Result<Option<String>> {
    Ok(read(&pass_file(root))?.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

fn set_password(root: &Path, pass: &str) -> io::Result<()> {
    let file = pass_file(root);
    if pass.is_empty() {
        return remove(&file);
    }
    fs::create_dir_all(data_dir().join("sync"))?;
    write_atomic(&file, pass.as_bytes(), true)
}

fn remove(p: &Path) -> io::Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn read(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn write(p: &Path, b: &[u8]) -> io::Result<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    write_atomic(p, b, false)
}

pub fn walk(root: &Path, at: &str, out: &mut BTreeSet<String>) -> io::Result<()> {
    let dir = root.join(at);
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound && !at.is_empty() => return Ok(()),
        Err(e) => return Err(e),
    };
    for e in entries {
        let e = e?;
        let Ok(name) = e.file_name().into_string() else { continue };
        if name.starts_with('.') || name.contains('\\') {
            continue;
        }
        let rel = if at.is_empty() { name } else { format!("{at}/{name}") };
        let kind = e.file_type()?;
        if kind.is_dir() {
            walk(root, &rel, out)?;
        } else if kind.is_file() {
            out.insert(rel);
        }
    }
    Ok(())
}

fn joined(rel: &str, base: Option<&[u8]>, mine: &[u8], theirs: &[u8]) -> Option<String> {
    let text = |b| std::str::from_utf8(b).ok().filter(|t: &&str| !crate::lock::sealed(t));
    if ![".md", ".txt", ".csv"].iter().any(|e| rel.to_ascii_lowercase().ends_with(e)) {
        return None;
    }
    let (out, clashes) = merge::three(text(base?)?, text(mine)?, text(theirs)?);
    (clashes == 0).then_some(out)
}

fn diff(mine: &[u8], theirs: &[u8]) -> Vec<(char, String)> {
    let (Ok(a), Ok(b)) = (std::str::from_utf8(mine), std::str::from_utf8(theirs)) else { return Vec::new() };
    if crate::lock::sealed(a) || crate::lock::sealed(b) {
        return Vec::new();
    }
    merge::lines(a, b).into_iter().filter(|l| l.0 != ' ').take(8).map(|(c, l)| (c, l.to_string())).collect()
}

pub fn clashes(root: &Path, state: &Path) -> io::Result<Vec<Clash>> {
    let dir = state.join("clash");
    let mut names = BTreeSet::new();
    if dir.exists() {
        walk(&dir, "", &mut names)?;
    }
    names
        .into_iter()
        .map(|path| {
            let mine = read(&root.join(&path))?.unwrap_or_default();
            let theirs = read(&dir.join(&path))?.unwrap_or_default();
            Ok(Clash { diff: diff(&mine, &theirs), path })
        })
        .collect()
}

pub fn folder(root: &Path, other: &Path, state: &Path, pass: Option<&str>, before: Before) -> io::Result<Report> {
    let (here, there) = (fs::canonicalize(root)?, fs::canonicalize(other)?);
    if here.starts_with(&there) || there.starts_with(&here) {
        return Err(io::Error::other(tr("Pick a folder outside your notes")));
    }
    let shared = Shared::open(&there, pass)?;
    let base_dir = state.join("base");
    let clash_dir = state.join("clash");
    if clash_dir.exists() {
        fs::remove_dir_all(&clash_dir)?;
    }
    let mut sides = [BTreeSet::new(), BTreeSet::new()];
    walk(root, "", &mut sides[0])?;
    shared.list(&mut sides[1])?;
    if base_dir.exists() && sides.iter().any(BTreeSet::is_empty) {
        return Err(io::Error::other(tr("One side is empty, so nothing was changed. Is the drive connected?")));
    }
    let mut names: BTreeSet<String> = sides.into_iter().flatten().collect();
    if base_dir.exists() {
        walk(&base_dir, "", &mut names)?;
    }
    let mut report = Report::default();
    for rel in names {
        let (l, b) = (root.join(&rel), base_dir.join(&rel));
        let (mine, theirs, base) = (read(&l)?, shared.read(&rel)?, read(&b)?);
        let agreed = if mine == theirs {
            mine
        } else if mine == base || (mine.is_none() && theirs != base) {
            before(&rel);
            match &theirs {
                Some(t) => write(&l, t)?,
                None => trash::delete(&l).map_err(io::Error::other)?,
            }
            report.got += 1;
            report.changed.push(l);
            theirs
        } else if theirs == base || theirs.is_none() {
            match &mine {
                Some(m) => shared.write(&rel, m)?,
                None => shared.delete(&rel)?,
            }
            report.sent += 1;
            mine
        } else {
            let (Some(mine), Some(theirs)) = (mine, theirs) else { continue };
            let Some(both) = joined(&rel, base.as_deref(), &mine, &theirs) else {
                write(&clash_dir.join(&rel), &theirs)?;
                continue;
            };
            before(&rel);
            write(&l, both.as_bytes())?;
            shared.write(&rel, both.as_bytes())?;
            report.got += 1;
            report.sent += 1;
            report.changed.push(l);
            Some(both.into_bytes())
        };
        match agreed {
            Some(a) if base.as_ref() != Some(&a) => write(&b, &a)?,
            Some(_) => {}
            None => remove(&b)?,
        }
    }
    report.clashes = clashes(root, state)?;
    Ok(report)
}

pub fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| trf("Git could not be started. {}", &[&e]))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let why = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr });
    Err(why.lines().rfind(|l| !l.trim().is_empty() && !l.starts_with("hint:")).unwrap_or(tr("Git failed")).trim().to_string())
}

fn line(root: &Path, args: &[&str]) -> Option<String> {
    git(root, args).ok().map(|o| String::from_utf8_lossy(&o).trim().to_string()).filter(|s| !s.is_empty())
}

fn names(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = git(root, &[args, &["-z"]].concat())?;
    Ok(out.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect())
}

fn upstream(root: &Path) -> Option<String> {
    let up = line(root, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).or_else(|| Some(format!("origin/{}", line(root, &["branch", "--show-current"])?)))?;
    git(root, &["rev-parse", "--verify", "-q", &up]).ok().map(|_| up)
}

pub fn git_join(root: &Path, state: &Path, before: Before) -> Result<Report, String> {
    let io = |e: io::Error| e.to_string();
    if line(root, &["rev-parse", "--show-toplevel"]).and_then(|t| fs::canonicalize(t).ok()) != fs::canonicalize(root).ok() {
        return Err(tr("This folder is not a Git repository yet").into());
    }
    if git(root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok() {
        return Err(tr("A merge is already under way. Finish it in Git first").into());
    }
    git(root, &["add", "-A"])?;
    if git(root, &["diff", "--cached", "--quiet"]).is_err() {
        git(root, &["commit", "-q", "-m", "Sync from Mike"])?;
    }
    let mut report = Report::default();
    let head = line(root, &["rev-parse", "--verify", "-q", "HEAD"]);
    let Some(up) = upstream(root) else {
        report.clashes = clashes(root, state).map_err(io)?;
        return Ok(report);
    };
    let range = format!("HEAD...{up}");
    let incoming = names(root, &["diff", "--name-only", "--no-renames", &range]).unwrap_or_default();
    for rel in &incoming {
        before(rel);
    }
    if let Err(why) = git(root, &["merge", "--no-edit", "-q", &up]) {
        let stuck = names(root, &["diff", "--name-only", "--diff-filter=U"])?;
        if stuck.is_empty() {
            return Err(why);
        }
        for rel in &stuck {
            let stage = |n: u8| git(root, &["show", &format!(":{n}:{rel}")]).ok();
            let full = root.join(rel);
            match (stage(2), stage(3)) {
                (Some(mine), Some(theirs)) => match joined(rel, stage(1).as_deref(), &mine, &theirs) {
                    Some(both) => write(&full, both.as_bytes()).map_err(io)?,
                    None => {
                        write(&full, &mine).map_err(io)?;
                        write(&state.join("clash").join(rel), &theirs).map_err(io)?;
                    }
                },
                (mine, theirs) => write(&full, &mine.or(theirs).unwrap_or_default()).map_err(io)?,
            }
            git(root, &["add", "--", rel])?;
        }
        git(root, &["commit", "-q", "--no-edit"])?;
    }
    for rel in &incoming {
        let held = state.join("clash").join(rel);
        if !held.exists() {
            continue;
        }
        match git(root, &["show", &format!("{up}:{rel}")]) {
            Ok(theirs) if read(&root.join(rel)).map_err(io)? != Some(theirs.clone()) => write(&held, &theirs).map_err(io)?,
            _ => remove(&held).map_err(io)?,
        }
    }
    if let Some(head) = head {
        let came = names(root, &["diff", "--name-only", "--no-renames", &head, "HEAD"])?;
        report.got = came.len();
        report.changed = came.iter().map(|r| root.join(r)).collect();
    }
    report.clashes = clashes(root, state).map_err(io)?;
    Ok(report)
}

pub fn fetch(root: &Path) -> Result<(), String> {
    if git(root, &["remote"])?.is_empty() {
        return Ok(());
    }
    git(root, &["fetch", "-q"]).map(|_| ())
}

fn push(root: &Path) -> Result<(), String> {
    if git(root, &["remote"])?.is_empty() {
        return Ok(());
    }
    let tracked = line(root, &["rev-parse", "--abbrev-ref", "@{u}"]).is_some();
    git(root, if tracked { &["push", "-q"] } else { &["push", "-q", "-u", "origin", "HEAD"] }).map(|_| ())
}

impl App {
    pub fn sync_config(&self) -> Config {
        self.set.vaults.get(&self.vkey()).map(|v| v.sync.clone()).unwrap_or_default()
    }

    pub fn sync_start(&mut self) {
        let locked = self.root.as_deref().is_some_and(|r| pass_file(r).exists());
        self.sync = State { ticking: self.sync.ticking, locked, ..Default::default() };
        if !self.sync.ticking
            && let Some(me) = self.me.clone()
        {
            self.sync.ticking = true;
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(300));
                    me.update(|a, _| a.sync_now());
                }
            });
        }
        self.sync_now();
    }

    pub fn sync_now(&mut self) {
        let (cfg, Some(root), Some(me)) = (self.sync_config(), self.root.clone(), self.me.clone()) else { return };
        if cfg.mode == Mode::Off || self.sync.busy || (cfg.mode == Mode::Folder && cfg.folder.as_os_str().is_empty()) {
            return;
        }
        self.flush();
        self.sync.busy = true;
        self.sync.status = tr("Syncing").into();
        if cfg.mode == Mode::Folder {
            return self.send(Cmd::Sync { folder: Some(cfg.folder) });
        }
        std::thread::spawn(move || {
            let fetched = fetch(&root);
            me.update(move |a, tx| match fetched {
                Ok(()) => a.send(Cmd::Sync { folder: None }),
                Err(why) => a.synced(Err(why), tx),
            });
        });
    }

    pub fn synced(&mut self, result: Result<Report, String>, tx: &mut Tx) {
        let report = match result {
            Ok(r) => r,
            Err(why) => {
                self.sync.busy = false;
                self.sync.status = trf("Could not sync. {}", &[&why]);
                return;
            }
        };
        let fresh = report.clashes.len() > self.sync.clashes.len();
        self.sync.clashes = report.clashes;
        let n = self.sync.clashes.len();
        if fresh {
            self.say_with(trn(n, "{} file was changed on both sides", "{} files were changed on both sides"), "sync-page", tx);
        }
        let git = self.sync_config().mode == Mode::Git;
        let mut done = trf("Synced at {}. {} received", &[&jiff::ZonedDateTime::now().strftime("%H:%M"), &report.got]);
        if !git {
            done += &trf(", {} sent", &[&report.sent]);
        }
        let (Some(root), Some(me)) = (self.root.clone(), self.me.clone()) else { return };
        if !git || n > 0 {
            self.sync.busy = false;
            self.sync.status = done;
            return;
        }
        std::thread::spawn(move || {
            let pushed = push(&root);
            me.update(move |a, _| {
                a.sync.busy = false;
                a.sync.status = pushed.map_or_else(|why| trf("Could not send. {}", &[&why]), |()| done);
            });
        });
    }

    pub fn resolved(&mut self, clashes: Vec<Clash>) {
        self.sync.clashes = clashes;
        if self.sync.clashes.is_empty() {
            self.sync_now();
        }
    }

    fn sync_set(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.vs_mut().sync);
        self.store();
        if let Some(root) = &self.root {
            let state = state_dir(root);
            if state.exists()
                && let Err(e) = fs::remove_dir_all(state)
            {
                eprintln!("mike: old sync state not removed: {e}");
            }
        }
        self.sync.clashes.clear();
        self.sync.status.clear();
    }

    fn sync_password(&mut self, pass: &str, tx: &mut Tx) {
        let Some(root) = self.root.clone() else { return };
        if let Err(e) = set_password(&root, pass) {
            return self.say(trf("Could not save the password. {}", &[&e]), tx);
        }
        self.sync.locked = !pass.is_empty();
        self.sync.key = TextEdit::new("");
        self.sync_set(|_| {});
        self.sync_now();
    }
}

fn pick_folder(tx: &mut Tx) {
    tx.open_folder(FileDialogOptions { title: tr("Choose the shared folder").into(), ..Default::default() }, |a: &mut App, r, tx| {
        if let Some(p) = a.picked(r, tx) {
            a.sync_set(|c| *c = Config { mode: Mode::Folder, folder: p });
            a.sync_now();
        }
    });
}

pub fn page(a: &App) -> El {
    use crate::ui::{button, heading, setting};
    let th = &a.th;
    let cfg = a.sync_config();
    let mut c = col().w_full().child(heading(a, tr("Sync"), tr("Keep these notes the same on another device, through a folder both can see or your own Git repository.")));
    c = c.child(setting(a, tr("Sync with"), "", seg(a, &[(tr("Off"), cfg.mode == Mode::Off), (tr("Shared folder"), cfg.mode == Mode::Folder), ("Git", cfg.mode == Mode::Git)], |a, i, _| {
        let mode = [Mode::Off, Mode::Folder, Mode::Git][i];
        if a.sync_config().mode == mode {
            return;
        }
        a.sync_set(|c| c.mode = mode);
        a.sync_now();
    }, "sync-with")));
    if cfg.mode == Mode::Off {
        return c;
    }
    if cfg.mode == Mode::Folder {
        let end = if a.sync.locked {
            row().child(button(a, "sync-unlock", tr("Remove password"), false).on_press(|a: &mut App, tx: &mut Tx| a.sync_password("", tx)))
        } else {
            let input = field(a, &a.sync.key, "sync-key", tr("Password")).secure().grow(1.0).on_edit(|a: &mut App| &mut a.sync.key).on_submit(|a: &mut App, tx: &mut Tx| {
                let pass = a.sync.key.text.clone();
                if !pass.is_empty() {
                    a.sync_password(&pass, tx);
                }
            });
            row().w(220.0).h(36.0).px(12.0).radius(10.0).fill(th.sunk).border(1.0, th.line).center_y().child(input)
        };
        c = c.child(setting(a, tr("Encrypt"), tr("Optional. Encrypts file contents and names in the shared folder. Set it, press Enter, then choose an empty folder. Use the same password on every device."), end));
        let at = if cfg.folder.as_os_str().is_empty() { tr("No folder chosen").into() } else { cfg.folder.to_string_lossy().into_owned() };
        c = c.child(setting(a, tr("Folder"), &at, button(a, "sync-folder", tr("Choose folder"), false).on_press(|_: &mut App, tx: &mut Tx| pick_folder(tx))));
    }
    let how = if cfg.mode == Mode::Git { tr("Uses the repository already set up in this vault. It is never force pushed.") } else { tr("Runs every few minutes.") };
    let status = if a.sync.status.is_empty() { how } else { &a.sync.status };
    c = c.child(setting(a, tr("Status"), status, button(a, "sync-now", tr("Sync now"), true).on_press(|a: &mut App, _: &mut Tx| a.sync_now())));
    if a.sync.clashes.is_empty() {
        return c;
    }
    c = c.child(text(tr("Changed on both sides")).font(UI.wt(600.0)).color(th.text).pt(26.0).pb(4.0));
    for x in &a.sync.clashes {
        let pick = |id: &str, label: &str, how: Pick| {
            let path = x.path.clone();
            button(a, &format!("{id}:{path}"), label, false).h(32.0).on_press(move |a: &mut App, _: &mut Tx| {
                let c = a.sync_config();
                a.send(Cmd::Resolve { path: path.clone(), folder: (c.mode == Mode::Folder).then_some(c.folder), pick: how });
            })
        };
        let mut lines = col().w_full().padding(10.0).radius(10.0).fill(th.sunk);
        for (mark, l) in &x.diff {
            let (who, ink) = if *mark == '-' { (tr("This"), th.text) } else { (tr("Other"), th.mut_) };
            lines = lines.child(row().w_full().gap(10.0).child(text(who).font(SMALL).color(th.faint).w(40.0)).child(text(l.clone()).font(SMALL).color(ink).truncate().grow(1.0).min_w(0.0)));
        }
        let name = row().w_full().gap(10.0).center_y().child(th.ic("file", 18.0)).child(text(x.path.clone()).font(UI).color(th.text).truncate().grow(1.0).min_w(0.0));
        let picks = row().w_full().gap(8.0).child(pick("mine", tr("Keep this one"), Pick::Mine)).child(pick("theirs", tr("Keep the other"), Pick::Theirs)).child(pick("both", tr("Keep both"), Pick::Both));
        let mut card = col().key(format!("clash:{}", x.path)).w_full().py(12.0).gap(10.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(name);
        if !x.diff.is_empty() {
            card = card.child(lines);
        }
        c = c.child(card.child(picks));
    }
    c
}

pub fn open_page(a: &mut App, tx: &mut Tx) {
    a.open(View::Sync, false, tx);
}

pub fn resolve(root: &Path, other: Option<&Path>, state: &Path, rel: &str, pick: Pick, before: Before) -> io::Result<Vec<PathBuf>> {
    let shared = other.map(|o| Shared::open(o, password(root)?.as_deref())).transpose()?;
    let held = state.join("clash").join(rel);
    let theirs = fs::read(&held)?;
    let full = root.join(rel);
    let mut changed = Vec::new();
    let keep = match pick {
        Pick::Mine => fs::read(&full)?,
        Pick::Theirs => {
            before(rel);
            write(&full, &theirs)?;
            changed.push(full.clone());
            theirs
        }
        Pick::Both => {
            let (stem, ext) = rel.rsplit_once('.').filter(|x| !x.1.contains('/')).map_or((rel, String::new()), |(s, e)| (s, format!(".{e}")));
            let copy = (1..).map(|n| format!("{stem} (other version{}){ext}", if n == 1 { String::new() } else { format!(" {n}") })).find(|c| !root.join(c).exists()).unwrap_or_default();
            write(&root.join(&copy), &theirs)?;
            changed.push(root.join(&copy));
            if let Some(o) = &shared {
                o.write(&copy, &theirs)?;
                write(&state.join("base").join(&copy), &theirs)?;
            }
            fs::read(&full)?
        }
    };
    if let Some(o) = &shared {
        o.write(rel, &keep)?;
        write(&state.join("base").join(rel), &keep)?;
    }
    remove(&held)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, text: &str) {
        write(&root.join(rel), text.as_bytes()).unwrap();
    }

    fn got(root: &Path, rel: &str) -> String {
        fs::read_to_string(root.join(rel)).unwrap_or_default()
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mike-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn two_folders_meet_and_nothing_edited_is_lost() {
        let d = scratch("folder");
        let (a, b, s) = (d.join("a"), d.join("b"), d.join("s"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        put(&a, "n.md", "one\ntwo\nthree\n");
        put(&a, "gone.md", "old\n");
        let run = || folder(&a, &b, &s, None, &mut |_| {}).unwrap();
        assert_eq!(run().sent, 2);
        put(&a, "n.md", "ONE\ntwo\nthree\n");
        put(&b, "n.md", "one\ntwo\nTHREE\n");
        fs::remove_file(a.join("gone.md")).unwrap();
        put(&b, "gone.md", "edited there\n");
        assert!(run().clashes.is_empty());
        assert_eq!((got(&a, "n.md"), got(&b, "n.md")), ("ONE\ntwo\nTHREE\n".into(), "ONE\ntwo\nTHREE\n".into()));
        assert_eq!(got(&a, "gone.md"), "edited there\n");
        put(&a, "n.md", "mine\n");
        put(&b, "n.md", "theirs\n");
        let r = run();
        assert_eq!((r.clashes.len(), got(&a, "n.md"), got(&b, "n.md")), (1, "mine\n".into(), "theirs\n".into()));
        resolve(&a, Some(&b), &s, "n.md", Pick::Both, &mut |_| {}).unwrap();
        assert_eq!((got(&a, "n (other version).md"), got(&b, "n.md")), ("theirs\n".into(), "mine\n".into()));
        let r = run();
        assert_eq!((r.clashes.len(), r.sent, r.got), (0, 0, 0));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn an_encrypted_folder_shows_nothing_and_a_wrong_password_changes_nothing() {
        let d = scratch("sealed");
        let (a, c, other, sa, sc) = (d.join("a"), d.join("c"), d.join("other"), d.join("sa"), d.join("sc"));
        for p in [&a, &c, &other] {
            fs::create_dir_all(p).unwrap();
        }
        put(&a, "Secret plan.md", "harbour\n");
        put(&a, "Sub/gone.md", "old\n");
        let run = |root: &Path, state: &Path, pass: &str| folder(root, &other, state, Some(pass), &mut |_| {});
        assert_eq!(run(&a, &sa, "pw").unwrap().sent, 2);
        let mut names = BTreeSet::new();
        walk(&other, "", &mut names).unwrap();
        assert_eq!(names.len(), 3);
        for n in &names {
            let bytes = fs::read(other.join(n)).unwrap();
            assert!(!n.contains("Secret") && !bytes.windows(7).any(|w| w == b"harbour" || w == b"Secret "));
        }
        assert!(run(&c, &sc, "no").is_err());
        assert!(folder(&c, &other, &sc, None, &mut |_| {}).is_err());
        assert!(got(&c, "Secret plan.md").is_empty() && !sc.exists());
        assert_eq!(run(&c, &sc, "pw").unwrap().got, 2);
        assert_eq!((got(&c, "Secret plan.md"), got(&c, "Sub/gone.md")), ("harbour\n".into(), "old\n".into()));
        fs::remove_file(a.join("Sub/gone.md")).unwrap();
        assert_eq!(run(&a, &sa, "pw").unwrap().sent, 1);
        assert_eq!(run(&c, &sc, "pw").unwrap().got, 1);
        assert!(!c.join("Sub/gone.md").exists());
        put(&a, "Secret plan.md", "from a\n");
        put(&c, "Secret plan.md", "from c\n");
        run(&a, &sa, "pw").unwrap();
        let r = run(&c, &sc, "pw").unwrap();
        assert_eq!((r.clashes.len(), got(&c, "Secret plan.md")), (1, "from c\n".into()));
        assert_eq!(Shared::open(&other, Some("pw")).unwrap().read("Secret plan.md").unwrap().unwrap(), b"from a\n");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_git_clash_keeps_both_sides_until_one_is_picked() {
        let d = scratch("git");
        let (hub, a, b, s) = (d.join("hub"), d.join("a"), d.join("b"), d.join("s"));
        fs::create_dir_all(&hub).unwrap();
        git(&hub, &["init", "-q", "--bare", "-b", "main"]).unwrap();
        for r in [&a, &b] {
            git(&d, &["clone", "-q", "hub", &r.to_string_lossy()]).unwrap();
            git(r, &["config", "user.name", "t"]).unwrap();
            git(r, &["config", "user.email", "t@example.invalid"]).unwrap();
        }
        let run = |r: &Path| {
            let _ = git(r, &["fetch", "-q"]);
            let out = git_join(r, &s.join(r.file_name().unwrap()), &mut |_| {}).unwrap();
            if out.clashes.is_empty() {
                git(r, &["push", "-q", "-u", "origin", "HEAD"]).unwrap();
            }
            out
        };
        put(&a, "n.md", "start\n");
        run(&a);
        run(&b);
        assert_eq!(got(&b, "n.md"), "start\n");
        put(&a, "n.md", "from a\n");
        put(&b, "n.md", "from b\n");
        run(&a);
        let r = run(&b);
        assert_eq!((r.clashes.len(), got(&b, "n.md")), (1, "from b\n".into()));
        resolve(&b, None, &s.join("b"), "n.md", Pick::Theirs, &mut |_| {}).unwrap();
        assert_eq!(got(&b, "n.md"), "from a\n");
        assert!(run(&b).clashes.is_empty());
        put(&a, "m.md", "1\n2\n3\n4\n5\n");
        run(&a);
        run(&b);
        put(&a, "m.md", "a\n2\n3\n4\n5\n");
        put(&b, "m.md", "b\n2\n3\n4\n5\n");
        run(&a);
        assert_eq!(run(&b).clashes.len(), 1);
        put(&a, "m.md", "a\n2\n3\n4\nlater\n");
        run(&a);
        assert_eq!(run(&b).clashes.len(), 1);
        assert_eq!(got(&b, "m.md"), "b\n2\n3\n4\nlater\n");
        resolve(&b, None, &s.join("b"), "m.md", Pick::Theirs, &mut |_| {}).unwrap();
        assert_eq!(got(&b, "m.md"), "a\n2\n3\n4\nlater\n");
        fs::remove_dir_all(d).unwrap();
    }
}
