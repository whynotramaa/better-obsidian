use std::sync::Arc;

use memchr::memmem;

use crate::md::{self, Ink};
use crate::note::{Index, Note, dir, stem};

pub fn all<'a>(t: &'a str, q: &'a str) -> impl Iterator<Item = usize> + 'a {
    let b = t.as_bytes();
    let n = q.as_bytes();
    let (lo, hi) = n.first().map_or((0, 0), |c| (c.to_ascii_lowercase(), c.to_ascii_uppercase()));
    memchr::memchr2_iter(lo, hi, if n.is_empty() { &[] } else { b }).filter(move |i| b.len() - i >= n.len() && b[*i..i + n.len()].eq_ignore_ascii_case(n) && t.is_char_boundary(i + n.len()))
}

pub fn has(t: &str, q: &str) -> bool {
    memmem::find(t.as_bytes(), q.as_bytes()).is_some() || all(t, q).next().is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Word(String),
    Tag(String),
    Dir(String),
    File(String),
    Prop(String, String),
    Task(bool),
    Not(Box<Term>),
}

pub fn terms(q: &str) -> Vec<Term> {
    let mut v = Vec::new();
    let mut s = q.trim();
    while !s.is_empty() {
        let mut quoted = false;
        let e = s.find(|c: char| {
            if c == '"' {
                quoted = !quoted;
            }
            c == ' ' && !quoted
        });
        let (w, rest) = s.split_at(e.unwrap_or(s.len()));
        s = rest.trim_start();
        let (not, w) = match w.strip_prefix('-') {
            Some(x) if !x.is_empty() => (true, x),
            _ => (false, w),
        };
        let clean = |x: &str| x.trim_matches('"').to_string();
        let t = if let Some(x) = w.strip_prefix("tag:").or_else(|| w.strip_prefix('#')) {
            Term::Tag(clean(x).trim_start_matches('#').into())
        } else if let Some(x) = w.strip_prefix("path:").or_else(|| w.strip_prefix("folder:")) {
            Term::Dir(clean(x))
        } else if let Some(x) = w.strip_prefix("file:") {
            Term::File(clean(x))
        } else if w == "is:todo" {
            Term::Task(false)
        } else if w == "is:done" {
            Term::Task(true)
        } else if let Some(x) = w.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            let (k, y) = x.split_once(':').unwrap_or((x, ""));
            Term::Prop(k.trim().into(), clean(y.trim()))
        } else {
            Term::Word(clean(w))
        };
        v.push(if not { Term::Not(Box::new(t)) } else { t });
    }
    v
}

pub fn test(n: &Note, t: &Term) -> bool {
    match t {
        Term::Word(w) => (!crate::lock::sealed(&n.text) && has(&n.text, w)) || has(&n.title, w) || has(&n.path, w),
        Term::Tag(x) => n.has_tag(x),
        Term::Dir(d) => has(dir(&n.path), d),
        Term::File(f) => has(stem(&n.path), f),
        Term::Prop(k, v) => n.prop(k).is_some_and(|x| v.is_empty() || x.items().iter().any(|i| has(i, v))),
        Term::Task(d) => n.tasks.iter().any(|t| t.done() == *d),
        Term::Not(t) => !test(n, t),
    }
}

pub fn fuzzy(s: &str, q: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    if let Some(p) = all(s, q).next() {
        let edge = p == 0 || !s.as_bytes()[p - 1].is_ascii_alphanumeric();
        return Some(1000 - (p as i32).min(200) - (s.len() as i32).min(300) / 4 + if edge { 300 } else { 0 } + if s.len() == q.len() { 500 } else { 0 });
    }
    let mut score = 0;
    let mut last = -2i32;
    let mut it = s.char_indices();
    for c in q.chars().filter(|c| !c.is_whitespace()) {
        let (i, _) = it.by_ref().find(|(_, x)| x.eq_ignore_ascii_case(&c))?;
        let i = i as i32;
        score += if i == last + 1 { 12 } else { -((i - last).min(10)) };
        last = i;
    }
    Some(score)
}

#[derive(Clone, Debug)]
pub struct Found {
    pub id: u32,
    pub at: Option<u32>,
    pub score: i32,
}

pub fn names(x: &Index, q: &str, max: usize) -> Vec<Found> {
    let mut v: Vec<_> = x
        .notes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let a = fuzzy(&n.title, q);
            let b = if *stem(&n.path) == *n.title { None } else { fuzzy(stem(&n.path), q) };
            a.max(b).map(|score| Found { id: i as u32, at: None, score })
        })
        .collect();
    let key = |f: &Found| (std::cmp::Reverse(f.score), std::cmp::Reverse(x.notes[f.id as usize].mtime));
    if v.len() > max {
        v.select_nth_unstable_by_key(max, key);
        v.truncate(max);
    }
    v.sort_by_key(key);
    v
}

pub fn mention(n: &Note, name: &str) -> Option<usize> {
    let mut links = Vec::new();
    md::inline(&n.text, n.body..n.text.len(), &mut links);
    links.retain(|k| matches!(k.ink, Ink::Wiki | Ink::Link | Ink::Url | Ink::Code | Ink::Math | Ink::Comment));
    all(&n.text[n.body..], name).map(|p| p + n.body).find(|p| !links.iter().any(|k| k.at.contains(p)))
}

pub fn search(x: &Index, q: &str, max: usize) -> Vec<Found> {
    let ts = terms(q);
    if ts.is_empty() {
        return Vec::new();
    }
    let word = ts.iter().find_map(|t| if let Term::Word(w) = t { Some(w.as_str()) } else { None });
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let step = x.notes.len().div_ceil(n).max(256);
    let scan = |base: usize, c: &[Arc<Note>]| {
        c.iter()
            .enumerate()
            .filter(|(_, n)| ts.iter().all(|t| test(n, t)))
            .map(|(i, n)| {
                let at = word.and_then(|w| all(&n.text[n.body..], w).next().map(|p| (p + n.body) as u32));
                Found { id: (base + i) as u32, at, score: word.map_or(0, |w| if has(&n.title, w) { 1 } else { 0 }) }
            })
            .collect::<Vec<_>>()
    };
    let mut v: Vec<Found> = if x.notes.len() <= step {
        scan(0, &x.notes)
    } else {
        std::thread::scope(|s| {
            let hs: Vec<_> = x.notes.chunks(step).enumerate().map(|(i, c)| s.spawn(move || scan(i * step, c))).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        })
    };
    v.sort_by_key(|f| (std::cmp::Reverse(f.score), std::cmp::Reverse(x.notes[f.id as usize].mtime)));
    v.truncate(max);
    v
}

#[cfg(test)]
mod mention_tests {
    use super::mention;

    #[test]
    fn a_mention_is_a_name_outside_links_and_code() {
        let n = crate::note::parse("a.md".into(), "[[Sea]] and `Sea` then Sea".into(), 0, 0);
        assert_eq!(mention(&n, "Sea"), Some(23));
        let linked = crate::note::parse("b.md".into(), "only [[Sea]] here".into(), 0, 0);
        assert_eq!(mention(&linked, "Sea"), None);
    }
}
