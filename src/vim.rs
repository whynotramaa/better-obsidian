use std::collections::HashMap;
use std::ops::Range;

const HALF_PAGE: &str = "12";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Ch(char),
    Esc,
    Enter,
    Back,
    Redo,
    Page(bool),
}

#[derive(Debug, PartialEq)]
pub enum Act {
    Undo,
    Redo,
}

#[derive(Debug, Default)]
pub struct Vim {
    pub mode: Mode,
    pub search: Option<String>,
    pending: String,
    regs: HashMap<char, (String, bool)>,
    to: char,
    marks: HashMap<char, (usize, usize)>,
    macros: HashMap<char, Vec<Key>>,
    recording: Option<(char, Vec<Key>)>,
    last_macro: Option<char>,
    depth: u8,
    find: Option<(char, char)>,
    word: String,
    column: Option<usize>,
    tail: usize,
    head: usize,
    change: Vec<Key>,
    typing: Option<(Vec<Key>, usize)>,
}

impl Vim {
    pub fn rest(&mut self) {
        self.mode = Mode::Normal;
        self.pending.clear();
        self.search = None;
        self.typing = None;
    }

    pub fn label(&self) -> String {
        match (&self.search, self.mode) {
            (Some(q), _) => format!("/{q}"),
            (_, Mode::Normal) if self.recording.is_some() => format!("Recording {}", self.recording.as_ref().map_or(' ', |r| r.0)),
            (_, Mode::Normal) => format!("Normal {}", self.pending).trim_end().to_string(),
            (_, Mode::Insert) => "Insert".into(),
            (_, Mode::Visual) => "Visual".into(),
            (_, Mode::Line) => "Visual line".into(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Out {
    pub text: String,
    pub anchor: usize,
    pub focus: usize,
    pub act: Option<Act>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Before,
    Through,
    Lines,
}

const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

fn next(t: &str, p: usize) -> usize {
    t[p..].chars().next().map_or(p, |c| p + c.len_utf8())
}

fn prev(t: &str, p: usize) -> usize {
    t[..p].chars().next_back().map_or(0, |c| p - c.len_utf8())
}

fn at(t: &str, p: usize) -> Option<char> {
    t[p..].chars().next()
}

fn start(t: &str, p: usize) -> usize {
    t[..p].rfind('\n').map_or(0, |i| i + 1)
}

fn end(t: &str, p: usize) -> usize {
    t[p..].find('\n').map_or(t.len(), |i| p + i)
}

fn rest(t: &str, p: usize) -> usize {
    let (a, b) = (start(t, p), end(t, p));
    t[a..b].find(|c: char| !c.is_whitespace()).map_or(b, |i| a + i)
}

fn on(t: &str, p: usize) -> usize {
    let p = p.min(t.len());
    if p == end(t, p) && p > start(t, p) { prev(t, p) } else { p }
}

fn down(t: &str, p: usize, n: usize) -> usize {
    (0..n).fold(p, |p, _| if end(t, p) + 1 < t.len() { end(t, p) + 1 } else { start(t, p) })
}

fn up(t: &str, p: usize, n: usize) -> usize {
    (0..n).fold(start(t, p), |p, _| start(t, p.saturating_sub(1)))
}

fn col(t: &str, line: usize, n: usize) -> usize {
    let e = end(t, line);
    t[line..e].char_indices().nth(n).map_or(e, |x| line + x.0)
}

fn class(c: char) -> u8 {
    if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 }
}

fn kind_at(t: &str, p: usize) -> u8 {
    at(t, p).map_or(0, class)
}

fn blank_line(t: &str, p: usize) -> bool {
    start(t, p) == p && end(t, p) == p
}

fn word_next(t: &str, mut p: usize) -> usize {
    let k = kind_at(t, p);
    while p < t.len() && k != 0 && kind_at(t, p) == k {
        p = next(t, p);
    }
    let from = p;
    while p < t.len() && kind_at(t, p) == 0 && !(p > from && blank_line(t, p)) {
        p = next(t, p);
    }
    p
}

fn word_back(t: &str, mut p: usize) -> usize {
    p = prev(t, p);
    while p > 0 && kind_at(t, p) == 0 && !blank_line(t, p) {
        p = prev(t, p);
    }
    let k = kind_at(t, p);
    while p > 0 && k != 0 && kind_at(t, prev(t, p)) == k {
        p = prev(t, p);
    }
    p
}

fn word_end(t: &str, mut p: usize) -> usize {
    p = next(t, p);
    while p < t.len() && kind_at(t, p) == 0 {
        p = next(t, p);
    }
    let k = kind_at(t, p);
    while next(t, p) < t.len() && kind_at(t, next(t, p)) == k {
        p = next(t, p);
    }
    p.min(t.len())
}

fn seek(t: &str, p: usize, how: char, c: char, again: bool) -> Option<usize> {
    let (a, b) = (start(t, p), end(t, p));
    match how {
        'f' => t[next(t, p).min(b)..b].find(c).map(|i| next(t, p) + i),
        't' => {
            let from = if again { next(t, next(t, p)) } else { next(t, p) }.min(b);
            t[from..b].find(c).map(|i| prev(t, from + i))
        }
        'F' => t[a..p].rfind(c).map(|i| a + i),
        _ => t[a..if again { prev(t, p).max(a) } else { p }].rfind(c).map(|i| next(t, a + i)),
    }
}

fn enclosing(t: &str, p: usize, (open, close): (char, char)) -> Option<Range<usize>> {
    let mut depth = 0;
    let head = if at(t, p) == Some(close) { p } else { next(t, p) };
    let from = t[..head].char_indices().rev().find(|(_, c)| {
        if *c == close {
            depth += 1;
        }
        if *c == open {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        }
        false
    })?;
    let mut depth = 0;
    let inner = from.0 + open.len_utf8();
    let to = t[inner..].char_indices().find(|(_, c)| {
        if *c == open {
            depth += 1;
        }
        if *c == close {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        }
        false
    })?;
    Some(from.0..inner + to.0 + close.len_utf8())
}

fn matching(t: &str, p: usize) -> Option<usize> {
    let e = end(t, p);
    let (i, c) = t[p..e].char_indices().map(|(i, c)| (p + i, c)).find(|(_, c)| PAIRS.iter().any(|x| x.0 == *c || x.1 == *c))?;
    let pair = *PAIRS.iter().find(|x| x.0 == c || x.1 == c)?;
    let r = enclosing(t, i, pair)?;
    Some(if c == pair.0 { r.end - 1 } else { r.start })
}

fn object(t: &str, p: usize, around: bool, what: char) -> Option<(Range<usize>, Kind)> {
    let inner = |r: Range<usize>| if around { r } else { r.start + 1..r.end - 1 };
    match what {
        'w' => {
            let (a, b) = (start(t, p), end(t, p));
            let k = kind_at(t, p);
            let (mut s, mut e) = (p, p);
            while s > a && kind_at(t, prev(t, s)) == k {
                s = prev(t, s);
            }
            while e < b && kind_at(t, e) == k {
                e = next(t, e);
            }
            if around {
                let before = e;
                while e < b && kind_at(t, e) == 0 {
                    e = next(t, e);
                }
                while e == before && s > a && kind_at(t, prev(t, s)) == 0 {
                    s = prev(t, s);
                }
            }
            Some((s..e, Kind::Before))
        }
        '"' | '\'' | '`' => {
            let (a, b) = (start(t, p), end(t, p));
            let marks: Vec<usize> = t[a..b].match_indices(what).map(|x| a + x.0).collect();
            let pair = marks.chunks_exact(2).find(|x| p <= x[1])?;
            Some((inner(pair[0]..pair[1] + 1), Kind::Before))
        }
        '(' | ')' | 'b' => enclosing(t, p, PAIRS[0]).map(|r| (inner(r), Kind::Before)),
        '[' | ']' => enclosing(t, p, PAIRS[1]).map(|r| (inner(r), Kind::Before)),
        '{' | '}' | 'B' => enclosing(t, p, PAIRS[2]).map(|r| (inner(r), Kind::Before)),
        'p' => {
            let empty = |q: usize| t[start(t, q)..end(t, q)].trim().is_empty();
            let same = empty(p);
            let (mut s, mut e) = (start(t, p), end(t, p));
            while s > 0 && empty(s - 1) == same {
                s = start(t, s - 1);
            }
            while e < t.len() && empty(e + 1) == same {
                e = end(t, e + 1);
            }
            while around && !same && e < t.len() && empty(e + 1) {
                e = end(t, e + 1);
            }
            Some((s..e, Kind::Lines))
        }
        _ => None,
    }
}

struct Cmd {
    reg: char,
    count: Option<usize>,
    op: Option<char>,
    name: char,
    arg: Option<char>,
}

enum Parsed {
    More,
    Bad,
    Done(Cmd),
}

fn parse(keys: &str, visual: bool) -> Parsed {
    let mut it = keys.chars().peekable();
    let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n: Option<usize> = None;
        while let Some(d) = it.peek().and_then(|c| c.to_digit(10)).filter(|d| *d > 0 || n.is_some()) {
            n = Some((n.unwrap_or(0) * 10 + d as usize).min(10_000));
            it.next();
        }
        n
    };
    let mut reg = '"';
    if it.next_if_eq(&'"').is_some() {
        let Some(r) = it.next() else { return Parsed::More };
        reg = r;
    }
    let mut count = number(&mut it);
    let mut op = None;
    let Some(mut name) = it.next() else { return Parsed::More };
    if !visual && matches!(name, 'd' | 'c' | 'y' | '>' | '<') {
        op = Some(name);
        if let Some(n) = number(&mut it) {
            count = Some(count.unwrap_or(1).saturating_mul(n));
        }
        let Some(n) = it.next() else { return Parsed::More };
        name = n;
    }
    let takes = matches!(name, 'f' | 't' | 'F' | 'T' | 'r' | 'g' | 'm' | '`' | 'q' | '@') || matches!(name, 'i' | 'a') && (visual || op.is_some());
    let arg = if takes {
        let Some(a) = it.next() else { return Parsed::More };
        Some(a)
    } else {
        None
    };
    if name == 'g' && arg != Some('g') {
        return Parsed::Bad;
    }
    Parsed::Done(Cmd { reg, count, op, name, arg })
}

fn motion(v: &mut Vim, t: &str, p: usize, c: &Cmd) -> Option<(usize, Kind)> {
    let n = c.count.unwrap_or(1);
    let times = |f: fn(&str, usize) -> usize| (0..n).fold(p, |p, _| f(t, p));
    let column = v.column.take();
    Some(match c.name {
        'h' => ((0..n).fold(p, |p, _| if p > start(t, p) { prev(t, p) } else { p }), Kind::Before),
        'l' | ' ' => ((0..n).fold(p, |p, _| if p < end(t, p) { next(t, p) } else { p }), Kind::Before),
        'j' | 'k' => {
            let want = column.unwrap_or_else(|| t[start(t, p)..p].chars().count());
            v.column = Some(want);
            let line = if c.name == 'j' { down(t, p, n) } else { up(t, p, n) };
            (col(t, line, want), Kind::Lines)
        }
        'w' => (times(word_next), Kind::Before),
        'b' => (times(word_back), Kind::Before),
        'e' => (times(word_end), Kind::Through),
        '0' => (start(t, p), Kind::Before),
        '^' => (rest(t, p), Kind::Before),
        '$' => (on(t, end(t, down(t, p, n - 1))), Kind::Through),
        'G' => {
            let line = c.count.map_or_else(|| start(t, t.strip_suffix('\n').unwrap_or(t).len()), |n| down(t, 0, n - 1));
            (rest(t, line), Kind::Lines)
        }
        'g' => (rest(t, down(t, 0, n - 1)), Kind::Lines),
        'f' | 't' | 'F' | 'T' | ';' | ',' => {
            let (how, ch) = match c.arg {
                Some(a) => {
                    v.find = Some((c.name, a));
                    (c.name, a)
                }
                None => {
                    let (h, a) = v.find?;
                    let flipped = if h.is_lowercase() { h.to_ascii_uppercase() } else { h.to_ascii_lowercase() };
                    (if c.name == ',' { flipped } else { h }, a)
                }
            };
            let to = (0..n).try_fold(p, |p, i| seek(t, p, how, ch, i > 0 || c.arg.is_none()))?;
            (to, if how.is_lowercase() { Kind::Through } else { Kind::Before })
        }
        '%' => (matching(t, p)?, Kind::Through),
        '`' => {
            let (line, n) = *v.marks.get(&c.arg?)?;
            (col(t, down(t, 0, line), n), Kind::Before)
        }
        _ => return None,
    })
}

fn search(t: &str, p: usize, q: &str, back: bool) -> Option<usize> {
    if q.is_empty() {
        return None;
    }
    if back {
        t[..p].rfind(q).or_else(|| t.rfind(q))
    } else {
        let from = next(t, p);
        t[from..].find(q).map(|i| from + i).or_else(|| t.find(q))
    }
}

fn whole(t: &str, r: &Range<usize>) -> Range<usize> {
    start(t, r.start)..end(t, r.end)
}

fn shift(t: &mut String, r: Range<usize>, out: bool) -> usize {
    let r = whole(t, &r);
    let new: Vec<String> = t[r.clone()]
        .split('\n')
        .map(|l| match out {
            true => outdented(l),
            false if l.is_empty() => String::new(),
            false => format!("    {l}"),
        })
        .collect();
    let at = r.start;
    t.replace_range(r, &new.join("\n"));
    rest(t, at)
}

fn outdented(l: &str) -> String {
    let n = if l.starts_with('\t') { 1 } else { l.len() - l.trim_start_matches(' ').len() };
    l[n.min(4)..].to_string()
}

fn swap_case(s: &str) -> String {
    s.chars().flat_map(|c| if c.is_uppercase() { c.to_lowercase().collect::<Vec<_>>() } else { c.to_uppercase().collect() }).collect()
}

fn operate(v: &mut Vim, t: &mut String, op: char, r: Range<usize>, kind: Kind) -> usize {
    if matches!(op, '>' | '<') {
        return shift(t, r, op == '<');
    }
    if op == '~' {
        let new = swap_case(&t[r.clone()]);
        let at = r.start;
        t.replace_range(r, &new);
        return on(t, at);
    }
    let lines = kind == Kind::Lines;
    let r = if lines { whole(t, &r) } else { r };
    store(v, t[r.clone()].to_string(), lines);
    match op {
        'y' => on(t, r.start),
        'c' => {
            let from = if lines { rest(t, r.start).min(r.end) } else { r.start };
            t.replace_range(from..r.end, "");
            v.mode = Mode::Insert;
            from
        }
        _ if lines => {
            let cut = if r.end < t.len() { r.start..r.end + 1 } else { r.start.saturating_sub(1)..r.end };
            let at = cut.start;
            t.replace_range(cut, "");
            rest(t, start(t, at.min(t.len())))
        }
        _ => {
            let at = r.start;
            t.replace_range(r, "");
            on(t, at)
        }
    }
}

fn store(v: &mut Vim, s: String, lines: bool) {
    v.regs.insert('"', (s.clone(), lines));
    v.regs.insert(v.to, (s, lines));
}

fn paste(v: &Vim, t: &mut String, p: usize, before: bool, n: usize) -> usize {
    let Some((s, lines)) = v.regs.get(&v.to).map(|r| (&r.0, r.1)) else { return p };
    if lines {
        let block = vec![s.as_str(); n].join("\n");
        if before {
            let a = start(t, p);
            t.insert_str(a, &format!("{block}\n"));
            return rest(t, a);
        }
        let b = end(t, p);
        t.insert_str(b, &format!("\n{block}"));
        return rest(t, b + 1);
    }
    let a = if before || p == end(t, p) { p } else { next(t, p) };
    let s = s.repeat(n);
    t.insert_str(a, &s);
    if s.is_empty() { p } else { prev(t, a + s.len()) }
}

fn join(t: &mut String, p: usize, n: usize) -> usize {
    let mut at = p;
    for _ in 0..n.max(2) - 1 {
        let b = end(t, at);
        if b == t.len() {
            break;
        }
        let skip = t[b + 1..end(t, b + 1)].len() - t[b + 1..end(t, b + 1)].trim_start().len();
        let gap = if t[..b].ends_with(' ') || end(t, b + 1) == b + 1 + skip { "" } else { " " };
        t.replace_range(b..b + 1 + skip, gap);
        at = b;
    }
    on(t, at)
}

fn normal(v: &mut Vim, t: &mut String, p: usize, c: &Cmd) -> (usize, Option<Act>) {
    let n = c.count.unwrap_or(1);
    let line = |t: &str| (p..end(t, down(t, p, n - 1)), Kind::Lines);
    if let Some(op) = c.op {
        let found = if c.name == op {
            Some(line(t))
        } else if let Some(what) = c.arg.filter(|_| matches!(c.name, 'i' | 'a')) {
            object(t, p, c.name == 'a', what)
        } else if op == 'c' && c.name == 'w' && kind_at(t, p) != 0 {
            let mut q = p;
            for i in 0..n {
                if i > 0 || kind_at(t, next(t, q)) == kind_at(t, p) {
                    q = word_end(t, q);
                }
            }
            Some((p..next(t, q), Kind::Before))
        } else {
            motion(v, t, p, c).map(|(q, k)| {
                let (a, mut b) = (p.min(q), p.max(q));
                if k == Kind::Through {
                    b = next(t, b);
                }
                if c.name == 'w' && b > end(t, a) {
                    b = end(t, a);
                }
                (a..b, k)
            })
        };
        let Some((r, k)) = found else { return (p, None) };
        return (operate(v, t, op, r, k), None);
    }
    let in_line = |t: &str| p..(0..n).fold(p, |q, _| if q < end(t, p) { next(t, q) } else { q });
    let to = match c.name {
        'i' => {
            v.mode = Mode::Insert;
            p
        }
        'a' => {
            v.mode = Mode::Insert;
            if p < end(t, p) { next(t, p) } else { p }
        }
        'I' => {
            v.mode = Mode::Insert;
            rest(t, p)
        }
        'A' => {
            v.mode = Mode::Insert;
            end(t, p)
        }
        'o' | 'O' => {
            v.mode = Mode::Insert;
            let indent = t[start(t, p)..rest(t, p)].to_string();
            if c.name == 'o' {
                let b = end(t, p);
                t.insert_str(b, &format!("\n{indent}"));
                b + 1 + indent.len()
            } else {
                let a = start(t, p);
                t.insert_str(a, &format!("{indent}\n"));
                a + indent.len()
            }
        }
        'x' => {
            let r = in_line(t);
            operate(v, t, 'd', r, Kind::Before)
        }
        's' => {
            let r = in_line(t);
            operate(v, t, 'c', r, Kind::Before)
        }
        'D' | 'C' => {
            let r = p..end(t, down(t, p, n - 1));
            operate(v, t, if c.name == 'D' { 'd' } else { 'c' }, r, Kind::Before)
        }
        'Y' => {
            let (r, k) = line(t);
            operate(v, t, 'y', r, k);
            p
        }
        '~' => {
            let r = in_line(t);
            let to = r.end;
            let len = t.len();
            operate(v, t, '~', r, Kind::Before);
            on(t, to + t.len() - len)
        }
        'r' => {
            let r = in_line(t);
            match c.arg.filter(|_| t[r.clone()].chars().count() == n) {
                Some(a) => {
                    let new = a.to_string().repeat(n);
                    t.replace_range(r, &new);
                    prev(t, p + new.len())
                }
                None => p,
            }
        }
        'J' => join(t, p, n),
        'p' | 'P' => paste(v, t, p, c.name == 'P', n),
        'u' => return (p, Some(Act::Undo)),
        'm' => {
            if let Some(a) = c.arg {
                v.marks.insert(a, (t[..p].matches('\n').count(), t[start(t, p)..p].chars().count()));
            }
            p
        }
        'n' | 'N' => {
            let back = c.name == 'N';
            (0..n).try_fold(p, |p, _| search(t, p, &v.word, back)).unwrap_or(p)
        }
        'v' | 'V' => {
            v.mode = if c.name == 'v' { Mode::Visual } else { Mode::Line };
            (v.tail, v.head) = (p, p);
            p
        }
        _ => motion(v, t, p, c).map_or(p, |x| on(t, x.0)),
    };
    (to, None)
}

fn visual(v: &mut Vim, t: &mut String, c: &Cmd) -> Option<usize> {
    let lines = v.mode == Mode::Line;
    let (a, b) = (v.tail.min(v.head), v.tail.max(v.head));
    let range = a..if lines { end(t, b) } else { next(t, b) };
    let kind = if lines { Kind::Lines } else { Kind::Before };
    match c.name {
        'v' | 'V' => {
            let want = if c.name == 'v' { Mode::Visual } else { Mode::Line };
            if v.mode == want {
                v.mode = Mode::Normal;
                return Some(v.head);
            }
            v.mode = want;
        }
        'o' => std::mem::swap(&mut v.tail, &mut v.head),
        'd' | 'x' | 'c' | 's' | 'y' | '>' | '<' | '~' => {
            v.mode = Mode::Normal;
            let op = match c.name {
                'x' => 'd',
                's' => 'c',
                o => o,
            };
            return Some(operate(v, t, op, range, kind));
        }
        'J' => {
            v.mode = Mode::Normal;
            let n = t[range.clone()].matches('\n').count() + 1;
            return Some(join(t, a, n));
        }
        'p' | 'P' => {
            v.mode = Mode::Normal;
            let new = v.regs.get(&v.to).map_or_else(String::new, |r| r.0.clone());
            let r = if lines { whole(t, &range) } else { range };
            store(v, t[r.clone()].to_string(), lines);
            let at = r.start;
            t.replace_range(r, &new);
            return Some(on(t, at));
        }
        'i' | 'a' => {
            let (r, k) = object(t, v.head, c.name == 'a', c.arg?)?;
            if r.is_empty() {
                return None;
            }
            (v.tail, v.head) = (r.start, prev(t, r.end));
            if k == Kind::Lines {
                v.mode = Mode::Line;
            }
        }
        _ => {
            let q = motion(v, t, v.head, c)?.0;
            v.head = on(t, q);
        }
    }
    None
}

fn shown(v: &Vim, t: &str) -> (usize, usize) {
    let (mut a, mut h) = (v.tail.min(t.len()), v.head.min(t.len()));
    let forward = h >= a;
    if v.mode == Mode::Line {
        (a, h) = if forward { (start(t, a), end(t, h)) } else { (end(t, a), start(t, h)) };
    } else if forward {
        h = next(t, h);
    } else {
        a = next(t, a);
    }
    (a, h)
}

fn insert_key(v: &mut Vim, t: &str, p: usize) -> usize {
    v.mode = Mode::Normal;
    let typed = v.typing.take();
    let text: Vec<Key> = typed.as_ref().and_then(|x| t.get(x.1..p)).unwrap_or_default().chars().map(Key::Ch).chain([Key::Esc]).collect();
    if let Some(r) = v.recording.as_mut().filter(|_| v.depth == 0) {
        r.1.extend(&text);
    }
    if let Some((mut keys, _)) = typed.filter(|x| !x.0.is_empty()) {
        keys.extend(text);
        v.change = keys;
    }
    if p > start(t, p) { prev(t, p) } else { p }
}

pub fn press(v: &mut Vim, text: &str, sel: (usize, usize), key: Key) -> Out {
    let mut t = text.to_string();
    let mut p = sel.1.min(t.len());
    let out = |t: String, a: usize, f: usize, act| Out { text: t, anchor: a, focus: f, act };
    if v.mode == Mode::Insert {
        if key == Key::Esc {
            p = insert_key(v, &t, p);
        }
        return out(t, p, p, None);
    }
    if v.depth == 0 {
        if key == Key::Ch('q') && v.pending.is_empty() && v.search.is_none() && let Some((name, keys)) = v.recording.take() {
            v.macros.insert(name, keys);
            return out(t, sel.0, sel.1, None);
        }
        if let Some(r) = &mut v.recording {
            r.1.push(key);
        }
    }
    if let Some(q) = &mut v.search {
        match key {
            Key::Ch(c) => q.push(c),
            Key::Back if !q.is_empty() => {
                q.pop();
            }
            Key::Enter => {
                v.word = v.search.take().unwrap_or_default();
                p = search(&t, p, &v.word, false).unwrap_or(p);
            }
            _ => v.search = None,
        }
        return out(t, p, p, None);
    }
    if matches!(v.mode, Mode::Visual | Mode::Line) && sel != shown(v, &t) {
        v.rest();
    }
    let visual_on = v.mode != Mode::Normal;
    if !visual_on {
        p = on(&t, p);
    }
    let ch = match key {
        Key::Ch(c) => c,
        Key::Page(forward) => {
            if v.pending.is_empty() {
                v.pending.push_str(HALF_PAGE);
            }
            if forward { 'j' } else { 'k' }
        }
        Key::Back => 'h',
        Key::Enter => 'j',
        Key::Redo => {
            v.pending.clear();
            return out(t, p, p, Some(Act::Redo));
        }
        Key::Esc => {
            v.pending.clear();
            if visual_on {
                v.mode = Mode::Normal;
                p = on(&t, v.head);
            }
            return out(t, p, p, None);
        }
    };
    if ch == '/' && v.pending.is_empty() && !visual_on {
        v.search = Some(String::new());
        return out(t, p, p, None);
    }
    v.pending.push(ch);
    let c = match parse(&v.pending, visual_on) {
        Parsed::More => return out(t, sel.0, sel.1, None),
        Parsed::Bad => {
            v.pending.clear();
            return out(t, sel.0, sel.1, None);
        }
        Parsed::Done(c) => c,
    };
    let keys: Vec<Key> = std::mem::take(&mut v.pending).chars().map(Key::Ch).collect();
    v.to = c.reg;
    if visual_on {
        let done = visual(v, &mut t, &c);
        if v.mode == Mode::Insert {
            p = done.unwrap_or(p);
            v.typing = Some((Vec::new(), p));
            return out(t, p, p, None);
        }
        if v.mode == Mode::Normal {
            p = done.unwrap_or(p);
            return out(t, p, p, None);
        }
        let (a, f) = shown(v, &t);
        return out(t, a, f, None);
    }
    if c.op.is_none() {
        match (c.name, c.arg) {
            ('.', _) => {
                let change = v.change.clone();
                let done = play(v, t, p, &change);
                v.change = change;
                return done;
            }
            ('q', Some(name)) => {
                v.recording = Some((name, Vec::new()));
                return out(t, p, p, None);
            }
            ('@', Some(name)) => {
                v.last_macro = if name == '@' { v.last_macro } else { Some(name) };
                let keys = v.last_macro.and_then(|n| v.macros.get(&n)).cloned().unwrap_or_default();
                return play(v, t, p, &keys.repeat(c.count.unwrap_or(1).min(1000)));
            }
            _ => {}
        }
    }
    let (q, act) = normal(v, &mut t, p, &c);
    if v.mode == Mode::Insert {
        v.typing = Some((keys, q));
    } else if t != text {
        v.change = keys;
    }
    if matches!(v.mode, Mode::Visual | Mode::Line) {
        let (a, f) = shown(v, &t);
        return out(t, a, f, None);
    }
    out(t, q, q, act)
}

fn play(v: &mut Vim, mut t: String, p: usize, keys: &[Key]) -> Out {
    let (mut a, mut f) = (p, p);
    if v.depth < 10 {
        v.depth += 1;
        for k in keys {
            if let (Mode::Insert, Key::Ch(c)) = (v.mode, *k) {
                t.insert(f, c);
                f += c.len_utf8();
                a = f;
                continue;
            }
            let o = press(v, &t, (a, f), *k);
            (t, a, f) = (o.text, o.anchor, o.focus);
        }
        v.depth -= 1;
    }
    Out { text: t, anchor: a, focus: f, act: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, keys: &str) -> String {
        let (before, after) = text.split_once('|').unwrap();
        let mut t = format!("{before}{after}");
        let (mut a, mut f) = (before.len(), before.len());
        let mut v = Vim::default();
        for c in keys.chars() {
            let key = match c {
                '\u{1b}' => Key::Esc,
                '\n' => Key::Enter,
                c => Key::Ch(c),
            };
            if v.mode == Mode::Insert && key != Key::Esc {
                t.replace_range(a.min(f)..a.max(f), "");
                t.insert(a.min(f), c);
                f = a.min(f) + c.len_utf8();
                a = f;
                continue;
            }
            let o = press(&mut v, &t, (a, f), key);
            (t, a, f) = (o.text, o.anchor, o.focus);
        }
        t.insert(f, '|');
        if a != f {
            t.insert(if a > f { a + 1 } else { a }, '^');
        }
        t
    }

    fn each(cases: &[(&str, &str, &str)]) {
        for (from, keys, want) in cases {
            assert_eq!(run(from, keys), *want, "{from:?} {keys:?}");
        }
    }

    #[test]
    fn registers_marks_macros_and_pages() {
        each(&[
            ("|one two", "\"ayw\"byy$\"ap", "one twoone| "),
            ("|ab\ncd", "majl`a", "|ab\ncd"),
            ("x|y\nz", "mbG`bx", "|x\nz"),
            ("|a\nb\nc", "qaIx\u{1b}jq@a@@", "xa\nxb\n|xc"),
            ("|abcdef", "qqxq3@q", "|ef"),
            ("|ab", "qaq@a", "|ab"),
            ("|ab", "qa@aq@a", "|ab"),
        ]);
        let text = "n\n".repeat(30);
        let mut v = Vim::default();
        let down = press(&mut v, &text, (0, 0), Key::Page(true));
        assert_eq!(down.focus, 24);
        assert_eq!(press(&mut v, &text, (24, 24), Key::Page(false)).focus, 0);
    }

    #[test]
    fn motions() {
        each(&[
            ("|one two, three", "w", "one |two, three"),
            ("|one two, three", "3w", "one two, |three"),
            ("one two|, three", "b", "one |two, three"),
            ("|one two", "e", "on|e two"),
            ("  a b|c", "0", "|  a bc"),
            ("  a b|c", "^", "  |a bc"),
            ("|abc\nde", "$", "ab|c\nde"),
            ("ab|c\nd\nefg", "j", "abc\n|d\nefg"),
            ("ab|c\nd\nefg", "jj", "abc\nd\nef|g"),
            ("a\nb\n|c", "gg", "|a\nb\nc"),
            ("|a\nb\nc", "G", "a\nb\n|c"),
            ("|a\nb\n", "Gj", "a\n|b\n"),
            ("|a\nb\nc", "2G", "a\n|b\nc"),
            ("|a-b-c-", "2f-", "a-b|-c-"),
            ("|a-b-c-", "t-;", "a-|b-c-"),
            ("a-b-|c-", "F-,", "a-b-c|-"),
            ("|f(a(b)c)d", "%", "f(a(b)c|)d"),
            ("éé |ñ", "h", "éé| ñ"),
        ]);
    }

    #[test]
    fn operators_and_objects() {
        each(&[
            ("|one two three", "dw", "|two three"),
            ("one |two\nx", "dw", "one| \nx"),
            ("|one two three", "d2w", "|three"),
            ("|one two", "cwxy\u{1b}", "x|y two"),
            ("one t|wo three", "diw", "one | three"),
            ("one t|wo three", "daw", "one |three"),
            ("say \"h|i there\" ok", "di\"", "say \"|\" ok"),
            ("say \"h|i there\" ok", "da\"", "say | ok"),
            ("f(a, (b|), c) x", "di(", "f(a, (|), c) x"),
            ("f(a|, b) x", "da(", "f| x"),
            ("a\nb|b\nc\n\nd", "dip", "|\nd"),
            ("a\nb|b\nc", "dd", "a\n|c"),
            ("a\nb\n|c", "dd", "a\n|b"),
            ("|a\nb\nc", "2dd", "|c"),
            ("a\n  b|b\nc", "ccz\u{1b}", "a\n  |z\nc"),
            ("|a\nb", "yyp", "a\n|a\nb"),
            ("a\n|b", "yyP", "a\n|b\nb"),
            ("ab|cd", "D", "a|b"),
            ("ab|cd", "CZ\u{1b}", "ab|Z"),
            ("|abc", "x", "|bc"),
            ("ab|c", "x", "a|b"),
            ("|abc", "sZ\u{1b}", "|Zbc"),
            ("|abc", "2rz", "z|zc"),
            ("a|\n  b\nc", "3J", "a b| c"),
            ("|ab cd", "dwP", "ab| cd"),
            ("|aBc", "3~", "Ab|C"),
            ("|a\nb", ">>", "    |a\nb"),
            ("      |a", "<<", "  |a"),
            ("|a(bc)d", "df)", "|d"),
        ]);
    }

    #[test]
    fn inserting_repeating_and_visual() {
        each(&[
            ("a|c", "ib\u{1b}", "a|bc"),
            ("a|c", "ab\u{1b}", "ac|b"),
            ("  a|b", "I-\u{1b}", "  |-ab"),
            ("|ab", "A!\u{1b}", "ab|!"),
            ("  |a\nz", "ob\u{1b}", "  a\n  |b\nz"),
            ("  |a", "Ob\u{1b}", "  |b\n  a"),
            ("|one two three", "dw.", "|three"),
            ("|one two", "cwx\u{1b}w.", "x |x"),
            ("|abcdef", "2x.", "|ef"),
            ("|abcd", "vl", "^ab|cd"),
            ("|abcd", "vld", "|cd"),
            ("ab|cd", "vhhy$p", "abcdab|c"),
            ("a\n|b\nc\nd", "Vjd", "a\n|d"),
            ("|a\nb", "Vj>", "    |a\n    b"),
            ("x (a|b) y", "vi(d", "x (|) y"),
            ("|one two one", "/two\n", "one |two one"),
            ("|one two one", "/one\nn", "|one two one"),
            ("|one two one", "/one\nN", "|one two one"),
            ("one |two one", "vw\u{1b}", "one two |one"),
        ]);
    }

    #[test]
    fn undo_and_redo_are_left_to_the_editor() {
        let mut v = Vim::default();
        assert_eq!(press(&mut v, "a", (0, 0), Key::Ch('u')).act, Some(Act::Undo));
        assert_eq!(press(&mut v, "a", (0, 0), Key::Redo).act, Some(Act::Redo));
    }
}
