use std::collections::HashMap;
use std::rc::Rc;

use rune::tok::Family;
use rune::{LineFill, Span, TextDecoration, TextEdit};

use crate::md::{self, Block, Ink, Kind, R};
use crate::theme::{Theme, hex};

pub const GLYPHS: Family = Family::Named("Mike Glyphs");

#[derive(Default, Clone)]
pub struct Paint {
    pub spans: Vec<Span>,
    pub hide: Vec<R>,
    pub swap: Vec<(R, String)>,
    pub fam: Vec<(R, Family)>,
    pub fills: Vec<LineFill>,
    pub deco: Vec<TextDecoration>,
    pub links: Vec<(R, String)>,
    pub math: Vec<(R, f32)>,
}

#[derive(Clone)]
pub struct Fonts {
    pub head: Family,
    pub size: f32,
}

pub fn size(n: u8) -> f32 {
    match n {
        1 => 26.0,
        2 => 22.0,
        3 => 18.0,
        _ => 17.0,
    }
}

pub fn ink(t: &str, r: R, raw: bool, th: &Theme, p: &mut Paint) {
    let mut toks = Vec::new();
    md::inline(t, r, &mut toks);
    for k in toks {
        let b = k.body.clone();
        let sp = Span::new(b.start, b.end);
        let mut marks = true;
        match k.ink {
            Ink::Bold => p.spans.push(sp.bold()),
            Ink::Italic => p.spans.push(sp.italic()),
            Ink::Strike => p.deco.push(TextDecoration::strikethrough(b.clone())),
            Ink::Under => p.deco.push(TextDecoration::underline(b.clone())),
            Ink::Mark => {
                let mut s = sp;
                s.bg = Some(th.mark);
                p.spans.push(s);
            }
            Ink::Code => {
                let mut s = sp.mono().size(15.0);
                s.bg = Some(th.sunk.mix(th.line, 0.5));
                s.bg_pad = 1.0;
                p.spans.push(s);
            }
            Ink::Wiki | Ink::Link => {
                let d = &t[k.dest.clone()];
                let url = d.contains("://") || d.starts_with("mailto:");
                p.links.push((k.at.clone(), if url { format!("u:{d}") } else { format!("{}:{d}", if k.ink == Ink::Wiki { 'n' } else { 'm' }) }));
                p.spans.push(sp.color(th.acc));
                p.deco.push(line(b.clone(), th));
                if t.as_bytes()[k.at.start] == b'!' {
                    marks = k.ink == Ink::Link;
                }
            }
            Ink::Url => {
                p.links.push((k.at.clone(), format!("u:{}", &t[k.dest.clone()])));
                p.spans.push(sp.color(th.acc));
                p.deco.push(line(b.clone(), th));
            }
            Ink::Tag => {
                let (bg, fg) = th.label("green");
                let mut s = Span::new(k.at.start, k.at.end).color(fg).size(15.0);
                s.bg = Some(bg);
                s.bg_pad = 1.0;
                p.spans.push(s);
                p.links.push((k.at.clone(), format!("t:{}", &t[k.dest.clone()])));
                continue;
            }
            Ink::Foot => {
                let def = t[..k.at.start].chars().next_back().is_none_or(|c| c == '\n') && t[k.at.end..].starts_with(':');
                if def && !raw {
                    let mark = k.at.start..k.at.end + 1;
                    p.links.push((mark.clone(), format!("b:{}", &t[k.dest.clone()])));
                    p.spans.push(Span::new(mark.start, mark.end).color(th.acc));
                    p.swap.push((mark, format!("{}. \u{21a9}", &t[k.dest.clone()])));
                    continue;
                }
                p.links.push((k.at.clone(), format!("f:{}", &t[k.dest.clone()])));
                p.spans.push(Span::new(k.at.start, k.at.end).size(if raw { 14.0 } else { 19.0 }).color(th.mut_));
                if !raw && t[k.at.clone()].starts_with("[^") {
                    p.swap.push((k.at.clone(), sup(&t[k.dest.clone()])));
                }
                continue;
            }
            Ink::Math => {
                p.spans.push(Span::new(k.at.start, k.at.end).mono().size(15.0).color(th.mut_));
                if !raw {
                    p.math.push((k.at.clone(), 1.0));
                }
                continue;
            }
            Ink::BlockId if !raw && t[k.dest.clone()].starts_with("c-") => {
                let mark = k.dest.start - 1..k.dest.end;
                p.swap.push((mark.clone(), "\u{e006}".into()));
                p.fam.push((mark.clone(), GLYPHS));
                p.spans.push(Span::new(mark.start, mark.end).color(th.acc).size(15.0));
                p.links.push((mark, format!("k:{}", &t[k.dest.clone()])));
                continue;
            }
            Ink::Comment | Ink::BlockId => {
                if raw { p.spans.push(Span::new(k.at.start, k.at.end).color(th.faint)) } else { p.hide.push(k.at.clone()) }
                continue;
            }
            Ink::Color | Ink::Back => {
                let v = t[k.dest.clone()].trim();
                let c = hex(v).or_else(|| crate::theme::LABELS.contains(&v).then(|| if k.ink == Ink::Color { th.label(v).1 } else { th.label(v).0 }));
                if let Some(c) = c {
                    let mut s = sp;
                    if k.ink == Ink::Color { s.color = Some(c) } else { s.bg = Some(c) }
                    p.spans.push(s);
                }
            }
            Ink::Escape => {}
        }
        if marks {
            for m in [k.at.start..b.start, b.end..k.at.end] {
                if m.is_empty() {
                    continue;
                }
                if raw { p.spans.push(Span::new(m.start, m.end).color(th.faint)) } else { p.hide.push(m) }
            }
        }
    }
}

fn sup(n: &str) -> String {
    if n.bytes().all(|b| b.is_ascii_digit()) { n.bytes().map(|b| ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][(b - b'0') as usize]).collect() } else { format!("[{n}]") }
}

pub fn lost(p: &mut Paint, th: &Theme, found: &dyn Fn(&str, bool) -> bool) {
    for (r, id) in &p.links {
        let Some((k @ ("n" | "m"), d)) = id.split_once(':') else { continue };
        let d = d.split('#').next().unwrap_or("");
        if !d.is_empty() && !found(d, k == "m") {
            p.spans.push(Span::new(r.start, r.end).color(th.faint));
        }
    }
}

pub fn dates(t: &str, r: R, done: bool, th: &Theme, p: &mut Paint) {
    let today = jiff::ZonedDateTime::now().date();
    let s = &t[r.clone()];
    for (i, c) in s.char_indices() {
        if !matches!(c, '📅' | '⏳' | '🛫' | '✅' | '➕' | '⏰') {
            continue;
        }
        let rest = &s[i + c.len_utf8()..];
        let gap = rest.len() - rest.trim_start_matches([' ', '\u{fe0f}']).len();
        let Some(d) = rest.get(gap..gap + 10).and_then(|d| d.parse::<jiff::civil::Date>().ok()) else { continue };
        let time = crate::remind::stamp(&rest[gap..]).filter(|_| c == '⏰' && rest.get(gap + 11..gap + 16).is_some_and(|x| x.parse::<jiff::civil::Time>().is_ok()));
        let at = r.start + i..r.start + i + c.len_utf8() + gap + if time.is_some() { 16 } else { 10 };
        let word = match c {
            '✅' => "done ",
            '⏳' => "planned ",
            '🛫' => "starts ",
            '➕' => "added ",
            '⏰' => "⏰ ",
            _ => "",
        };
        let f = if d.year() == today.year() { "%-d %b" } else { "%-d %b %Y" };
        let clock = time.map_or_else(String::new, |x| x.strftime(" %H:%M").to_string());
        p.swap.push((at.clone(), format!("{word}{}{clock}", d.strftime(f))));
        let late = c == '📅' && !done && d < today;
        let (bg, fg) = if late { th.label("red") } else { (th.sunk.mix(th.line, 0.5), th.mut_) };
        let mut sp = Span::new(at.start, at.end).color(fg).size(14.0);
        sp.bg = Some(bg);
        sp.bg_pad = 1.0;
        p.spans.push(sp);
    }
}

fn line(r: R, th: &Theme) -> TextDecoration {
    TextDecoration::underline(r).color(th.icon)
}

pub fn head(t: &str, b: &Block, n: u8, raw: bool, th: &Theme, f: &Fonts, p: &mut Paint) {
    p.spans.push(Span::new(b.at.start, b.at.end).size(size(n) * f.size / 17.0).bold());
    if f.head != Family::Sans {
        p.fam.push((b.at.clone(), f.head));
    }
    let was = p.math.len();
    ink(t, b.mark..b.at.end, raw, th, p);
    p.math[was..].iter_mut().for_each(|m| m.1 = size(n) / 17.0);
    if raw {
        p.spans.push(Span::new(b.at.start, b.mark).color(th.faint));
    } else {
        p.hide.push(b.at.start..b.mark);
    }
}

pub fn item(t: &str, b: &Block, raw: bool, before: bool, th: &Theme, p: &mut Paint) {
    let ws = t[b.at.start..b.mark].len() - t[b.at.start..b.mark].trim_start().len();
    let level = b.indent as usize / 2;
    let pad = "\u{2003}".repeat(level.div_ceil(2)) + if level > 1 { "\u{2002}" } else { "" };
    let body = if b.task.is_some() { (b.mark + 4).min(b.at.end) } else { b.mark };
    if !before {
        if let Some(s) = b.task {
            let g = match s {
                b'x' | b'X' => '\u{e001}',
                b'/' => '\u{e003}',
                b'-' => '\u{e004}',
                _ => '\u{e000}',
            };
            p.swap.push((b.at.start..body, format!("{pad}{g}")));
            p.fam.push((b.at.start..body, GLYPHS));
            p.spans.push(Span::new(b.at.start, body).color(if g == '\u{e001}' { th.acc } else { th.icon }));
        } else if !t.as_bytes()[b.at.start + ws].is_ascii_digit() {
            p.swap.push((b.at.start..b.mark, format!("{pad}{}", if level == 0 { '\u{e002}' } else { '\u{e005}' })));
            p.fam.push((b.at.start..b.mark, GLYPHS));
            p.spans.push(Span::new(b.at.start, b.mark).color(th.icon));
        } else {
            if ws > 0 {
                p.swap.push((b.at.start..b.at.start + ws, pad));
            }
            p.spans.push(Span::new(b.at.start + ws, b.mark).color(th.mut_));
        }
    }
    if matches!(b.task, Some(b'x' | b'X' | b'-')) {
        p.spans.push(Span::new(body, b.at.end).color(th.faint));
        p.deco.push(TextDecoration::strikethrough(body..b.at.end));
    }
    ink(t, body..b.at.end, raw, th, p);
    if b.task.is_some() && !raw {
        dates(t, body..b.at.end, matches!(b.task, Some(b'x' | b'X' | b'-')), th, p);
    }
}

#[derive(Default)]
pub struct Sheet {
    pub paint: Paint,
    pub spans: Rc<[Span]>,
    pub widgets: Vec<(usize, Block, bool)>,
    pub blocks: Vec<Block>,
}

pub fn tucked(fold: &mut Option<(u8, u16)>, b: &Block, folded: &[usize]) -> bool {
    if let Some((level, indent)) = *fold {
        let stop = match b.kind {
            Kind::Head(n) => level > 0 && n <= level,
            Kind::Blank => false,
            _ => level == 0 && b.indent <= indent,
        };
        if !stop {
            return true;
        }
        *fold = None;
    }
    if folded.contains(&b.at.start) {
        *fold = match b.kind {
            Kind::Head(n) => Some((n, 0)),
            Kind::Item => Some((0, b.indent)),
            _ => None,
        };
    }
    false
}

pub fn folds(bs: &[Block], folded: &[usize]) -> Vec<(usize, bool)> {
    let mut fold = None;
    let mut out = Vec::new();
    for (i, b) in bs.iter().enumerate() {
        if tucked(&mut fold, b, folded) {
            continue;
        }
        let next = || bs[i + 1..].iter().find(|n| n.kind != Kind::Blank);
        let holds = match b.kind {
            Kind::Head(n) => next().is_some_and(|x| !matches!(x.kind, Kind::Head(m) if m <= n)),
            Kind::Item => next().is_some_and(|x| x.indent > b.indent),
            _ => false,
        };
        if holds {
            out.push((b.at.start, folded.contains(&b.at.start)));
        }
    }
    out
}

pub struct Look<'a> {
    pub th: &'a Theme,
    pub fonts: &'a Fonts,
    pub source: bool,
    pub folded: &'a [usize],
    pub only: Option<R>,
    pub finds: &'a [R],
    pub focused: bool,
    pub found: &'a dyn Fn(&str, bool) -> bool,
    pub colours: Option<&'a HashMap<String, String>>,
}

pub fn tint(th: &Theme, colours: &HashMap<String, String>, p: &mut Paint) {
    for (r, id) in &p.links {
        let Some(c) = id.strip_prefix("t:").and_then(|tag| colours.get(&format!("#{}", tag.to_lowercase()))) else { continue };
        let (bg, fg) = th.label(c);
        for s in p.spans.iter_mut().filter(|s| s.start as usize == r.start && s.end as usize == r.end) {
            (s.bg, s.color) = (Some(bg), Some(fg));
        }
    }
}

pub fn sheet(t: &str, sel: (usize, usize), k: &Look) -> Sheet {
    let mut s = Sheet::default();
    let th = k.th;
    let bs = md::blocks(t, if k.source { 0 } else { md::front(t) });
    if k.source {
        let mut p = Paint::default();
        for b in &bs {
            if matches!(b.kind, Kind::Head(_)) {
                p.spans.push(Span::new(b.at.start, b.at.end).bold());
            } else if !matches!(b.kind, Kind::Code | Kind::Math) {
                ink(t, b.at.clone(), true, th, &mut p);
            }
        }
        s.paint = p;
    } else {
        let p = &mut s.paint;
        let (lo, hi) = (sel.0.min(sel.1), sel.0.max(sel.1));
        let mut anchor: Option<usize> = None;
        let front = md::front(t);
        if front > 0 {
            p.hide.push(0..front);
        }
        let mut fold: Option<(u8, u16)> = None;
        for b in &bs {
            if tucked(&mut fold, b, k.folded) || k.only.as_ref().is_some_and(|r| !r.contains(&b.at.start)) {
                p.hide.push(b.at.start.saturating_sub(1)..b.at.end);
                continue;
            }
            let on = k.focused && lo <= b.at.end && hi >= b.at.start;
            if b.rich() {
                if on {
                    if b.kind != Kind::Rule {
                        let mut f = Span::new(b.at.start, b.at.end);
                        if !matches!(b.kind, Kind::Callout | Kind::Embed) {
                            f = f.mono().size(14.0);
                        }
                        p.spans.push(f);
                        p.fills.push(LineFill::new(b.at.start, b.at.end).bg(th.sunk).radius(14.0).outset(crate::block::OUT, 4.0));
                    }
                    let live = b.kind == Kind::Math || (b.kind == Kind::Code && &t[b.lang.clone()] == "mermaid");
                    if live {
                        s.widgets.push((b.at.end, b.clone(), true));
                    }
                    anchor = Some(b.at.end);
                } else {
                    match anchor {
                        Some(a) => {
                            p.hide.push(b.at.start - 1..b.at.end);
                            s.widgets.push((a, b.clone(), false));
                        }
                        None => {
                            p.hide.push(b.at.clone());
                            p.spans.push(Span::new(b.at.start, b.at.end).size(1.0));
                            s.widgets.push((b.at.start, b.clone(), false));
                        }
                    }
                }
                continue;
            }
            anchor = Some(b.at.end);
            match b.kind {
                Kind::Head(n) => head(t, b, n, on, th, k.fonts, p),
                Kind::Item => item(t, b, on, on && lo < b.mark, th, p),
                Kind::Quote => {
                    p.fills.push(LineFill::new(b.at.start, b.at.end).left_bar(3.0, th.strong).radius(1.5).outset_x(0.0));
                    p.spans.push(Span::new(b.at.start, b.at.end).color(th.mut_));
                    let mut i = b.at.start;
                    for l in t[b.at.clone()].split_inclusive('\n') {
                        let m = i + if l.starts_with("> ") { 2 } else { 1 };
                        let e = i + l.trim_end_matches('\n').len();
                        p.swap.push((i..m.min(e), "\u{2003}".into()));
                        ink(t, m.min(e)..e, on, th, p);
                        i += l.len();
                    }
                }
                Kind::Comment if !on && t[b.at.clone()].starts_with("%%comment") => {
                    p.hide.push(b.at.start.saturating_sub(1)..b.at.end);
                }
                Kind::Comment => {
                    p.spans.push(Span::new(b.at.start, b.at.end).color(th.faint));
                }
                Kind::Para => ink(t, b.at.clone(), on, th, p),
                _ => {}
            }
        }
    }
    lost(&mut s.paint, th, k.found);
    let lt = s.paint.hide.iter().map(|r| r.end).max().unwrap_or(0) > t.len();
    debug_assert!(!lt);
    for r in k.finds {
        let mut f = Span::new(r.start, r.end);
        f.bg = Some(th.mark);
        s.paint.spans.push(f);
    }
    s.blocks = bs;
    if let Some(c) = k.colours {
        tint(th, c, &mut s.paint);
    }
    s.spans = std::mem::take(&mut s.paint.spans).into();
    s
}

pub fn words(t: &str) -> usize {
    let cjk = |c: char| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff);
    t.split_whitespace().map(|w| w.chars().filter(|c| cjk(*c)).count() + usize::from(w.chars().any(|c| c.is_alphanumeric() && !cjk(c)))).sum()
}

pub fn line_of(t: &str, at: usize) -> R {
    let s = t[..at].rfind('\n').map_or(0, |i| i + 1);
    let e = t[at..].find('\n').map_or(t.len(), |i| at + i);
    s..e
}

pub fn put(e: &mut TextEdit, r: R, s: &str, caret: usize) {
    e.set_selection(r.start, r.end);
    e.insert(s);
    e.set_caret(caret.min(e.text.len()));
}

pub fn enter(e: &mut TextEdit) -> bool {
    let (a, b) = e.range();
    if a != b {
        return false;
    }
    let l = line_of(&e.text, a);
    let s = &e.text[l.clone()];
    if let Some((ind, m, task)) = md::item(s) {
        let body = m + if task.is_some() { 4.min(s.len() - m) } else { 0 };
        if a < l.start + m {
            return false;
        }
        if s[body.min(s.len())..].trim().is_empty() {
            if ind > 0 {
                return outdent(e);
            }
            put(e, l.clone(), "", l.start);
            return true;
        }
        let mark = &s[ind..m];
        let mark = match mark.trim_end().trim_end_matches(['.', ')']).parse::<u32>() {
            Ok(n) => format!("{}{}", n + 1, &mark[mark.find(['.', ')']).unwrap_or(0)..]),
            _ => mark.to_string(),
        };
        let new = format!("\n{}{mark}{}", &s[..ind], if task.is_some() { "[ ] " } else { "" });
        e.insert(&new);
        return true;
    }
    if let Some(rest) = s.strip_prefix('>') {
        if rest.trim().is_empty() {
            put(e, l.clone(), "", l.start);
        } else {
            e.insert("\n> ");
        }
        return true;
    }
    false
}

fn lines_in(e: &TextEdit) -> R {
    let (a, b) = e.range();
    line_of(&e.text, a).start..line_of(&e.text, b).end
}

fn each_line(e: &mut TextEdit, f: impl Fn(&str) -> String) {
    let (a, b) = e.range();
    let r = lines_in(e);
    let old = e.text[r.clone()].to_string();
    let new: Vec<_> = old.split('\n').map(&f).collect();
    let new = new.join("\n");
    let first = old.split('\n').next().map_or(0, |l| f(l).len() as isize - l.len() as isize);
    let d = new.len() as isize - old.len() as isize;
    e.set_selection(r.start, r.end);
    e.insert(&new);
    let na = (a as isize + first).max(r.start as isize) as usize;
    let nb = (b as isize + d).max(na as isize) as usize;
    if a == b { e.set_caret(na.min(e.text.len())) } else { e.set_selection(na, nb.min(e.text.len())) }
}

pub fn indent(e: &mut TextEdit) -> bool {
    let r = lines_in(e);
    if !e.text[r].lines().any(|l| md::item(l).is_some()) {
        return false;
    }
    each_line(e, |l| format!("    {l}"));
    true
}

pub fn outdent(e: &mut TextEdit) -> bool {
    let r = lines_in(e);
    if !e.text[r].lines().any(|l| l.starts_with([' ', '\t'])) {
        return false;
    }
    each_line(e, |l| {
        let n = if l.starts_with('\t') { 1 } else { l.bytes().take(4).take_while(|b| *b == b' ').count() };
        l[n..].to_string()
    });
    true
}

pub fn wrap(e: &mut TextEdit, m: &str, end: &str) {
    let (a, b) = e.range();
    let t = &e.text;
    if a >= m.len() && t[..a].ends_with(m) && t[b..].starts_with(end) {
        let inner = t[a..b].to_string();
        let r = a - m.len()..b + end.len();
        put(e, r.clone(), &inner, r.start + inner.len());
        e.set_selection(r.start, r.start + inner.len());
        return;
    }
    let s = format!("{m}{}{end}", &t[a..b]);
    put(e, a..b, &s, a + m.len());
    if a != b {
        e.set_selection(a + m.len(), b + m.len());
    }
}

fn bare(l: &str) -> &str {
    let l = l.trim_start();
    if let Some((i, m, t)) = md::item(l) {
        return l[i..].get(m - i + if t.is_some() { 4 } else { 0 }..).unwrap_or("");
    }
    let h = l.bytes().take_while(|b| *b == b'#').count();
    if h > 0 && h < 7 && l.as_bytes().get(h) == Some(&b' ') {
        return &l[h + 1..];
    }
    l.strip_prefix("> ").unwrap_or(l)
}

pub fn turn(e: &mut TextEdit, to: &str) {
    match to {
        "code" => {
            let r = lines_in(e);
            let s = format!("```\n{}\n```", &e.text[r.clone()]);
            put(e, r.clone(), &s, r.start + 3);
        }
        "callout" => {
            let r = lines_in(e);
            let s = format!("> [!note]\n> {}", e.text[r.clone()].replace('\n', "\n> "));
            put(e, r.clone(), &s, r.start + s.len());
        }
        _ => each_line(e, |l| format!("{}{to}{}", if to.starts_with(['-', '1']) { &l[..l.len() - l.trim_start().len()] } else { "" }, bare(l))),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub at: R,
    pub indent: u16,
    pub kind: Kind,
}

pub fn units(t: &str) -> Vec<Unit> {
    let bs = md::blocks(t, md::front(t));
    let mut out = Vec::new();
    let mut i = 0;
    while i < bs.len() {
        let b = &bs[i];
        i += 1;
        if b.kind == Kind::Blank {
            continue;
        }
        let mut end = b.at.end;
        if b.kind == Kind::Para {
            while bs.get(i).is_some_and(|n| n.kind == Kind::Para) {
                end = bs[i].at.end;
                i += 1;
            }
        } else if b.kind == Kind::Item {
            end = bs[i..].iter().take_while(|n| n.kind != Kind::Blank && n.indent > b.indent).last().map_or(end, |n| n.at.end);
        }
        let end = b.at.start + t[b.at.start..end].trim_end().len();
        out.push(Unit { at: b.at.start..end, indent: b.indent, kind: b.kind });
    }
    out
}

fn join(a: &str, b: &str) -> String {
    let (a, b) = (a.trim_end_matches('\n'), b.trim_start_matches('\n'));
    if a.is_empty() || b.is_empty() {
        return format!("{a}{b}");
    }
    let item = |l: Option<&str>| l.is_some_and(|l| md::item(l).is_some());
    let gap = if item(a.lines().last()) && item(b.lines().next()) { "\n" } else { "\n\n" };
    format!("{a}{gap}{b}")
}

pub fn move_unit(t: &str, from: usize, to: usize, shift: i32) -> Option<(String, usize)> {
    let us = units(t);
    let u = us.iter().find(|u| u.at.start == from)?;
    if to > u.at.start && to <= u.at.end {
        return None;
    }
    let (before, after) = (t[..u.at.start].trim_end_matches('\n'), t[u.at.end..].trim_start_matches('\n'));
    let rest = join(before, after);
    let at = match to {
        _ if to == u.at.start => before.len(),
        _ if to < u.at.start => to,
        _ => rest.len().saturating_sub(t.len() - to),
    };
    let head = rest[..at].trim_end_matches('\n');
    let mut block = t[u.at.clone()].to_string();
    if u.kind == Kind::Item && shift != 0 {
        let top = head.lines().last().and_then(md::item).map_or(0, |(i, ..)| i as i32 + 4);
        let delta = (u.indent as i32 + shift * 4).clamp(0, top) - u.indent as i32;
        block = block.split('\n').map(|l| if delta >= 0 { format!("{}{l}", " ".repeat(delta as usize)) } else { l[l.len().min(l.len() - l.trim_start().len()).min(-delta as usize)..].to_string() }).collect::<Vec<_>>().join("\n");
    }
    let start = join(head, &block).len() - block.len();
    let mut out = join(&join(head, &block), &rest[at..]);
    if t.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    (out != t).then_some((out, start))
}

pub fn unit_at(t: &str, at: usize) -> Option<Unit> {
    units(t).into_iter().rfind(|u| u.at.start <= at && at <= u.at.end)
}

pub fn grow(t: &str, a: usize, b: usize, focus: usize, down: bool) -> Option<(usize, usize)> {
    let us = units(t);
    let (from, to) = (unit_at(t, a)?.at, unit_at(t, b)?.at);
    let (lo, hi) = (from.start.min(to.start), from.end.max(to.end));
    let many = us.iter().any(|u| u.at.start >= lo && u.at.start <= hi && u.at.end < hi);
    let next = || us.iter().find(|u| u.at.start > hi).map_or(hi, |u| u.at.end);
    let prev = || us.iter().rev().find(|u| u.at.end < lo).map_or(lo, |u| u.at.start);
    Some(match (down, focus >= hi || !many) {
        (true, true) => (lo, next()),
        (true, false) if focus <= lo => (hi, us.iter().find(|u| u.at.start > lo).map_or(lo, |u| u.at.start)),
        (true, false) => (lo, next()),
        (false, _) if focus >= hi && many => (lo, us.iter().rev().find(|u| u.at.end < hi).map_or(hi, |u| u.at.end)),
        (false, _) => (hi, prev()),
    })
}

pub fn within(t: &str, at: usize) -> R {
    let us = units(t);
    let Some(u) = us.iter().find(|u| u.at.start == at) else { return 0..t.len() };
    match u.kind {
        Kind::Head(n) => u.at.start..us.iter().find(|x| x.at.start > at && matches!(x.kind, Kind::Head(m) if m <= n)).map_or(t.len(), |x| x.at.start),
        _ => u.at.clone(),
    }
}

fn hop(e: &mut TextEdit, up: bool) -> bool {
    let (a, b) = e.range();
    let us = units(&e.text);
    let whole = us.iter().any(|u| u.at.start == a) && us.iter().any(|u| u.at.end == b);
    if a == b || !whole {
        return false;
    }
    let other = if up { us.iter().rev().find(|u| u.at.end < a) } else { us.iter().find(|u| u.at.start > b) };
    let Some(o) = other else { return true };
    let to = if up { us.iter().find(|u| u.at.start > b).map_or(e.text.len(), |u| u.at.start) } else { a };
    let picked = e.text[a..b].to_string();
    if let Some((text, _)) = move_unit(&e.text, o.at.start, to, 0) {
        let at = text.match_indices(&picked).map(|x| x.0).min_by_key(|&i| i.abs_diff(a)).unwrap_or(a);
        put(e, 0..e.text.len(), &text, at);
        e.set_selection(at, at + picked.len());
    }
    true
}

pub fn move_block(e: &mut TextEdit, up: bool) {
    if hop(e, up) {
        return;
    }
    let r = lines_in(e);
    let (a, b) = e.range();
    if up && r.start > 0 {
        let p = line_of(&e.text, r.start - 1);
        let s = format!("{}\n{}", &e.text[r.clone()], &e.text[p.clone()]);
        let d = p.len() + 1;
        put(e, p.start..r.end, &s, 0);
        e.set_selection(a - d, b - d);
    } else if !up && r.end < e.text.len() {
        let n = line_of(&e.text, r.end + 1);
        let s = format!("{}\n{}", &e.text[n.clone()], &e.text[r.clone()]);
        let d = n.len() + 1;
        put(e, r.start..n.end, &s, 0);
        e.set_selection(a + d, b + d);
    }
}

pub fn colour(e: &mut TextEdit, back: bool, to: Option<&str>) {
    let (open, shut) = if back { ("<mark style=\"background:", "</mark>") } else { ("<span style=\"color:", "</span>") };
    let (mut a, mut b) = e.range();
    b = a + e.text[a..b].trim_end().len();
    e.set_selection(a, b);
    if e.text[a..b].starts_with(open) && e.text[a..b].ends_with(shut) {
        a += e.text[a..b].find('>').map_or(0, |i| i + 1);
        b -= shut.len();
    }
    let mut inner = e.text[a..b].to_string();
    let lead = e.text[..a].rfind(open).filter(|&i| e.text[i..a].find('>') == Some(a - i - 1) && e.text[b..].starts_with(shut));
    let r = lead.map_or(e.range().0..e.range().1, |i| i..b + shut.len());
    if lead.is_none() && inner.is_empty() && to.is_none() {
        return;
    }
    let start = match to {
        Some(c) => {
            let tag = format!("{open}{c}\">");
            inner = format!("{tag}{inner}{shut}");
            r.start + tag.len()
        }
        None => r.start,
    };
    let len = b - a;
    put(e, r, &inner, start);
    e.set_selection(start, start + len);
}

pub fn next_state(s: u8) -> u8 {
    if matches!(s, b'x' | b'X') { b' ' } else { b'x' }
}

const MERMAID: [&str; 24] = [
    "graph ", "graph\n", "flowchart ", "flowchart\n", "sequenceDiagram", "stateDiagram", "classDiagram", "erDiagram", "gantt", "pie\n", "pie ", "mindmap", "timeline\n", "timeline ", "journey", "gitGraph", "quadrantChart", "xychart", "sankey", "block-beta",
    "requirementDiagram", "C4", "architecture-beta", "%%{init",
];

pub fn is_mermaid(s: &str) -> bool {
    let s = s.trim_start();
    s.contains('\n') && MERMAID.iter().any(|m| s.starts_with(m)) && rune_kit::mermaid::supported(s)
}

pub fn is_ascii_art(s: &str) -> bool {
    let ls: Vec<_> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    if ls.len() < 3 {
        return false;
    }
    let boxy = |c: char| ('\u{2500}'..='\u{259f}').contains(&c);
    let n = ls.iter().filter(|l| l.chars().filter(|c| boxy(*c)).count() > 1 || l.contains("+--") || l.contains("--+") || (l.matches('|').count() > 1 && l.contains("  ")) || l.contains("--->") || l.contains("/\\") || l.contains("__")).count();
    let edge = ls.iter().any(|l| l.contains("+--") || l.chars().any(boxy) || l.contains("/\\"));
    let table = ls.get(1).is_some_and(|l| l.trim_start().starts_with("|-") || l.trim_start().starts_with("| -"));
    edge && !table && n * 10 >= ls.len() * 6
}

pub fn tsv(s: &str) -> Option<String> {
    let rows: Vec<Vec<&str>> = s.trim_end_matches('\n').lines().map(|l| l.split('\t').collect()).collect();
    let n = rows.first()?.len();
    if n < 2 || rows.len() < 2 || rows.iter().any(|r| r.len() != n) {
        return None;
    }
    let row = |r: &Vec<&str>| format!("| {} |\n", r.iter().map(|c| c.trim().replace('|', "\\|")).collect::<Vec<_>>().join(" | "));
    let mut o = row(&rows[0]);
    o.push_str(&format!("|{}\n", " --- |".repeat(n)));
    rows[1..].iter().for_each(|r| o.push_str(&row(r)));
    Some(o)
}

pub fn sum(s: &str) -> Option<f64> {
    struct P<'a>(&'a [u8], usize);
    impl P<'_> {
        fn sp(&mut self) -> u8 {
            while self.0.get(self.1) == Some(&b' ') {
                self.1 += 1;
            }
            self.0.get(self.1).copied().unwrap_or(0)
        }
        fn add(&mut self, d: u8) -> Option<f64> {
            let mut v = self.mul(d)?;
            loop {
                match self.sp() {
                    b'+' => {
                        self.1 += 1;
                        v += self.mul(d)?;
                    }
                    b'-' => {
                        self.1 += 1;
                        v -= self.mul(d)?;
                    }
                    _ => return Some(v),
                }
            }
        }
        fn mul(&mut self, d: u8) -> Option<f64> {
            let mut v = self.pow(d)?;
            loop {
                match self.sp() {
                    b'*' | b'x' => {
                        self.1 += 1;
                        v *= self.pow(d)?;
                    }
                    b'/' => {
                        self.1 += 1;
                        v /= self.pow(d)?;
                    }
                    _ => return Some(v),
                }
            }
        }
        fn pow(&mut self, d: u8) -> Option<f64> {
            let v = self.one(d)?;
            if self.sp() == b'^' {
                self.1 += 1;
                return Some(v.powf(self.pow(d.checked_sub(1)?)?));
            }
            Some(v)
        }
        fn one(&mut self, d: u8) -> Option<f64> {
            match self.sp() {
                b'-' => {
                    self.1 += 1;
                    Some(-self.one(d.checked_sub(1)?)?)
                }
                b'(' => {
                    self.1 += 1;
                    let v = self.add(d.checked_sub(1)?)?;
                    (self.sp() == b')').then(|| {
                        self.1 += 1;
                        v
                    })
                }
                _ => {
                    let s = self.1;
                    while self.0.get(self.1).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'.' | b',')) {
                        self.1 += 1;
                    }
                    let v: f64 = std::str::from_utf8(&self.0[s..self.1]).ok()?.replace(',', "").parse().ok()?;
                    if self.0.get(self.1) == Some(&b'%') {
                        self.1 += 1;
                        return Some(v / 100.0);
                    }
                    Some(v)
                }
            }
        }
    }
    let s = s.trim();
    if !s.bytes().any(|c| matches!(c, b'+' | b'-' | b'*' | b'/' | b'^' | b'x')) {
        return None;
    }
    let mut p = P(s.as_bytes(), 0);
    let v = p.add(32)?;
    (p.sp() == 0 && v.is_finite()).then_some(v)
}

pub fn sum_before(t: &str, at: usize) -> Option<String> {
    let l = line_of(t, at);
    let s = t[l.start..at].strip_suffix('=')?.trim_end();
    let i = s.rfind(|c: char| !(c.is_ascii_digit() || matches!(c, ' ' | '+' | '-' | '*' | '/' | '^' | 'x' | '(' | ')' | '.' | ',' | '%'))).map_or(0, |i| i + s[i..].chars().next().map_or(1, char::len_utf8));
    let v = sum(&s[i..])?;
    let r = (v * 1e6).round() / 1e6;
    Some(format!(" {r}"))
}

#[cfg(test)]
mod tests {
    use super::tucked;
    use crate::md;

    #[test]
    fn folded_heads_and_items_hide_only_what_is_under_them() {
        let t = "# A\nx\n## B\n# C\n- p\n  - q\n- r\n";
        let at = |s: &str| t.find(s).unwrap();
        let mut fold = None;
        let shown: Vec<&str> = md::blocks(t, 0).iter().filter(|b| !tucked(&mut fold, b, &[at("# A"), at("- p")])).map(|b| t[b.at.clone()].trim()).filter(|s| !s.is_empty()).collect();
        assert_eq!(shown, ["# A", "# C", "- p", "- r"]);
    }
}

#[cfg(test)]
mod colour_tests {
    use rune::TextEdit;

    #[test]
    fn a_new_colour_replaces_the_old_one_and_none_removes_it() {
        let mut e = TextEdit::new("a word here");
        e.set_selection(2, 7);
        super::colour(&mut e, false, Some("red"));
        assert_eq!(e.text, "a <span style=\"color:red\">word</span> here");
        super::colour(&mut e, false, Some("blue"));
        assert_eq!(e.text, "a <span style=\"color:blue\">word</span> here");
        super::colour(&mut e, false, None);
        assert_eq!((e.text.as_str(), e.selected()), ("a word here", "word"));
    }
}

#[cfg(test)]
mod unit_tests {
    use super::{move_unit, units};

    #[test]
    fn a_block_moves_whole_and_an_item_takes_what_is_under_it() {
        assert_eq!(move_unit("one\n\ntwo\n", 5, 0, 0).unwrap().0, "two\n\none\n");
        assert_eq!(move_unit("one\n\ntwo\n", 0, 9, 0).unwrap().0, "two\n\none\n");
        let list = "- a\n    - b\n- c\n";
        assert_eq!(units(list)[0].at, 0..11);
        assert_eq!(move_unit(list, 12, 0, 0).unwrap().0, "- c\n- a\n    - b\n");
        assert_eq!(move_unit(list, 12, 12, 1).unwrap().0, "- a\n    - b\n    - c\n");
        assert_eq!(move_unit(list, 0, 4, 0), None);
    }
}

#[cfg(test)]
mod select_tests {
    use rune::TextEdit;

    #[test]
    fn a_selection_grows_by_blocks_and_moves_as_one() {
        let t = "one\n\ntwo\n\nsix\n";
        assert_eq!(super::grow(t, 0, 3, 3, true), Some((0, 8)));
        assert_eq!(super::grow(t, 0, 8, 8, false), Some((0, 3)));
        let mut e = TextEdit::new(t);
        e.set_selection(5, 13);
        super::move_block(&mut e, true);
        assert_eq!((e.text.as_str(), e.selected()), ("two\n\nsix\n\none\n", "two\n\nsix"));
        assert_eq!(super::within("# a\nx\n## b\ny\n# c\n", 0), 0..13);
    }
}
