use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::md::{self, Ink, Kind, R};

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Null,
    Text(String),
    Num(f64),
    Bool(bool),
    List(Vec<String>),
}

impl Val {
    pub fn show(&self) -> String {
        match self {
            Val::Null => String::new(),
            Val::Text(s) => s.clone(),
            Val::Num(n) => n.to_string(),
            Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
            Val::List(l) => l.join(", "),
        }
    }

    pub fn items(&self) -> Vec<String> {
        match self {
            Val::List(l) => l.clone(),
            Val::Null => Vec::new(),
            v => vec![v.show()],
        }
    }

    pub fn parse(s: &str) -> Val {
        let s = s.trim();
        match s {
            "" | "null" | "~" => return Val::Null,
            "true" => return Val::Bool(true),
            "false" => return Val::Bool(false),
            _ => {}
        }
        if let Some(b) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')).filter(|x| !x.starts_with('[')) {
            return Val::List(b.split(',').map(unquote).filter(|x| !x.is_empty()).collect());
        }
        if s.starts_with(|c: char| c.is_ascii_digit() || c == '-')
            && let Ok(n) = s.parse()
        {
            return Val::Num(n);
        }
        Val::Text(unquote(s))
    }

    fn yaml(&self) -> String {
        match self {
            Val::Null => String::new(),
            Val::Num(n) => format!(" {n}"),
            Val::Bool(b) => format!(" {b}"),
            Val::Text(s) => format!(" {}", quote(s)),
            Val::List(l) => l.iter().map(|x| format!("\n  - {}", quote(x))).collect(),
        }
    }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() > 1 && s.starts_with('"') && s.ends_with('"') {
        return s[1..s.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if s.len() > 1 && s.starts_with('\'') && s.ends_with('\'') {
        return s[1..s.len() - 1].replace("''", "'");
    }
    s.to_string()
}

fn quote(s: &str) -> String {
    let odd = s.is_empty()
        || s.trim() != s
        || s.starts_with(['[', '{', '#', '&', '*', '!', '|', '>', '%', '@', '`', '"', '\'', '-', '?', ':', ','])
        || s.contains(": ")
        || s.contains(" #")
        || s.ends_with(':')
        || s.contains('\n')
        || matches!(s, "true" | "false" | "null" | "yes" | "no" | "~")
        || s.parse::<f64>().is_ok();
    if odd { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")) } else { s.to_string() }
}

pub fn props(t: &str) -> Vec<(String, Val)> {
    let end = md::front(t);
    if end == 0 {
        return Vec::new();
    }
    let mut v: Vec<(String, Val)> = Vec::new();
    for l in t[4..end].lines() {
        if l.trim_end() == "---" {
            break;
        }
        let tr = l.trim();
        if let Some(x) = tr.strip_prefix("- ").or_else(|| (tr == "-").then_some("")) {
            if let Some((_, last)) = v.last_mut() {
                match last {
                    Val::List(a) => a.push(unquote(x)),
                    Val::Null => *last = Val::List(vec![unquote(x)]),
                    _ => {}
                }
            }
            continue;
        }
        if l.starts_with([' ', '\t', '#']) {
            continue;
        }
        if let Some((k, x)) = l.split_once(':') {
            v.push((unquote(k), Val::parse(x)));
        }
    }
    v
}

fn prop_span(t: &str, key: &str) -> Option<R> {
    let end = md::front(t);
    let mut i = 4;
    let mut hit: Option<usize> = None;
    if end == 0 {
        return None;
    }
    for l in t[4..end].split_inclusive('\n') {
        let top = !l.starts_with([' ', '\t', '-']) && !l.trim().is_empty() || l.trim_end() == "---";
        if let Some(s) = hit
            && top
        {
            return Some(s..i);
        }
        if hit.is_none() && top && l.split_once(':').is_some_and(|(k, _)| unquote(k) == key) {
            hit = Some(i);
        }
        i += l.len();
    }
    None
}

pub fn set_prop(t: &str, key: &str, val: Option<&Val>) -> String {
    let line = val.map(|v| format!("{}:{}\n", quote(key), v.yaml())).unwrap_or_default();
    let mut o = t.to_string();
    if let Some(r) = prop_span(t, key) {
        o.replace_range(r, &line);
        let e = md::front(&o);
        if e > 0 && o[4..e].trim_end().trim_end_matches('-').trim().is_empty() {
            o.replace_range(..e, "");
        }
    } else if val.is_some() {
        let e = md::front(t);
        if e == 0 {
            o.insert_str(0, &format!("---\n{line}---\n"));
        } else {
            let at = t[..e].trim_end().rfind("---").unwrap_or(4);
            o.insert_str(at, &line);
        }
    }
    o
}

pub fn retype(t: &str, key: &str, v: &Val, kind: &str) -> Option<String> {
    let text = v.show();
    let new = match kind {
        "Number" => Val::Num(text.trim().parse().ok()?),
        "Checkbox" => Val::Bool(match text.to_lowercase().as_str() {
            "yes" | "true" => true,
            "no" | "false" | "" => false,
            _ => return None,
        }),
        "List" => Val::List(match v {
            Val::List(l) => l.clone(),
            _ => text.split(',').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect(),
        }),
        _ => Val::Text(text),
    };
    (new != *v).then(|| set_prop(t, key, Some(&new)))
}

pub fn rename_prop(t: &str, key: &str, to: &str) -> String {
    let Some(r) = prop_span(t, key) else { return t.to_string() };
    let Some(c) = t[r.clone()].find(':') else { return t.to_string() };
    let mut o = t.to_string();
    o.replace_range(r.start..r.start + c, &quote(to));
    o
}

#[derive(Clone, Debug)]
pub struct LinkRef {
    pub at: R,
    pub dest: R,
    pub target: Box<str>,
    pub sub: Box<str>,
    pub embed: bool,
    pub md: bool,
}

#[derive(Clone, Debug)]
pub struct Head {
    pub level: u8,
    pub text: Box<str>,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub at: usize,
    pub state: u8,
    pub text: Box<str>,
    pub due: Box<str>,
    pub rank: i8,
    pub remind: Option<jiff::civil::DateTime>,
}

impl Task {
    pub fn done(&self) -> bool {
        matches!(self.state, b'x' | b'X' | b'-')
    }
}

#[derive(Debug)]
pub struct Note {
    pub path: Arc<str>,
    pub title: Box<str>,
    pub text: Arc<str>,
    pub body: usize,
    pub mtime: i64,
    pub ctime: i64,
    pub links: Vec<LinkRef>,
    pub tags: Vec<Box<str>>,
    pub heads: Vec<Head>,
    pub tasks: Vec<Task>,
    pub props: Vec<(String, Val)>,
}

pub fn stem(p: &str) -> &str {
    let f = p.rsplit('/').next().unwrap_or(p);
    f.strip_suffix(".md").unwrap_or(f)
}

pub fn dir(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}

pub fn join(d: &str, f: &str) -> String {
    if d.is_empty() { f.to_string() } else { format!("{d}/{f}") }
}

pub fn unesc(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(x) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            o.push(x);
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(o).unwrap_or_else(|_| s.to_string())
}

pub fn date_in(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let w = &b[i..i + 10];
        let ok = w.iter().enumerate().all(|(j, c)| if j == 4 || j == 7 { *c == b'-' } else { c.is_ascii_digit() });
        ok.then(|| &s[i..i + 10])
    })
}

fn task(t: &str, b: &md::Block) -> Task {
    let raw = t[b.mark..b.at.end].get(3..).unwrap_or("").trim();
    let mut text = raw;
    for m in ["📅", "🔁", "⏫", "🔺", "🔼", "🔽", "✅", "⏳", "🛫", "➕", "[due::", "⏰", "(@"] {
        if let Some(i) = text.find(m) {
            text = &text[..i];
        }
    }
    let due = ["📅", "[due::", "due:", "@"].iter().find_map(|m| raw.find(m).and_then(|i| date_in(&raw[i..]))).unwrap_or("");
    let rank = if raw.contains('⏫') || raw.contains('🔺') { 2 } else if raw.contains('🔼') { 1 } else if raw.contains('🔽') { -1 } else { 0 };
    Task { at: b.mark + 1, state: b.task.unwrap_or(b' '), text: md::plain(text.trim()).into(), due: due.into(), rank, remind: crate::remind::in_line(raw) }
}

pub fn parse(path: Arc<str>, text: Arc<str>, mtime: i64, ctime: i64) -> Note {
    let t = &*text;
    if crate::lock::sealed(t) {
        return Note { title: stem(&path).into(), body: t.len(), path, mtime, ctime, links: Vec::new(), tags: Vec::new(), heads: Vec::new(), tasks: Vec::new(), props: Vec::new(), text };
    }
    let body = md::front(t);
    let props = props(t);
    let (mut links, mut tags, mut heads, mut tasks) = (Vec::new(), Vec::<Box<str>>::new(), Vec::new(), Vec::new());
    for (k, v) in &props {
        if k == "tags" || k == "tag" {
            for x in v.items() {
                tags.extend(x.split([',', ' ']).map(|x| x.trim_start_matches('#')).filter(|x| !x.is_empty()).map(Box::from));
            }
        }
    }
    let mut toks = Vec::new();
    if body > 0 {
        let mut i = 0;
        while let Some(p) = t[i..body].find("[[") {
            let Some(e) = t[i + p..body].find("]]") else { break };
            md::inline(t, i + p..i + p + e + 2, &mut toks);
            i += p + e + 2;
        }
    }
    for b in md::blocks(t, body) {
        match b.kind {
            Kind::Code | Kind::Math | Kind::Comment | Kind::Blank | Kind::Rule => continue,
            Kind::Head(n) => heads.push(Head { level: n, text: md::plain(t[b.mark..b.at.end].trim().trim_end_matches('#').trim_end()).into() }),
            Kind::Item if b.task.is_some() => tasks.push(task(t, &b)),
            _ => {}
        }
        let mut i = b.at.start;
        for l in t[b.at.clone()].split_inclusive('\n') {
            md::inline(t, i..i + l.trim_end_matches('\n').len(), &mut toks);
            i += l.len();
        }
    }
    for k in toks {
        match k.ink {
            Ink::Tag => {
                let s = &t[k.body];
                if !tags.iter().any(|x| **x == *s) {
                    tags.push(s.into());
                }
            }
            Ink::Wiki | Ink::Link => {
                let d = &t[k.dest.clone()];
                if k.ink == Ink::Link && (d.contains("://") || d.starts_with("mailto:") || d.is_empty()) {
                    continue;
                }
                let h = d.find('#').unwrap_or(d.len());
                let dest = k.dest.start..k.dest.start + d[..h].trim_end().len();
                let raw = t[dest.clone()].trim_matches(['<', '>']);
                let target = if k.ink == Ink::Link { unesc(raw) } else { raw.trim().to_string() };
                links.push(LinkRef {
                    at: k.at.clone(),
                    dest,
                    target: target.into(),
                    sub: d.get(h + 1..).unwrap_or("").into(),
                    embed: t.as_bytes()[k.at.start] == b'!',
                    md: k.ink == Ink::Link,
                });
            }
            _ => {}
        }
    }
    let title = props
        .iter()
        .find(|p| p.0 == "title")
        .map(|p| p.1.show())
        .filter(|s| !s.is_empty())
        .or_else(|| heads.first().filter(|h| h.level == 1).map(|h| h.text.to_string()))
        .unwrap_or_else(|| stem(&path).to_string());
    Note { title: title.into(), path, body, mtime, ctime, links, tags, heads, tasks, props, text }
}

impl Note {
    pub fn prop(&self, k: &str) -> Option<&Val> {
        self.props.iter().find(|p| p.0.eq_ignore_ascii_case(k)).map(|p| &p.1)
    }

    fn aliases(&self) -> Vec<String> {
        self.prop("aliases").or_else(|| self.prop("alias")).map(Val::items).unwrap_or_default()
    }

    pub fn has_tag(&self, q: &str) -> bool {
        self.tags.iter().any(|t| t.eq_ignore_ascii_case(q) || (t.len() > q.len() && t.as_bytes()[q.len()] == b'/' && t.is_char_boundary(q.len()) && t[..q.len()].eq_ignore_ascii_case(q)))
    }

    pub fn icon(&self) -> String {
        self.prop("icon").map(Val::show).unwrap_or_default()
    }

    pub fn body(&self) -> &str {
        &self.text[self.body..]
    }

    pub fn line_at(&self, at: usize) -> &str {
        let s = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let e = self.text[at..].find('\n').map_or(self.text.len(), |i| at + i);
        self.text[s..e].trim()
    }
}

#[derive(Default, Clone)]
pub struct Index {
    pub notes: Vec<Arc<Note>>,
    pub ids: Arc<HashMap<Arc<str>, u32>>,
    pub names: Arc<HashMap<String, Vec<u32>>>,
    pub back: Arc<Vec<Vec<(u32, u32)>>>,
    pub tags: Arc<BTreeMap<Box<str>, u32>>,
    pub files: Arc<Vec<Arc<str>>>,
    pub file_names: Arc<HashMap<String, u32>>,
    pub dirs: Arc<Vec<Arc<str>>>,
    pub rev: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Note(u32),
    File(u32),
}

impl Index {
    pub fn build(notes: Vec<Arc<Note>>, files: Vec<Arc<str>>, dirs: Vec<Arc<str>>, rev: u64) -> Self {
        let mut ids = HashMap::with_capacity(notes.len());
        let mut names: HashMap<String, Vec<u32>> = HashMap::with_capacity(notes.len());
        let mut tags = BTreeMap::new();
        for (i, n) in notes.iter().enumerate() {
            ids.insert(n.path.clone(), i as u32);
            names.entry(stem(&n.path).to_lowercase()).or_default().push(i as u32);
            for t in &n.tags {
                *tags.entry(t.clone()).or_default() += 1;
            }
        }
        for (i, n) in notes.iter().enumerate() {
            for a in n.aliases() {
                let e = names.entry(a.to_lowercase()).or_default();
                if e.is_empty() {
                    e.push(i as u32);
                }
            }
        }
        let mut file_names = HashMap::with_capacity(files.len());
        for (i, f) in files.iter().enumerate() {
            file_names.entry(stem(f).to_lowercase()).or_insert(i as u32);
        }
        let mut x = Index { ids: ids.into(), names: names.into(), tags: tags.into(), files: files.into(), file_names: file_names.into(), dirs: dirs.into(), notes, rev, ..Default::default() };
        let mut back = vec![Vec::new(); x.notes.len()];
        for i in 0..x.notes.len() as u32 {
            x.aims(i).for_each(|(t, j)| back[t as usize].push((i, j)));
        }
        x.back = back.into();
        x
    }

    fn aims(&self, i: u32) -> impl Iterator<Item = (u32, u32)> {
        let n = &self.notes[i as usize];
        n.links.iter().zip(0..).filter_map(move |(l, j)| match self.resolve(&n.path, l) {
            Some(Hit::Note(t)) if t != i => Some((t, j)),
            _ => None,
        })
    }

    pub fn patch(&self, new: &[(u32, Arc<Note>)], rev: u64) -> Option<Self> {
        let mut x = Index { rev, ..self.clone() };
        for (i, n) in new {
            let old = std::mem::replace(&mut x.notes[*i as usize], n.clone());
            if old.path != n.path || old.aliases() != n.aliases() {
                return None;
            }
            if old.tags != n.tags {
                let tags = Arc::make_mut(&mut x.tags);
                for t in &old.tags {
                    if let Some(c) = tags.get_mut(t) {
                        *c -= 1;
                    }
                }
                for t in &n.tags {
                    *tags.entry(t.clone()).or_default() += 1;
                }
                tags.retain(|_, c| *c > 0);
            }
            if !old.links.iter().map(|l| (&l.target, l.md)).eq(n.links.iter().map(|l| (&l.target, l.md))) {
                let (was, now): (Vec<_>, Vec<_>) = (self.aims(*i).collect(), x.aims(*i).collect());
                let back = Arc::make_mut(&mut x.back);
                for (t, _) in was {
                    back[t as usize].retain(|b| b.0 != *i);
                }
                for (t, j) in now {
                    let b = &mut back[t as usize];
                    let at = b.partition_point(|b| *b < (*i, j));
                    b.insert(at, (*i, j));
                }
            }
        }
        Some(x)
    }

    pub fn get(&self, p: &str) -> Option<&Arc<Note>> {
        self.ids.get(p).map(|i| &self.notes[*i as usize])
    }

    pub fn resolve(&self, from: &str, l: &LinkRef) -> Option<Hit> {
        self.find(from, &l.target, l.md)
    }

    pub fn find(&self, from: &str, target: &str, md: bool) -> Option<Hit> {
        if target.is_empty() {
            return self.ids.get(from).map(|i| Hit::Note(*i));
        }
        if md || target.starts_with("./") || target.starts_with("../") {
            let mut parts: Vec<&str> = if target.starts_with('/') { vec![] } else { dir(from).split('/').filter(|x| !x.is_empty()).collect() };
            for p in target.split('/') {
                match p {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    p => parts.push(p),
                }
            }
            let p = parts.join("/");
            if let Some(i) = self.ids.get(p.as_str()).or_else(|| self.ids.get(format!("{p}.md").as_str())) {
                return Some(Hit::Note(*i));
            }
            if let Ok(i) = self.files.binary_search_by(|f| (**f).cmp(&p)) {
                return Some(Hit::File(i as u32));
            }
        }
        let t = target.trim_start_matches('/').to_lowercase();
        let t = t.strip_suffix(".md").unwrap_or(&t);
        let name = t.rsplit('/').next().unwrap_or(t);
        if let Some(v) = self.names.get(name) {
            let ok = |i: &&u32| {
                !t.contains('/') || {
                    let p = self.notes[**i as usize].path.to_lowercase();
                    let p = p.strip_suffix(".md").unwrap_or(&p);
                    p == t || (p.ends_with(t) && p.as_bytes()[p.len() - t.len() - 1] == b'/')
                }
            };
            let d = dir(from);
            if let Some(i) = v.iter().filter(ok).min_by_key(|i| {
                let p = &self.notes[**i as usize].path;
                (dir(p) != d, p.matches('/').count(), p.len())
            }) {
                return Some(Hit::Note(*i));
            }
        }
        let i = *self.file_names.get(name)?;
        if t.contains('/') && !self.files[i as usize].to_lowercase().ends_with(t) {
            return self.files.iter().position(|f| f.to_lowercase().ends_with(t)).map(|i| Hit::File(i as u32));
        }
        Some(Hit::File(i))
    }

    pub fn link_name(&self, to: &str) -> String {
        let s = stem(to);
        let same = self.names.get(&s.to_lowercase()).map_or(0, |v| v.iter().filter(|i| *self.notes[**i as usize].path != *to).count());
        if same > 0 { to.strip_suffix(".md").unwrap_or(to).to_string() } else { s.to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(v: &[(&str, &str)]) -> Vec<Arc<Note>> {
        v.iter().map(|(p, t)| Arc::new(parse((*p).into(), (*t).into(), 0, 0))).collect()
    }

    #[test]
    fn patched_index_equals_a_full_build() {
        let old = notes(&[("A.md", "#x #y [[B]] [[C]]"), ("B.md", "[[A]] [[C]]"), ("C.md", "#x")]);
        let new = notes(&[("A.md", "#x #z [[C]] [[C]] [[A]]"), ("B.md", "[[A]] text [[C]]"), ("C.md", "[[B]] [md](A.md)")]);
        let a = Index::build(old, Vec::new(), Vec::new(), 1).patch(&[(0, new[0].clone()), (1, new[1].clone()), (2, new[2].clone())], 2).unwrap();
        let b = Index::build(new, Vec::new(), Vec::new(), 2);
        assert_eq!((&a.back, &a.tags), (&b.back, &b.tags));
        assert_eq!(b.back[2], [(0, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn patch_gives_up_when_names_change() {
        let x = Index::build(notes(&[("A.md", "a"), ("B.md", "[[Other]]")]), Vec::new(), Vec::new(), 1);
        assert!(x.patch(&[(0, notes(&[("A.md", "---\naliases: [Other]\n---\n")])[0].clone())], 2).is_none());
    }
}

#[cfg(test)]
mod retype_tests {
    use super::{Val, retype};

    #[test]
    fn a_property_changes_type_only_when_the_value_fits() {
        let t = "---\nn: \"12\"\n---\n";
        assert_eq!(retype(t, "n", &Val::Text("12".into()), "Number").as_deref(), Some("---\nn: 12\n---\n"));
        assert_eq!(retype(t, "n", &Val::Text("soon".into()), "Number"), None);
        assert_eq!(retype(t, "n", &Val::Text("yes".into()), "Checkbox").as_deref(), Some("---\nn: true\n---\n"));
        assert_eq!(retype(t, "n", &Val::Text("a, b".into()), "List").as_deref(), Some("---\nn:\n  - a\n  - b\n---\n"));
    }
}
