use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use crate::app::{App, today};
use crate::note::{Hit, Index, Note, Val, date_in, dir, stem};
use crate::vault::hash;

#[derive(Clone, Debug, PartialEq)]
pub enum Y {
    S(String),
    L(Vec<Y>),
    M(Vec<(String, Y)>),
}

impl Y {
    pub fn get(&self, k: &str) -> Option<&Y> {
        if let Y::M(m) = self { m.iter().find(|x| x.0 == k).map(|x| &x.1) } else { None }
    }

    pub fn str(&self, k: &str) -> &str {
        if let Some(Y::S(s)) = self.get(k) { s } else { "" }
    }

    pub fn list(&self, k: &str) -> &[Y] {
        if let Some(Y::L(l)) = self.get(k) { l } else { &[] }
    }

    pub fn put(&mut self, k: &str, v: Option<Y>) {
        if !matches!(self, Y::M(_)) {
            *self = Y::M(Vec::new());
        }
        let Y::M(m) = self else { return };
        match (m.iter().position(|x| x.0 == k), v) {
            (Some(i), Some(v)) => m[i].1 = v,
            (Some(i), None) => {
                m.remove(i);
            }
            (None, Some(v)) => m.push((k.into(), v)),
            _ => {}
        }
    }

    pub fn at(&mut self, k: &str, new: Y) -> &mut Y {
        if self.get(k).is_none_or(|v| std::mem::discriminant(v) != std::mem::discriminant(&new)) {
            self.put(k, Some(new));
        }
        let Y::M(m) = self else { unreachable!() };
        &mut m.iter_mut().find(|x| x.0 == k).unwrap().1
    }

    pub fn vec(&mut self) -> &mut Vec<Y> {
        if !matches!(self, Y::L(_)) {
            *self = Y::L(Vec::new());
        }
        if let Y::L(l) = self { l } else { unreachable!() }
    }
}

pub fn s(t: impl Into<String>) -> Y {
    Y::S(t.into())
}

pub fn map(v: &[(&str, &str)]) -> Y {
    Y::M(v.iter().map(|(k, v)| (k.to_string(), s(*v))).collect())
}

fn dash(l: &str) -> bool {
    l == "-" || l.starts_with("- ")
}

fn key(l: &str) -> Option<(String, &str)> {
    if let Some(q) = l.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let e = l[1..].find(q)? + 1;
        let r = l[e + 1..].strip_prefix(':')?;
        return (r.is_empty() || r.starts_with(' ')).then(|| (l[1..e].to_string(), r.trim()));
    }
    let i = l.find(": ").or_else(|| l.ends_with(':').then(|| l.len() - 1))?;
    let k = &l[..i];
    (!k.is_empty() && !k.contains(['"', '\'', '(', ')', '=', '<', '>', '!', '&', '|', '[', ']', '{', '}'])).then(|| (k.trim().to_string(), l[i + 1..].trim()))
}

fn scalar(t: &str) -> Y {
    let t = t.trim();
    if let Some(b) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')).filter(|x| !x.starts_with('[')) {
        let mut v = vec![String::new()];
        let mut q = None;
        for c in b.chars() {
            match (q, c) {
                (None, ',') => {
                    v.push(String::new());
                    continue;
                }
                (None, '"' | '\'') => q = Some(c),
                (Some(x), _) if x == c => q = None,
                _ => {}
            }
            v.last_mut().unwrap().push(c);
        }
        return Y::L(v.iter().map(|x| x.trim()).filter(|x| !x.is_empty()).map(scalar).collect());
    }
    if t == "{}" {
        return Y::M(Vec::new());
    }
    if t.len() > 1 && t.starts_with('\'') && t.ends_with('\'') {
        return s(t[1..t.len() - 1].replace("''", "'"));
    }
    if t.len() > 1 && t.starts_with('"') && t.ends_with('"') {
        let mut o = String::new();
        let mut it = t[1..t.len() - 1].chars();
        while let Some(c) = it.next() {
            o.push(match (c, if c == '\\' { it.next() } else { None }) {
                (_, Some('n')) => '\n',
                (_, Some('t')) => '\t',
                (_, Some(x)) => x,
                _ => c,
            });
        }
        return Y::S(o);
    }
    s(t)
}

fn block(l: &mut Vec<(usize, String)>, i: &mut usize) -> Option<Y> {
    let at = l[*i].0;
    if dash(&l[*i].1) {
        let mut v = Vec::new();
        while *i < l.len() && l[*i].0 == at && dash(&l[*i].1) {
            let rest = l[*i].1[1..].trim_start().to_string();
            let pad = l[*i].1.len() - rest.len();
            if rest.is_empty() {
                *i += 1;
                v.push(if *i < l.len() && l[*i].0 > at { block(l, i)? } else { s("") });
            } else if key(&rest).is_some() {
                l[*i] = (at + pad, rest);
                v.push(block(l, i)?);
            } else {
                v.push(scalar(&rest));
                *i += 1;
            }
        }
        return Some(Y::L(v));
    }
    let mut m = Vec::new();
    while *i < l.len() && l[*i].0 == at && !dash(&l[*i].1) {
        let line = l[*i].1.clone();
        let (k, rest) = key(&line)?;
        *i += 1;
        let v = match rest {
            "" if *i < l.len() && (l[*i].0 > at || l[*i].0 == at && dash(&l[*i].1)) => block(l, i)?,
            "|" | "|-" | ">" | ">-" => {
                let mut o = Vec::new();
                while *i < l.len() && l[*i].0 > at {
                    o.push(l[*i].1.clone());
                    *i += 1;
                }
                s(o.join(if rest.starts_with('|') { "\n" } else { " " }))
            }
            _ => scalar(rest),
        };
        m.push((k, v));
    }
    Some(Y::M(m))
}

pub fn read(t: &str) -> Option<Y> {
    let mut l: Vec<(usize, String)> = t.lines().map(|x| x[..cut(x)].trim_end()).filter(|x| !x.trim().is_empty() && !x.trim_start().starts_with('#') && *x != "---").map(|x| (x.len() - x.trim_start().len(), x.trim_start().to_string())).collect();
    if l.is_empty() {
        return Some(Y::M(Vec::new()));
    }
    let mut i = 0;
    let y = block(&mut l, &mut i)?;
    (i == l.len() && matches!(y, Y::M(_))).then_some(y)
}

fn cut(l: &str) -> usize {
    let mut q = None;
    let mut last = ' ';
    let mut it = l.char_indices();
    while let Some((i, c)) = it.next() {
        match q {
            Some('"') if c == '\\' => {
                it.next();
            }
            Some(x) if x == c => q = None,
            None if matches!(c, '"' | '\'') && !last.is_alphanumeric() => q = Some(c),
            None if c == '#' && last.is_whitespace() => return i,
            _ => {}
        }
        last = c;
    }
    l.len()
}

struct Spot {
    line: usize,
    item: Vec<String>,
    path: Vec<String>,
}

type Lists = HashMap<Vec<String>, Vec<String>>;

fn spots(t: &str) -> (Vec<Spot>, Lists) {
    let mut out = Vec::new();
    let mut lists: Lists = HashMap::new();
    let mut st: Vec<(usize, String, bool)> = Vec::new();
    let path = |st: &[(usize, String, bool)]| st.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
    for (line, l) in t.lines().enumerate() {
        let l = l[..cut(l)].trim_end();
        let mut b = l.trim_start();
        let mut at = l.len() - b.len();
        if b.is_empty() || b == "---" {
            continue;
        }
        let item = dash(b);
        if item {
            while st.last().is_some_and(|x| x.0 > at || x.0 == at && x.2) {
                st.pop();
            }
            let v = lists.entry(path(&st)).or_default();
            let rest = b[1..].trim_start();
            v.push(if key(rest).is_none() { rest.to_string() } else { String::new() });
            st.push((at, format!("#{}", v.len() - 1), true));
            at += b.len() - rest.len();
            b = rest;
        } else {
            while st.last().is_some_and(|x| x.0 >= at) {
                st.pop();
            }
        }
        let top = path(&st);
        if let Some((k, v)) = key(b) {
            if k == "name"
                && let Some((n, up)) = top.split_last()
                && let Some(x) = n.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()).and_then(|n| lists.get_mut(up)?.get_mut(n))
            {
                *x = v.trim_matches(['"', '\'']).to_string();
            }
            st.push((at, k, false));
        }
        let full = path(&st);
        out.push(Spot { line, item: if item { top } else { full.clone() }, path: full });
    }
    (out, lists)
}

fn moved(p: &[String], old: &Lists, new: &Lists) -> Option<Vec<String>> {
    let mut o: Vec<String> = Vec::new();
    for (i, x) in p.iter().enumerate() {
        let (Some(a), Some(b)) = (old.get(&p[..i]), new.get(&o)) else {
            o.push(x.clone());
            continue;
        };
        let n: usize = x.strip_prefix('#')?.parse().ok()?;
        let name = a.get(n)?;
        let nth = a[..n].iter().filter(|y| *y == name).count();
        let to = b.iter().enumerate().filter(|y| y.1 == name).nth(nth).map(|y| y.0);
        o.push(format!("#{}", to.or((b.len() >= a.len()).then_some(n))?));
    }
    Some(o)
}

pub fn annotate(old: &str, new: &str) -> String {
    let (a, la) = spots(old);
    let (b, lb) = spots(new);
    let mut lines: Vec<(Vec<String>, String)> = new.lines().map(|l| (Vec::new(), l.to_string())).collect();
    let mut end = Vec::new();
    let mut next = a.iter().peekable();
    for (i, l) in old.lines().enumerate() {
        while next.peek().is_some_and(|s| s.line < i) {
            next.next();
        }
        let c = cut(l);
        if c == l.len() {
            continue;
        }
        let note = l[c..].trim_end();
        let above = l[..c].trim().is_empty();
        let Some(s) = next.peek() else {
            end.push(note.to_string());
            continue;
        };
        let Some(mut p) = moved(if above { &s.item } else { &s.path }, &la, &lb) else { continue };
        let to = loop {
            if let Some(x) = b.iter().find(|x| x.item == p || x.path == p) {
                break x.line;
            }
            if p.pop().is_none() {
                break 0;
            }
        };
        match lines.get_mut(to) {
            Some(x) if above || cut(&x.1) < x.1.len() => {
                let pad = x.1.len() - x.1.trim_start().len();
                x.0.push(format!("{}{note}", " ".repeat(pad)));
            }
            Some(x) => x.1.push_str(&format!(" {note}")),
            None => end.push(note.to_string()),
        }
    }
    let mut o = String::new();
    for l in lines.into_iter().flat_map(|(n, l)| n.into_iter().chain([l])).chain(end) {
        o.push_str(&l);
        o.push('\n');
    }
    o
}

fn quote(t: &str) -> String {
    let odd = t.is_empty() || t.trim() != t || !t.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '(' | '/' | '.')) || t.contains(": ") || t.contains(" #") || t.ends_with(':');
    if t.contains('\n') {
        format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
    } else if odd {
        format!("'{}'", t.replace('\'', "''"))
    } else {
        t.into()
    }
}

pub fn write(y: &Y) -> String {
    let mut o = String::new();
    emit(y, 0, &mut o);
    o
}

fn emit(y: &Y, ind: usize, o: &mut String) {
    let pad = " ".repeat(ind);
    match y {
        Y::S(t) => o.push_str(&format!("{pad}{}\n", quote(t))),
        Y::M(m) => {
            for (k, v) in m {
                let k = if key(&format!("{k}:")).is_some() { k.clone() } else { quote(k) };
                match v {
                    Y::S(t) if t.is_empty() => o.push_str(&format!("{pad}{k}:\n")),
                    Y::S(t) => o.push_str(&format!("{pad}{k}: {}\n", quote(t))),
                    Y::L(l) if l.is_empty() => o.push_str(&format!("{pad}{k}: []\n")),
                    Y::M(l) if l.is_empty() => o.push_str(&format!("{pad}{k}: {{}}\n")),
                    _ => {
                        o.push_str(&format!("{pad}{k}:\n"));
                        emit(v, ind + 2, o);
                    }
                }
            }
        }
        Y::L(l) => {
            for v in l {
                let mut x = String::new();
                emit(v, ind + 2, &mut x);
                o.push_str(&format!("{pad}- {}", x.trim_start()));
                if x.trim().is_empty() {
                    o.push('\n');
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum Ex {
    Lit(Val),
    Id(String),
    Dot(Box<Ex>, String),
    Call(Box<Ex>, Vec<Ex>),
    Idx(Box<Ex>, Box<Ex>),
    Not(Box<Ex>),
    Neg(Box<Ex>),
    Bin(&'static str, Box<Ex>, Box<Ex>),
    Arr(Vec<Ex>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Id(String),
    Op(&'static str),
}

const OPS: [&str; 22] = ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "+", "-", "*", "/", "%", "(", ")", "[", "]", ",", ".", "=", ":"];

fn lex(t: &str) -> Option<Vec<Tok>> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let r = &t[i..];
        let c = r.chars().next()?;
        if c.is_whitespace() {
            i += c.len_utf8();
        } else if c.is_ascii_digit() {
            let n = r.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(r.len());
            v.push(Tok::Num(r[..n].parse().ok()?));
            i += n;
        } else if c == '"' || c == '\'' {
            let mut o = String::new();
            let mut it = r.char_indices().skip(1);
            loop {
                let (j, x) = it.next()?;
                if x == c {
                    i += j + 1;
                    break;
                }
                o.push(if x == '\\' { it.next()?.1 } else { x });
            }
            v.push(Tok::Str(o));
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let n = r.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').unwrap_or(r.len());
            v.push(Tok::Id(r[..n].into()));
            i += n;
        } else {
            let o = OPS.iter().find(|o| r.starts_with(**o))?;
            v.push(Tok::Op(o));
            i += o.len();
        }
    }
    Some(v)
}

struct Par(Vec<Tok>, usize);

impl Par {
    fn eat(&mut self, o: &str) -> bool {
        let y = matches!(self.0.get(self.1), Some(Tok::Op(x)) if *x == o);
        self.1 += y as usize;
        y
    }

    fn args(&mut self, end: &str) -> Option<Vec<Ex>> {
        let mut v = Vec::new();
        while !self.eat(end) {
            if !v.is_empty() && !self.eat(",") {
                return None;
            }
            v.push(self.bin(0)?);
        }
        Some(v)
    }

    fn bin(&mut self, min: u8) -> Option<Ex> {
        let mut l = self.unary()?;
        while let Some(Tok::Op(o)) = self.0.get(self.1).cloned() {
            let p = match o {
                "||" => 1,
                "&&" => 2,
                "==" | "!=" => 3,
                "<" | ">" | "<=" | ">=" => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                _ => break,
            };
            if p <= min {
                break;
            }
            self.1 += 1;
            l = Ex::Bin(o, Box::new(l), Box::new(self.bin(p)?));
        }
        Some(l)
    }

    fn unary(&mut self) -> Option<Ex> {
        if self.eat("!") {
            return Some(Ex::Not(Box::new(self.unary()?)));
        }
        if self.eat("-") {
            return Some(Ex::Neg(Box::new(self.unary()?)));
        }
        let t = self.0.get(self.1).cloned()?;
        self.1 += 1;
        let mut e = match t {
            Tok::Num(n) => Ex::Lit(Val::Num(n)),
            Tok::Str(s) => Ex::Lit(Val::Text(s)),
            Tok::Id(s) => match s.as_str() {
                "true" => Ex::Lit(Val::Bool(true)),
                "false" => Ex::Lit(Val::Bool(false)),
                "null" => Ex::Lit(Val::Null),
                _ => Ex::Id(s),
            },
            Tok::Op("(") => {
                let e = self.bin(0)?;
                if !self.eat(")") {
                    return None;
                }
                e
            }
            Tok::Op("[") => Ex::Arr(self.args("]")?),
            _ => return None,
        };
        loop {
            if self.eat(".") {
                let Some(Tok::Id(n)) = self.0.get(self.1).cloned() else { return None };
                self.1 += 1;
                e = Ex::Dot(Box::new(e), n);
            } else if self.eat("(") {
                e = Ex::Call(Box::new(e), self.args(")")?);
            } else if self.eat("[") {
                let i = self.bin(0)?;
                if !self.eat("]") {
                    return None;
                }
                e = Ex::Idx(Box::new(e), Box::new(i));
            } else {
                return Some(e);
            }
        }
    }
}

pub fn expr(t: &str) -> Option<Ex> {
    let mut p = Par(lex(t)?, 0);
    let e = p.bin(0)?;
    (p.1 == p.0.len()).then_some(e)
}

#[derive(Clone, Debug)]
pub enum Filt {
    All(Vec<Filt>),
    Any(Vec<Filt>),
    Not(Vec<Filt>),
    Is(Ex),
}

fn filt(y: Option<&Y>, bad: &mut Vec<String>) -> Option<Filt> {
    match y? {
        Y::S(t) if t.is_empty() => None,
        Y::S(t) => match expr(t) {
            Some(e) => Some(Filt::Is(e)),
            None => {
                bad.push(t.clone());
                None
            }
        },
        Y::L(l) => Some(Filt::All(l.iter().filter_map(|x| filt(Some(x), bad)).collect())),
        Y::M(m) => {
            let mut v: Vec<Filt> = Vec::new();
            for (k, x) in m {
                let l: Vec<Filt> = match x {
                    Y::L(l) => l.iter().filter_map(|x| filt(Some(x), bad)).collect(),
                    _ => filt(Some(x), bad).into_iter().collect(),
                };
                if l.is_empty() {
                    continue;
                }
                v.push(match k.as_str() {
                    "or" => Filt::Any(l),
                    "not" => Filt::Not(l),
                    _ => Filt::All(l),
                });
            }
            (!v.is_empty()).then_some(Filt::All(v))
        }
    }
}

#[derive(Debug, Default)]
pub struct Look {
    pub kind: String,
    pub name: String,
    pub cols: Vec<String>,
    pub sort: Vec<(String, bool)>,
    pub group: Option<(String, bool)>,
    pub sums: Vec<(String, String)>,
    pub limit: usize,
    pub filt: Option<Filt>,
}

#[derive(Debug)]
pub struct Def {
    pub y: Y,
    pub looks: Vec<Look>,
    pub filt: Option<Filt>,
    pub forms: Vec<(String, Option<Ex>)>,
    pub bad: Vec<String>,
    pub hash: u64,
}

pub fn full(p: &str) -> String {
    if ["file.", "note.", "formula."].iter().any(|x| p.starts_with(x)) { p.into() } else { format!("note.{p}") }
}

fn dir_desc(y: &Y) -> bool {
    y.str("direction").eq_ignore_ascii_case("desc")
}

impl Def {
    pub fn new(t: &str) -> Option<Def> {
        let y = read(t)?;
        let mut bad = Vec::new();
        let filt_ = filt(y.get("filters"), &mut bad);
        let mut forms = Vec::new();
        if let Some(Y::M(m)) = y.get("formulas") {
            for (k, v) in m {
                if let Y::S(t) = v {
                    let e = expr(t);
                    if e.is_none() {
                        bad.push(t.clone());
                    }
                    forms.push((k.clone(), e));
                }
            }
        }
        let mut looks: Vec<Look> = y
            .list("views")
            .iter()
            .map(|v| Look {
                kind: v.str("type").to_string(),
                name: v.str("name").to_string(),
                cols: v.list("order").iter().filter_map(|c| if let Y::S(c) = c { Some(full(c)) } else { None }).collect(),
                sort: v.list("sort").iter().filter(|x| !x.str("property").is_empty()).map(|x| (full(x.str("property")), dir_desc(x))).collect(),
                group: match v.get("groupBy") {
                    Some(Y::S(g)) if !g.is_empty() => Some((full(g), false)),
                    Some(m) if !m.str("property").is_empty() => Some((full(m.str("property")), dir_desc(m))),
                    _ => None,
                },
                sums: if let Some(Y::M(m)) = v.get("summaries") { m.iter().filter_map(|(k, v)| if let Y::S(v) = v { Some((full(k), v.clone())) } else { None }).collect() } else { Vec::new() },
                limit: v.str("limit").parse().unwrap_or(usize::MAX),
                filt: filt(v.get("filters"), &mut bad),
            })
            .collect();
        if looks.is_empty() {
            looks.push(Look { kind: "table".into(), name: "Table".into(), limit: usize::MAX, ..Look::default() });
        }
        for l in &mut looks {
            if l.name.is_empty() {
                l.name = crate::app::cap(&l.kind);
            }
        }
        Some(Def { y, looks, filt: filt_, forms, bad, hash: hash(t) })
    }

    pub fn mike(&self, k: &str) -> Option<&Y> {
        self.y.get("mike")?.get(k)
    }

    pub fn named(&self, k: &str) -> &str {
        match self.mike(k) {
            Some(Y::S(t)) => t,
            _ => "",
        }
    }

    pub fn col(&self, p: &str) -> Option<&Y> {
        self.mike("columns")?.get(p.strip_prefix("note.").unwrap_or(p))
    }

    pub fn kind(&self, p: &str) -> &str {
        self.col(p).map_or("", |c| c.str("type"))
    }

    pub fn fixed(&self, p: &str) -> bool {
        matches!(self.kind(p), "created" | "edited" | "id" | "rollup" | "back")
    }

    pub fn dress(&self, p: &str, v: Val) -> Val {
        let pre = self.col(p).map_or("", |c| c.str("prefix"));
        match v {
            Val::Num(n) if !pre.is_empty() && self.kind(p) == "id" => Val::Text(format!("{pre}-{n}")),
            v => v,
        }
    }

    pub fn label(&self, p: &str) -> String {
        let bare = p.strip_prefix("note.").unwrap_or(p);
        let set = self.y.get("properties").and_then(|m| [p, bare].iter().find_map(|k| m.get(k))).map_or("", |m| m.str("displayName"));
        if !set.is_empty() {
            return set.into();
        }
        match p {
            "file.name" | "file.basename" => "Name".into(),
            "file.mtime" => "Edited".into(),
            "file.ctime" => "Created".into(),
            _ => crate::app::cap(bare.strip_prefix("file.").or(bare.strip_prefix("formula.")).unwrap_or(bare)),
        }
    }
}

pub struct At<'a> {
    pub ix: &'a Index,
    pub n: &'a Note,
    pub id: u32,
    pub def: &'a Def,
    pub deep: u8,
}

fn time(ms: i64) -> Val {
    jiff::Timestamp::from_millisecond(ms).map_or(Val::Null, |t| Val::Text(jiff::ZonedDateTime::new(t, jiff::tz::TimeZone::system()).strftime("%Y-%m-%dT%H:%M:%S").to_string()))
}

fn when(s: &str) -> Option<jiff::civil::DateTime> {
    let t = s.trim();
    date_in(t.get(..10)?)?;
    t.parse().ok().or_else(|| t.replace(' ', "T").parse().ok()).or_else(|| t[..10].parse::<jiff::civil::Date>().ok().map(|d| d.to_datetime(jiff::civil::Time::midnight())))
}

fn span(s: &str) -> Option<jiff::Span> {
    let s = s.trim();
    let i = s.find(|c: char| !c.is_ascii_digit() && c != '-')?;
    let n: i32 = s[..i].parse().ok()?;
    if n.abs() > 100_000 {
        return None;
    }
    let z = jiff::Span::new();
    Some(match s[i..].trim().trim_end_matches('s') {
        "d" | "day" => z.days(n),
        "w" | "week" => z.weeks(n.clamp(-9000, 9000)),
        "M" | "month" => z.months(n.clamp(-9000, 9000)),
        "y" | "year" => z.years(n.clamp(-900, 900)),
        "h" | "hour" => z.hours(n),
        "m" | "minute" => z.minutes(n),
        _ => return None,
    })
}

fn stamp(d: jiff::civil::DateTime, short: bool) -> Val {
    Val::Text(if short && d.time() == jiff::civil::Time::midnight() { d.date().to_string() } else { d.strftime("%Y-%m-%dT%H:%M:%S").to_string() })
}

fn bare(s: &str) -> &str {
    let s = s.trim().trim_start_matches("[[").trim_end_matches("]]");
    s.split(['|', '#']).next().unwrap_or(s).trim_end_matches(".md")
}

pub fn num(v: &Val) -> Option<f64> {
    match v {
        Val::Num(n) => Some(*n),
        Val::Bool(b) => Some(*b as u8 as f64),
        Val::Text(s) => s.trim().trim_end_matches('%').parse().ok(),
        _ => None,
    }
}

pub fn done(v: &Val) -> bool {
    match v {
        Val::Bool(b) => *b,
        Val::Text(s) => crate::theme::status_kind(s).0 == "pill-done",
        _ => false,
    }
}

pub fn yes(v: &Val) -> bool {
    match v {
        Val::Null => false,
        Val::Text(s) => !s.is_empty(),
        Val::Num(n) => *n != 0.0,
        Val::Bool(b) => *b,
        Val::List(l) => !l.is_empty(),
    }
}

pub fn cmp(a: &Val, b: &Val) -> Ordering {
    if let (Some(x), Some(y)) = (num(a), num(b)) {
        return x.total_cmp(&y);
    }
    let (x, y) = (a.show(), b.show());
    x.to_lowercase().cmp(&y.to_lowercase())
}

fn same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::List(l), Val::Text(_)) if l.len() == 1 => bare(&l[0]) == bare(&b.show()),
        (Val::Text(x), Val::Text(y)) => x == y || (x.starts_with("[[") || y.starts_with("[[")) && (bare(x) == bare(y) || stem(bare(x)) == stem(bare(y))),
        (Val::Null, Val::Text(s)) | (Val::Text(s), Val::Null) => s.is_empty(),
        (Val::Null, _) | (_, Val::Null) => a == b,
        _ => cmp(a, b) == Ordering::Equal,
    }
}

impl At<'_> {
    pub fn prop(&self, p: &str) -> Val {
        if let Some(f) = p.strip_prefix("file.") {
            return self.file(f);
        }
        if let Some(f) = p.strip_prefix("formula.") {
            return self.form(f);
        }
        self.note(p.strip_prefix("note.").unwrap_or(p))
    }

    fn note(&self, k: &str) -> Val {
        let own = self.n.prop(k).cloned();
        match self.def.kind(k) {
            "created" => own.unwrap_or_else(|| time(self.n.ctime)),
            "edited" => own.unwrap_or_else(|| time(self.n.mtime)),
            "rollup" => self.rollup(k),
            "back" => self.linked_back(self.def.col(k).map_or("", |c| c.str("prop"))),
            _ => own.unwrap_or(Val::Null),
        }
    }

    pub fn related(&self, k: &str) -> Vec<u32> {
        let mut v: Vec<u32> = Vec::new();
        for x in self.n.prop(k).map(Val::items).unwrap_or_default() {
            if let Some(Hit::Note(i)) = self.ix.find(&self.n.path, bare(&x), false)
                && !v.contains(&i)
            {
                v.push(i);
            }
        }
        v
    }

    fn linked_back(&self, k: &str) -> Val {
        let mut v: Vec<String> = Vec::new();
        for (from, _) in self.ix.back.get(self.id as usize).into_iter().flatten() {
            let x = At { n: &self.ix.notes[*from as usize], id: *from, ..*self };
            let link = format!("[[{}]]", self.ix.link_name(&x.n.path));
            if !v.contains(&link) && x.related(k).contains(&self.id) {
                v.push(link);
            }
        }
        Val::List(v)
    }

    fn rollup(&self, k: &str) -> Val {
        let Some(c) = self.def.col(k).filter(|_| self.deep <= 8) else { return Val::Null };
        let ids = self.related(c.str("relation"));
        let how = c.str("calc");
        if how == "count" {
            return Val::Num(ids.len() as f64);
        }
        let v: Vec<Val> = ids.iter().map(|i| At { n: &self.ix.notes[*i as usize], id: *i, deep: self.deep + 1, ..*self }.prop(&full(c.str("property")))).collect();
        match how {
            "list" => Val::List(v.iter().map(Val::show).filter(|x| !x.is_empty()).collect()),
            _ if v.is_empty() => Val::Null,
            "done" => {
                let n = v.iter().filter(|x| done(x)).count();
                Val::Text(format!("{}%", (n * 100 + v.len() / 2) / v.len()))
            }
            _ => Val::parse(&total(how, &v)),
        }
    }

    fn form(&self, f: &str) -> Val {
        if self.deep > 8 {
            return Val::Null;
        }
        let Some((_, Some(e))) = self.def.forms.iter().find(|x| x.0 == f) else { return Val::Null };
        At { deep: self.deep + 1, ..*self }.eval(e)
    }

    fn file(&self, f: &str) -> Val {
        let n = self.n;
        match f {
            "name" | "basename" => Val::Text(stem(&n.path).into()),
            "path" => Val::Text(n.path.to_string()),
            "folder" => Val::Text(dir(&n.path).into()),
            "ext" => Val::Text("md".into()),
            "size" => Val::Num(n.text.len() as f64),
            "mtime" => time(n.mtime),
            "ctime" => time(n.ctime),
            "tags" => Val::List(n.tags.iter().map(|t| format!("#{t}")).collect()),
            "links" => Val::List(n.links.iter().filter(|l| !l.embed).map(|l| format!("[[{}]]", l.target)).collect()),
            "embeds" => Val::List(n.links.iter().filter(|l| l.embed).map(|l| format!("[[{}]]", l.target)).collect()),
            "backlinks" => {
                let mut v: Vec<String> = self.ix.back.get(self.id as usize).into_iter().flatten().map(|b| format!("[[{}]]", stem(&self.ix.notes[b.0 as usize].path))).collect();
                v.dedup();
                Val::List(v)
            }
            "properties" => Val::List(n.props.iter().map(|p| p.0.clone()).collect()),
            _ => Val::Null,
        }
    }

    pub fn pass(&self, f: &Filt) -> bool {
        match f {
            Filt::All(v) => v.iter().all(|f| self.pass(f)),
            Filt::Any(v) => v.iter().any(|f| self.pass(f)),
            Filt::Not(v) => !v.iter().any(|f| self.pass(f)),
            Filt::Is(e) => yes(&self.eval(e)),
        }
    }

    pub fn eval(&self, e: &Ex) -> Val {
        match e {
            Ex::Lit(v) => v.clone(),
            Ex::Id(k) => self.note(k),
            Ex::Arr(v) => Val::List(v.iter().map(|x| self.eval(x).show()).collect()),
            Ex::Not(e) => Val::Bool(!yes(&self.eval(e))),
            Ex::Neg(e) => num(&self.eval(e)).map_or(Val::Null, |n| Val::Num(-n)),
            Ex::Dot(o, k) => match &**o {
                Ex::Id(x) if x == "file" => self.file(k),
                Ex::Id(x) if x == "note" => self.note(k),
                Ex::Id(x) if x == "formula" => self.form(k),
                _ => field(&self.eval(o), k),
            },
            Ex::Idx(o, i) => {
                let i = self.eval(i);
                match &**o {
                    Ex::Id(x) if x == "note" => self.note(&i.show()),
                    Ex::Id(x) if x == "formula" => self.form(&i.show()),
                    o => self.eval(o).items().get(num(&i).unwrap_or(0.0) as usize).map_or(Val::Null, |x| Val::Text(x.clone())),
                }
            }
            Ex::Bin(o, l, r) => {
                let a = self.eval(l);
                match *o {
                    "&&" => return Val::Bool(yes(&a) && yes(&self.eval(r))),
                    "||" => return Val::Bool(yes(&a) || yes(&self.eval(r))),
                    _ => {}
                }
                let b = self.eval(r);
                math(o, &a, &b)
            }
            Ex::Call(f, args) => {
                if let Ex::Id(n) = &**f {
                    if n == "if" {
                        return match args.as_slice() {
                            [c, a, rest @ ..] => if yes(&self.eval(c)) { self.eval(a) } else { rest.first().map_or(Val::Null, |b| self.eval(b)) },
                            _ => Val::Null,
                        };
                    }
                    return call(n, args.iter().map(|x| self.eval(x)).collect());
                }
                let Ex::Dot(o, m) = &**f else { return Val::Null };
                let v: Vec<Val> = args.iter().map(|x| self.eval(x)).collect();
                if matches!(&**o, Ex::Id(x) if x == "file") {
                    return self.on_file(m, &v);
                }
                method(&self.eval(o), m, &v)
            }
        }
    }

    fn on_file(&self, m: &str, v: &[Val]) -> Val {
        let n = self.n;
        let a = v.first().map(Val::show).unwrap_or_default();
        Val::Bool(match m {
            "hasTag" => v.iter().any(|t| n.has_tag(t.show().trim_start_matches('#'))),
            "inFolder" => {
                let a = a.trim_matches('/');
                let d = dir(&n.path);
                a.is_empty() || d == a || d.strip_prefix(a).is_some_and(|r| r.starts_with('/'))
            }
            "hasProperty" => n.props.iter().any(|p| p.0 == a),
            "hasLink" => n.links.iter().any(|l| stem(&l.target) == stem(bare(&a))),
            "asLink" => return Val::Text(format!("[[{}]]", stem(&n.path))),
            _ => return Val::Null,
        })
    }
}

fn field(v: &Val, k: &str) -> Val {
    if let Val::Num(n) = v {
        let d = match k {
            "days" => 86_400_000.0,
            "hours" => 3_600_000.0,
            "minutes" => 60_000.0,
            _ => return Val::Null,
        };
        return Val::Num((n / d).trunc());
    }
    if k == "length" {
        return Val::Num(if let Val::List(l) = v { l.len() } else { v.show().chars().count() } as f64);
    }
    let Some(d) = when(&v.show()) else { return Val::Null };
    Val::Num(match k {
        "year" => d.year() as f64,
        "month" => d.month() as f64,
        "day" => d.day() as f64,
        "hour" => d.hour() as f64,
        "minute" => d.minute() as f64,
        _ => return Val::Null,
    })
}

fn math(o: &str, a: &Val, b: &Val) -> Val {
    match o {
        "==" => return Val::Bool(same(a, b)),
        "!=" => return Val::Bool(!same(a, b)),
        "<" | ">" | "<=" | ">=" => {
            if *a == Val::Null || *b == Val::Null {
                return Val::Bool(false);
            }
            let c = cmp(a, b);
            return Val::Bool(match o {
                "<" => c.is_lt(),
                ">" => c.is_gt(),
                "<=" => c.is_le(),
                _ => c.is_ge(),
            });
        }
        _ => {}
    }
    if let (Val::Text(x), true) = (a, matches!(o, "+" | "-"))
        && let Some(d) = when(x)
    {
        if o == "-" && let Some(e) = when(&b.show()) {
            return e.until(d).ok().and_then(|s| s.total((jiff::Unit::Millisecond, e)).ok()).map_or(Val::Null, Val::Num);
        }
        if let Some(s) = span(&b.show()) {
            let r = if o == "+" { d.checked_add(s) } else { d.checked_sub(s) };
            return r.map_or(Val::Null, |d| stamp(d, x.len() <= 10));
        }
    }
    match (num(a), num(b)) {
        (Some(x), Some(y)) if !(o == "+" && matches!((a, b), (Val::Text(_), Val::Text(_)))) => {
            let n = match o {
                "+" => x + y,
                "-" => x - y,
                "*" => x * y,
                "/" => x / y,
                _ => x % y,
            };
            if n.is_finite() { Val::Num((n * 1e10).round() / 1e10) } else { Val::Null }
        }
        _ if o == "+" => Val::Text(a.show() + b.show().as_str()),
        _ => Val::Null,
    }
}

fn call(f: &str, v: Vec<Val>) -> Val {
    let a = v.first().cloned().unwrap_or(Val::Null);
    let nums = || v.iter().flat_map(|x| if let Val::List(l) = x { l.iter().filter_map(|s| s.parse().ok()).collect() } else { num(x).into_iter().collect::<Vec<f64>>() });
    match f {
        "today" => Val::Text(today().to_string()),
        "now" => time(crate::vault::now()),
        "date" => when(&a.show()).map_or(Val::Null, |d| stamp(d, true)),
        "duration" => a,
        "number" => num(&a).map_or(Val::Null, Val::Num),
        "link" => Val::Text(format!("[[{}]]", bare(&a.show()))),
        "list" => Val::List(a.items()),
        "min" => nums().min_by(f64::total_cmp).map_or(Val::Null, Val::Num),
        "max" => nums().max_by(f64::total_cmp).map_or(Val::Null, Val::Num),
        "sum" => Val::Num(nums().sum()),
        _ => Val::Null,
    }
}

fn method(o: &Val, m: &str, v: &[Val]) -> Val {
    let a = v.first().cloned().unwrap_or(Val::Null);
    let t = o.show();
    let has = |x: &Val| match o {
        Val::List(l) => l.iter().any(|y| same(&Val::Text(y.trim_start_matches('#').into()), &Val::Text(x.show().trim_start_matches('#').into()))),
        _ => t.contains(&x.show()),
    };
    match m {
        "contains" => Val::Bool(has(&a)),
        "containsAny" => Val::Bool(v.iter().any(has)),
        "containsAll" => Val::Bool(v.iter().all(has)),
        "isEmpty" => Val::Bool(t.trim().is_empty()),
        "isTruthy" => Val::Bool(yes(o)),
        "startsWith" => Val::Bool(t.starts_with(&a.show())),
        "endsWith" => Val::Bool(t.ends_with(&a.show())),
        "lower" => Val::Text(t.to_lowercase()),
        "upper" => Val::Text(t.to_uppercase()),
        "title" => Val::Text(t.split(' ').map(crate::app::cap).collect::<Vec<_>>().join(" ")),
        "trim" => Val::Text(t.trim().into()),
        "replace" => Val::Text(t.replace(&a.show(), &v.get(1).map(Val::show).unwrap_or_default())),
        "split" => Val::List(t.split(&a.show()).map(str::to_string).collect()),
        "join" => Val::Text(o.items().join(&a.show())),
        "unique" => {
            let mut l: Vec<String> = Vec::new();
            for x in o.items() {
                if !l.contains(&x) {
                    l.push(x);
                }
            }
            Val::List(l)
        }
        "sort" => {
            let mut l = o.items();
            l.sort();
            Val::List(l)
        }
        "toString" => Val::Text(t),
        "round" | "toFixed" => num(o).map_or(Val::Null, |n| {
            let p = 10f64.powi(num(&a).unwrap_or(0.0).clamp(0.0, 10.0) as i32);
            Val::Num((n * p).round() / p)
        }),
        "floor" => num(o).map_or(Val::Null, |n| Val::Num(n.floor())),
        "ceil" => num(o).map_or(Val::Null, |n| Val::Num(n.ceil())),
        "abs" => num(o).map_or(Val::Null, |n| Val::Num(n.abs())),
        "date" => when(&t).map_or(Val::Null, |d| Val::Text(d.date().to_string())),
        "format" => when(&t).map_or(Val::Null, |d| {
            let mut f = a.show();
            for (x, y) in [("YYYY", "%Y"), ("MMMM", "%B"), ("MMM", "%b"), ("MM", "%m"), ("DD", "%d"), ("dddd", "%A"), ("ddd", "%a"), ("HH", "%H"), ("mm", "%M")] {
                f = f.replace(x, y);
            }
            Val::Text(jiff::fmt::strtime::format(&f, d).unwrap_or_default())
        }),
        _ => Val::Null,
    }
}

pub fn total(kind: &str, v: &[Val]) -> String {
    let full = v.iter().filter(|x| !x.show().trim().is_empty()).count();
    let mut n: Vec<f64> = v.iter().filter_map(num).collect();
    let r = |x: f64| ((x * 100.0).round() / 100.0).to_string();
    match kind.to_lowercase().as_str() {
        "sum" => r(n.iter().sum()),
        "average" if !n.is_empty() => r(n.iter().sum::<f64>() / n.len() as f64),
        "median" if !n.is_empty() => {
            n.sort_by(f64::total_cmp);
            let h = n.len() / 2;
            r(if n.len() % 2 == 1 { n[h] } else { (n[h - 1] + n[h]) / 2.0 })
        }
        "min" | "earliest" => v.iter().filter(|x| **x != Val::Null).min_by(|a, b| cmp(a, b)).map(Val::show).unwrap_or_default(),
        "max" | "latest" => v.iter().filter(|x| **x != Val::Null).max_by(|a, b| cmp(a, b)).map(Val::show).unwrap_or_default(),
        "filled" => full.to_string(),
        "empty" => (v.len() - full).to_string(),
        "unique" => {
            let mut u: Vec<String> = v.iter().map(Val::show).filter(|x| !x.is_empty()).collect();
            u.sort();
            u.dedup();
            u.len().to_string()
        }
        "checked" => v.iter().filter(|x| **x == Val::Bool(true)).count().to_string(),
        "unchecked" => v.iter().filter(|x| **x != Val::Bool(true)).count().to_string(),
        _ => String::new(),
    }
}

pub type Groups = Rc<Vec<(String, Vec<u32>)>>;

pub fn members(a: &App, d: &Def, more: Option<&Filt>) -> Vec<u32> {
    let ix = &*a.ix;
    (0..ix.notes.len() as u32)
        .filter(|id| {
            let x = At { ix, n: &ix.notes[*id as usize], id: *id, def: d, deep: 0 };
            !a.is_tmpl(&x.n.path) && [d.filt.as_ref(), more].into_iter().flatten().all(|f| x.pass(f))
        })
        .collect()
}

pub fn rows(a: &App, d: &Def, i: usize) -> Groups {
    let k = (d.hash, i);
    if let Some((r, g)) = a.db_rows.borrow().get(&k)
        && *r == a.ix.rev
    {
        return g.clone();
    }
    let ix = &*a.ix;
    let l = &d.looks[i];
    let at = |id: u32| At { ix, n: &ix.notes[id as usize], id, def: d, deep: 0 };
    let mut v = members(a, d, l.filt.as_ref());
    if l.sort.is_empty() {
        v.sort_by_cached_key(|id| a.name_of(&ix.notes[*id as usize]).to_lowercase());
    } else {
        let keys: std::collections::HashMap<u32, Vec<Val>> = v.iter().map(|id| (*id, l.sort.iter().map(|s| at(*id).prop(&s.0)).collect())).collect();
        v.sort_by(|a, b| {
            l.sort.iter().enumerate().fold(Ordering::Equal, |o, (i, s)| {
                o.then_with(|| match (&keys[a][i], &keys[b][i]) {
                    (Val::Null, Val::Null) => Ordering::Equal,
                    (Val::Null, _) => Ordering::Greater,
                    (_, Val::Null) => Ordering::Less,
                    (x, y) => if s.1 { cmp(y, x) } else { cmp(x, y) },
                })
            })
        });
    }
    v.truncate(l.limit);
    let g = match &l.group {
        Some((p, desc)) => {
            let mut g: Vec<(String, Vec<u32>)> = Vec::new();
            for id in v {
                let mut ks = at(id).prop(p).items();
                if ks.is_empty() {
                    ks.push(String::new());
                }
                for k in ks {
                    match g.iter_mut().find(|x| x.0 == k) {
                        Some(x) => x.1.push(id),
                        None => g.push((k, vec![id])),
                    }
                }
            }
            for c in d.y.list("views").get(i).map(|v| v.list("columns")).unwrap_or_default() {
                if let Y::S(c) = c && !g.iter().any(|x| x.0 == *c) {
                    g.push((c.clone(), Vec::new()));
                }
            }
            let rank = |k: &str| match a.th.status(k).0 {
                _ if k.is_empty() => 9,
                "pill-todo" => 0,
                "pill-doing" => 2,
                "pill-review" => 3,
                "pill-blocked" | "pill-waiting" | "pill-paused" | "pill-high" => 4,
                "pill-done" => 5,
                _ => 1,
            };
            g.sort_by(|x, y| x.0.is_empty().cmp(&y.0.is_empty()).then_with(|| if p == "note.status" { rank(&x.0).cmp(&rank(&y.0)) } else { Ordering::Equal }).then_with(|| cmp(&Val::parse(&x.0), &Val::parse(&y.0))));
            if *desc {
                g.reverse();
            }
            g
        }
        None => vec![(String::new(), v)],
    };
    let g = Rc::new(g);
    let mut m = a.db_rows.borrow_mut();
    if m.len() > 64 {
        m.clear();
    }
    m.insert(k, (ix.rev, g.clone()));
    g
}

pub fn csv(t: &str) -> Vec<Vec<String>> {
    let t = t.trim_start_matches('\u{feff}');
    let sep = [',', ';', '\t'].into_iter().max_by_key(|c| t.lines().next().unwrap_or("").matches(*c).count()).unwrap_or(',');
    let mut out = vec![vec![String::new()]];
    let mut q = false;
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        let cell = out.last_mut().unwrap().last_mut().unwrap();
        match c {
            '"' if q && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if q || cell.is_empty() => q = !q,
            '\r' if !q => {}
            '\n' if !q => out.push(vec![String::new()]),
            c if c == sep && !q => out.last_mut().unwrap().push(String::new()),
            c => cell.push(c),
        }
    }
    out.retain(|r| r.iter().any(|c| !c.is_empty()));
    out
}

pub fn csv_line(v: &[String]) -> String {
    v.iter().map(|c| if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() }).collect::<Vec<_>>().join(",") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "# top\nfilters:\n  and:\n    - file.inFolder(\"A # B\") # why\nviews:\n  # main\n  - type: list\n    name: One # first\n    order: [file.name, status] # cols\n  # second\n  - type: table\n    name: Two\n# end\n";

    fn views(y: &mut Y) -> &mut Vec<Y> {
        y.at("views", Y::L(vec![])).vec()
    }

    fn made(base: &str, note: &str) -> (Def, Note) {
        (Def::new(base).unwrap(), crate::note::parse("a.md".into(), note.into(), 86_400_000 * 2, 86_400_000))
    }

    #[test]
    fn automatic_columns_read_the_file_unless_the_note_has_a_value() {
        let (d, n) = made("mike:\n  columns:\n    made:\n      type: created\n    seen:\n      type: edited\n    ID:\n      type: id\n      prefix: T\n", "---\nseen: 2001-02-03\nID: 7\n---\n");
        let ix = Index::default();
        let at = At { ix: &ix, n: &n, id: 0, def: &d, deep: 0 };
        assert!(at.prop("note.made").show().starts_with("1970-01-0"));
        assert_eq!(at.prop("note.seen"), Val::Text("2001-02-03".into()));
        assert_eq!(d.dress("note.ID", at.prop("note.ID")), Val::Text("T-7".into()));
        assert!(d.fixed("note.made") && d.fixed("note.ID") && !d.fixed("note.other"));
    }

    #[test]
    fn relations_roll_up_and_show_from_the_other_side() {
        let note = |p: &str, t: &str| std::sync::Arc::new(crate::note::parse(p.into(), t.into(), 0, 0));
        let ix = Index::build(
            vec![note("P.md", "---\ntasks:\n  - \"[[A]]\"\n  - \"[[B]]\"\n  - \"[[Gone]]\"\n---\n"), note("A.md", "---\nstatus: Done\nhours: 3\n---\n"), note("B.md", "---\nstatus: In progress\nhours: 4\n---\n")],
            Vec::new(),
            Vec::new(),
            1,
        );
        let col = |name: &str, how: &str, p: &str| format!("    {name}:\n      type: rollup\n      relation: tasks\n      property: {p}\n      calc: {how}\n");
        let t = format!("mike:\n  columns:\n{}{}{}{}{}    in:\n      type: back\n      prop: tasks\n", col("n", "count", "hours"), col("sum", "sum", "hours"), col("mean", "average", "hours"), col("names", "list", "status"), col("part", "done", "status"));
        let d = Def::new(&t).unwrap();
        let at = |id: u32| At { ix: &ix, n: &ix.notes[id as usize], id, def: &d, deep: 0 };
        let get = |k: &str| at(0).prop(k).show();
        assert_eq!([get("note.n"), get("note.sum"), get("note.mean"), get("note.names"), get("note.part")], ["2", "7", "3.5", "Done, In progress", "50%"]);
        assert_eq!(at(1).prop("note.in"), Val::List(vec!["[[P]]".into()]));
    }

    #[test]
    fn comments_survive_an_edit() {
        let mut y = read(T).unwrap();
        views(&mut y)[0].put("limit", Some(s("5")));
        let o = annotate(T, &write(&y));
        assert_eq!(o, "# top\nfilters:\n  and:\n    - 'file.inFolder(\"A # B\")' # why\nviews:\n  # main\n  - type: list\n    name: One # first\n    order: # cols\n      - file.name\n      - status\n    limit: 5\n  # second\n  - type: table\n    name: Two\n# end\n");
        assert_eq!(read(&o), Some(y.clone()));
        assert_eq!(annotate(&o, &write(&y)), o);
    }

    #[test]
    fn comments_follow_their_view() {
        let mut y = read(T).unwrap();
        views(&mut y).remove(0);
        let o = annotate(T, &write(&y));
        assert!(o.contains("  # second\n  - type: table") && !o.contains("# main") && !o.contains("# first"), "{o}");
        let mut y = read(T).unwrap();
        views(&mut y)[1].put("name", Some(s("Renamed")));
        assert!(annotate(T, &write(&y)).contains("  # second\n  - type: table\n    name: Renamed"));
        let mut y = read(T).unwrap();
        views(&mut y).insert(0, map(&[("type", "board"), ("name", "New")]));
        assert!(annotate(T, &write(&y)).contains("  # main\n  - type: list\n    name: One # first"));
    }

    #[test]
    fn hash_inside_text_is_not_a_comment() {
        let y = read("a: 'x # y'\nb: don't # c\nc: tag#1\n").unwrap();
        assert_eq!((y.str("a"), y.str("b"), y.str("c")), ("x # y", "don't", "tag#1"));
    }
}
