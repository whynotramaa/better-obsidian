use std::ops::Range;

pub type R = Range<usize>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Head(u8),
    Para,
    Quote,
    Callout,
    Code,
    Table,
    Math,
    Rule,
    Item,
    Blank,
    Embed,
    Comment,
    Html,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    pub at: R,
    pub indent: u16,
    pub mark: usize,
    pub task: Option<u8>,
    pub lang: R,
    pub closed: bool,
}

impl Block {
    fn new(kind: Kind, at: R) -> Self {
        Self { kind, mark: at.start, lang: at.start..at.start, at, indent: 0, task: None, closed: true }
    }

    pub fn code_body<'a>(&self, t: &'a str) -> &'a str {
        let b = &t[self.at.clone()];
        let Some(i) = b.find('\n') else { return "" };
        let rest = &b[i + 1..];
        if !self.closed {
            return rest;
        }
        rest.rfind('\n').map_or("", |j| &rest[..j])
    }

    pub fn rich(&self) -> bool {
        matches!(self.kind, Kind::Code | Kind::Table | Kind::Math | Kind::Callout | Kind::Embed | Kind::Rule | Kind::Html)
    }
}

pub fn front(t: &str) -> usize {
    if !t.starts_with("---\n") {
        return 0;
    }
    let mut i = 4;
    for l in t[4..].split_inclusive('\n') {
        i += l.len();
        if l.trim_end() == "---" {
            return i;
        }
    }
    0
}

struct Lines<'a> {
    t: &'a str,
    i: usize,
}

impl Lines<'_> {
    fn peek(&self) -> Option<R> {
        if self.i > self.t.len() || (self.i == self.t.len() && self.i > 0 && !self.t.ends_with('\n')) {
            return None;
        }
        let e = self.t.as_bytes()[self.i..].iter().position(|b| *b == b'\n').map_or(self.t.len(), |x| self.i + x);
        Some(self.i..e)
    }

    fn skip(&mut self, r: &R) {
        self.i = r.end + 1;
    }
}

fn fence(s: &str) -> Option<(u8, usize)> {
    let b = s.trim_start().as_bytes();
    let c = *b.first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let n = b.iter().take_while(|x| **x == c).count();
    (n >= 3 && !(c == b'`' && b[n..].contains(&b'`'))).then_some((c, n))
}

fn head(s: &str) -> u8 {
    let n = s.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&n) && s.as_bytes().get(n).is_none_or(|b| *b == b' ') { n as u8 } else { 0 }
}

fn rule(s: &str) -> bool {
    let s = s.trim();
    let Some(c) = s.bytes().next() else { return false };
    matches!(c, b'-' | b'*' | b'_') && s.bytes().all(|b| b == c || b == b' ') && s.bytes().filter(|b| *b == c).count() >= 3
}

fn is_sep(s: &str) -> bool {
    let s = s.trim();
    s.contains('-') && s.contains('|') && s.bytes().all(|b| matches!(b, b'-' | b'|' | b':' | b' '))
}

pub fn item(s: &str) -> Option<(usize, usize, Option<u8>)> {
    let ind = s.len() - s.trim_start().len();
    let b = &s.as_bytes()[ind..];
    let m = match b {
        [b'-' | b'*' | b'+', b' ', ..] => 2,
        _ => {
            let n = b.iter().take_while(|x| x.is_ascii_digit()).count();
            if (1..=9).contains(&n) && matches!(b.get(n), Some(b'.' | b')')) && b.get(n + 1) == Some(&b' ') { n + 2 } else { return None }
        }
    };
    let task = match &b[m..] {
        [b'[', c, b']', b' ', ..] => Some(*c),
        [b'[', c, b']'] => Some(*c),
        _ => None,
    };
    Some((ind, ind + m, task))
}

pub fn blocks(t: &str, from: usize) -> Vec<Block> {
    let mut out = Vec::new();
    let mut l = Lines { t, i: from };
    while let Some(r) = l.peek() {
        let s = &t[r.clone()];
        l.skip(&r);
        let tr = s.trim();
        if tr.is_empty() {
            out.push(Block::new(Kind::Blank, r));
            continue;
        }
        if let Some((c, n)) = fence(s) {
            let mut b = Block::new(Kind::Code, r.clone());
            let ls = r.start + (s.len() - s.trim_start().len()) + n;
            let le = ls + t[ls..r.end].trim_end().len();
            b.lang = ls..le.max(ls);
            b.closed = false;
            while let Some(q) = l.peek() {
                let x = t[q.clone()].trim();
                b.at.end = q.end;
                l.skip(&q);
                if x.len() >= n && x.bytes().all(|y| y == c) {
                    b.closed = true;
                    break;
                }
            }
            out.push(b);
            continue;
        }
        if tr.starts_with("$$") {
            let mut b = Block::new(Kind::Math, r.clone());
            if !(tr.len() > 4 && tr.ends_with("$$")) {
                b.closed = false;
                while let Some(q) = l.peek() {
                    b.at.end = q.end;
                    l.skip(&q);
                    if t[q].trim_end().ends_with("$$") {
                        b.closed = true;
                        break;
                    }
                }
            }
            out.push(b);
            continue;
        }
        let end = if tr.starts_with("<!--") { "-->" } else { "%%" };
        if end == "-->" || (tr.starts_with("%%") && !tr[2..].contains("%%")) {
            let mut b = Block::new(Kind::Comment, r.clone());
            if end == "-->" && tr.contains(end) {
                out.push(b);
                continue;
            }
            while let Some(q) = l.peek() {
                b.at.end = q.end;
                l.skip(&q);
                if t[q].contains(end) {
                    break;
                }
            }
            out.push(b);
            continue;
        }
        let h = head(s);
        if h > 0 {
            let mut b = Block::new(Kind::Head(h), r.clone());
            b.mark = (r.start + h as usize + 1).min(r.end);
            out.push(b);
            continue;
        }
        if s.starts_with('>') {
            let kind = if s[1..].trim_start().starts_with("[!") { Kind::Callout } else { Kind::Quote };
            let mut b = Block::new(kind, r);
            while let Some(q) = l.peek().filter(|q| t[q.clone()].starts_with('>')) {
                b.at.end = q.end;
                l.skip(&q);
            }
            out.push(b);
            continue;
        }
        if s.contains('|')
            && let Some(q) = l.peek()
            && is_sep(&t[q.clone()])
        {
            let mut b = Block::new(Kind::Table, r);
            b.at.end = q.end;
            l.skip(&q);
            while let Some(q) = l.peek().filter(|q| t[q.clone()].contains('|')) {
                b.at.end = q.end;
                l.skip(&q);
            }
            out.push(b);
            continue;
        }
        if rule(s) {
            out.push(Block::new(Kind::Rule, r));
            continue;
        }
        if let Some((ind, m, task)) = item(s) {
            let mut b = Block::new(Kind::Item, r.clone());
            b.indent = s[..ind].bytes().map(|x| if x == b'\t' { 4 } else { 1 }).sum();
            b.mark = r.start + m;
            b.task = task;
            out.push(b);
            continue;
        }
        if tr.starts_with("![") && (tr.ends_with("]]") || tr.ends_with(')')) && tr[2..].matches("![").count() == 0 {
            let one = if tr.starts_with("![[") { tr.find("]]") == Some(tr.len() - 2) } else { tr.matches("](").count() == 1 };
            if one {
                out.push(Block::new(Kind::Embed, r));
                continue;
            }
        }
        if tr.starts_with("<details") {
            let mut b = Block::new(Kind::Html, r);
            while let Some(q) = l.peek() {
                b.at.end = q.end;
                l.skip(&q);
                if t[q].contains("</details>") {
                    break;
                }
            }
            out.push(b);
            continue;
        }
        out.push(Block::new(Kind::Para, r));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Bold,
    Italic,
    Strike,
    Mark,
    Code,
    Under,
    Wiki,
    Link,
    Url,
    Tag,
    Math,
    Comment,
    Foot,
    Color,
    Back,
    BlockId,
    Escape,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub ink: Ink,
    pub at: R,
    pub body: R,
    pub dest: R,
}

fn word(b: Option<&u8>) -> bool {
    b.is_some_and(|b| b.is_ascii_alphanumeric() || *b >= 0x80)
}

fn close(b: &[u8], from: usize, end: usize, m: &[u8]) -> Option<usize> {
    let mut i = from;
    while i + m.len() <= end {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'`' && m[0] != b'`' {
            i = b[i + 1..end].iter().position(|x| *x == b'`').map_or(i + 1, |p| i + p + 2);
            continue;
        }
        if &b[i..i + m.len()] == m && !b[i - 1].is_ascii_whitespace() && (m.len() > 1 || m[0] == b'`' || m[0] == b'$' || b.get(i + 1) != Some(&m[0]) || i + 1 >= end) {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub fn inline(t: &str, r: R, out: &mut Vec<Tok>) {
    let b = t.as_bytes();
    let (mut i, end) = (r.start, r.end);
    while i < end {
        let c = b[i];
        let rest = &b[i..end];
        let at = i;
        let wrap = |ink: Ink, n: usize, out: &mut Vec<Tok>| -> Option<usize> {
            if rest.len() <= n || rest[n].is_ascii_whitespace() {
                return None;
            }
            let Some(e) = close(b, at + n + 1, end, &b[at..at + n]) else { return None };
            out.push(Tok { ink, at: at..e + n, body: at + n..e, dest: 0..0 });
            if !matches!(ink, Ink::Code | Ink::Math | Ink::Comment) {
                inline(t, at + n..e, out);
            }
            Some(e + n)
        };
        let ok = match c {
            b'\\' if rest.len() > 1 && rest[1].is_ascii_punctuation() => {
                out.push(Tok { ink: Ink::Escape, at: i..i + 2, body: i + 1..i + 2, dest: 0..0 });
                i += 2;
                true
            }
            b'`' => adv(&mut i, wrap(Ink::Code, rest.iter().take_while(|x| **x == b'`').count(), out)),
            b'*' if rest.starts_with(b"***") => {
                if let Some(e) = close(b, i + 4, end, b"***") {
                    out.push(Tok { ink: Ink::Bold, at: i..e + 3, body: i + 3..e, dest: 0..0 });
                    out.push(Tok { ink: Ink::Italic, at: i..e + 3, body: i + 3..e, dest: 0..0 });
                    inline(t, i + 3..e, out);
                    i = e + 3;
                    true
                } else {
                    false
                }
            }
            b'*' if rest.starts_with(b"**") => adv(&mut i, wrap(Ink::Bold, 2, out)),
            b'*' => adv(&mut i, wrap(Ink::Italic, 1, out)),
            b'_' if !word(i.checked_sub(1).and_then(|x| b.get(x))) => {
                let n = if rest.starts_with(b"__") { 2 } else { 1 };
                adv(&mut i, wrap(if n == 2 { Ink::Bold } else { Ink::Italic }, n, out))
            }
            b'~' if rest.starts_with(b"~~") => adv(&mut i, wrap(Ink::Strike, 2, out)),
            b'=' if rest.starts_with(b"==") => adv(&mut i, wrap(Ink::Mark, 2, out)),
            b'<' if rest.starts_with(b"<!--") && t[i..end].contains("-->") => {
                let e = i + 3 + t[i..end].find("-->").unwrap_or(0);
                out.push(Tok { ink: Ink::Comment, at: i..e, body: i + 4..(e - 3).max(i + 4), dest: 0..0 });
                i = e;
                true
            }
            b'%' if rest.starts_with(b"%%") => match t[i + 2..end].find("%%") {
                Some(n) => {
                    let e = i + 2 + n;
                    out.push(Tok { ink: Ink::Comment, at: i..e + 2, body: i + 2..e, dest: 0..0 });
                    i = e + 2;
                    true
                }
                None => false,
            },
            b'$' if rest.get(1).is_some_and(|x| *x != b'$' && !x.is_ascii_digit()) => adv(&mut i, wrap(Ink::Math, 1, out)),
            b'!' | b'[' => {
                let o = (c == b'!') as usize;
                let x = &rest[o..];
                if x.starts_with(b"[[") {
                    if let Some(e) = t[i..end].find("]]") {
                        let inner = i + o + 2..i + e;
                        let bar = t[inner.clone()].find('|').map(|p| inner.start + p);
                        let dest = inner.start..bar.unwrap_or(inner.end);
                        out.push(Tok { ink: Ink::Wiki, at: i..i + e + 2, body: bar.map_or(inner.clone(), |p| p + 1..inner.end), dest });
                        i += e + 2;
                        true
                    } else {
                        false
                    }
                } else if x.starts_with(b"[^") {
                    if let Some(e) = t[i..end].find(']') {
                        out.push(Tok { ink: Ink::Foot, at: i..i + e + 1, body: i + 2..i + e, dest: i + 2..i + e });
                        i += e + 1;
                        true
                    } else {
                        false
                    }
                } else if x.starts_with(b"[") {
                    let mut depth = 0;
                    let m = x.iter().position(|y| {
                        depth += (*y == b'[') as i32 - (*y == b']') as i32;
                        depth == 0
                    });
                    match m {
                        Some(m) if x.get(m + 1) == Some(&b'(') => {
                            let mut d = 0;
                            match x[m + 1..].iter().position(|y| {
                                d += (*y == b'(') as i32 - (*y == b')') as i32;
                                d == 0
                            }) {
                                Some(p) => {
                                    let s = i + o;
                                    let body = s + 1..s + m;
                                    let dest = s + m + 2..s + m + 1 + p;
                                    out.push(Tok { ink: Ink::Link, at: i..dest.end + 1, body: body.clone(), dest: dest.clone() });
                                    if o == 0 {
                                        inline(t, body, out);
                                    }
                                    i = dest.end + 1;
                                    true
                                }
                                None => false,
                            }
                        }
                        _ => false,
                    }
                } else {
                    false
                }
            }
            b'#' if !word(i.checked_sub(1).and_then(|x| b.get(x))) && i.checked_sub(1).is_none_or(|x| b[x] != b'#' && b[x] != b'&') => {
                let n = t[i + 1..end].find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))).unwrap_or(end - i - 1);
                let w = &t[i + 1..i + 1 + n];
                if n > 0 && !w.bytes().all(|x| x.is_ascii_digit()) {
                    out.push(Tok { ink: Ink::Tag, at: i..i + 1 + n, body: i + 1..i + 1 + n, dest: i + 1..i + 1 + n });
                    i += n + 1;
                    true
                } else {
                    false
                }
            }
            b'h' if rest.starts_with(b"http://") || rest.starts_with(b"https://") => {
                let n = t[i..end].find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '|')).unwrap_or(end - i);
                let n = t[i..i + n].trim_end_matches(['.', ',', ';', ':', ')', '!', '?']).len();
                out.push(Tok { ink: Ink::Url, at: i..i + n, body: i..i + n, dest: i..i + n });
                i += n;
                true
            }
            b'<' => html(t, i, end, out).inspect(|e| i = *e).is_some(),
            b'^' if (i == r.start || matches!(b[i - 1], b' ' | b'\n')) && rest.len() > 1 && rest[1..].iter().all(|x| x.is_ascii_alphanumeric() || *x == b'-') => {
                out.push(Tok { ink: Ink::BlockId, at: if i == r.start { i } else { i - 1 }..end, body: end..end, dest: i + 1..end });
                i = end;
                true
            }
            _ => false,
        };
        if !ok {
            i += if c < 0x80 { 1 } else { t[i..].chars().next().map_or(1, char::len_utf8) };
        }
    }
}

fn html(t: &str, i: usize, end: usize, out: &mut Vec<Tok>) -> Option<usize> {
    let s = &t[i..end];
    let g = s.find('>')?;
    let open = &s[1..g];
    if let Some(u) = s.strip_prefix("<http") {
        let e = u.find('>')?;
        out.push(Tok { ink: Ink::Url, at: i..i + 6 + e, body: i + 1..i + 5 + e, dest: i + 1..i + 5 + e });
        return Some(i + 6 + e);
    }
    let name = open.split_whitespace().next()?;
    let ink = match name {
        "u" => Ink::Under,
        "b" | "strong" => Ink::Bold,
        "i" | "em" => Ink::Italic,
        "s" | "del" => Ink::Strike,
        "kbd" | "code" => Ink::Code,
        "mark" if open.len() == 4 => Ink::Mark,
        "mark" | "span" | "font" => {
            if open.contains("background") { Ink::Back } else { Ink::Color }
        }
        _ => return None,
    };
    let shut = format!("</{name}>");
    let e = s.find(&shut)?;
    if e <= g {
        return None;
    }
    let dest = open.find(':').or_else(|| open.find('=')).map_or(0..0, |p| {
        let v = &open[p + 1..];
        let a = v.len() - v.trim_start_matches([' ', '"', '\'']).len();
        let z = v[a..].find([';', '"', '\'']).unwrap_or(v.len() - a);
        i + 1 + p + 1 + a..i + 1 + p + 1 + a + z
    });
    out.push(Tok { ink, at: i..i + e + shut.len(), body: i + g + 1..i + e, dest });
    inline(t, i + g + 1..i + e, out);
    Some(i + e + shut.len())
}

pub fn plain(s: &str) -> String {
    let mut toks = Vec::new();
    inline(s, 0..s.len(), &mut toks);
    let mut hide: Vec<R> = Vec::new();
    for k in &toks {
        if k.ink == Ink::Comment || k.ink == Ink::BlockId {
            hide.push(k.at.clone());
        } else if !matches!(k.ink, Ink::Tag | Ink::Url | Ink::Foot) {
            hide.push(k.at.start..k.body.start);
            hide.push(k.body.end..k.at.end);
        }
    }
    hide.sort_by_key(|r| r.start);
    let mut o = String::with_capacity(s.len());
    let mut p = 0;
    for h in hide {
        if h.start > p {
            o.push_str(&s[p..h.start]);
        }
        p = p.max(h.end);
    }
    o.push_str(&s[p..]);
    o
}

pub fn slug(s: &str) -> String {
    plain(s).trim().to_lowercase()
}

pub fn cells(line: &str) -> Vec<R> {
    let b = line.as_bytes();
    let mut v = Vec::new();
    let end = line.trim_end().len();
    let mut s = line.len() - line.trim_start().len();
    if b.get(s) == Some(&b'|') {
        s += 1;
    }
    let mut i = s;
    let mut link = 0i32;
    while i < end {
        match b[i] {
            b'\\' => i += 1,
            b'[' if b.get(i + 1) == Some(&b'[') => link += 1,
            b']' if b.get(i + 1) == Some(&b']') => link = (link - 1).max(0),
            b'|' if link == 0 => {
                v.push(trim(line, s..i));
                s = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if s < end {
        v.push(trim(line, s..end));
    }
    v
}

fn trim(t: &str, r: R) -> R {
    let s = &t[r.clone()];
    let a = s.len() - s.trim_start().len();
    let e = s.trim_end().len();
    r.start + a.min(e)..r.start + e.max(a.min(e))
}

pub fn section(t: &str, h: &str) -> Option<R> {
    let bs = blocks(t, front(t));
    if let Some(id) = h.strip_prefix('^') {
        let want = format!("^{id}");
        let i = bs.iter().position(|b| {
            let s = t[b.at.clone()].trim_end();
            s.ends_with(&want) && (s.len() == want.len() || s.as_bytes()[s.len() - want.len() - 1] == b' ' || s.as_bytes()[s.len() - want.len() - 1] == b'\n')
        })?;
        let alone = t[bs[i].at.clone()].trim() == want;
        return Some(if alone && i > 0 { bs[i - 1].at.clone() } else { bs[i].at.clone() });
    }
    let want = h.rsplit('#').next()?.trim().to_lowercase();
    let i = bs.iter().position(|b| matches!(b.kind, Kind::Head(_)) && slug(&t[b.mark..b.at.end]) == want)?;
    let Kind::Head(n) = bs[i].kind else { return None };
    let e = bs[i + 1..].iter().find(|b| matches!(b.kind, Kind::Head(m) if m <= n)).map_or(t.len(), |b| b.at.start);
    Some(bs[i].at.start..e.max(bs[i].at.end))
}

fn adv(i: &mut usize, to: Option<usize>) -> bool {
    *i = to.unwrap_or(*i);
    to.is_some()
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn comments_and_block_ids_are_hidden() {
        assert_eq!(plain("a %% note %% b"), "a  b");
        assert_eq!(plain("%%x%%"), "");
        assert_eq!(plain("50%% off"), "50%% off");
        assert_eq!(plain("text ^id-1"), "text");
        assert_eq!(plain("text\n^id-1"), "text");
        assert_eq!(plain("^id-1"), "");
        assert_eq!(plain("x^2 and ^a b"), "x^2 and ^a b");
    }
}
