use std::rc::Rc;
use std::sync::Arc;

use rune::{Align, Cursor, El, Image, Link, Mods, Span, SurfaceFit, TextStyle, Tx, col, el, memo, rich, row, spacer, text, text_input};
use rune_kit::Kit;
use rune_kit::syntax::{Highlighter, SyntaxTheme};

use crate::lang::{tr, trf};
use crate::app::{App, Ask, Cell, Menu, Mode, View, mi};
use crate::editor::{self, Paint};
use crate::html::unquote;
use crate::md::{self, Block, Kind, R};
use crate::note::{Hit, dir, stem};
use crate::theme::{Wt, SMALL, SMALL_M, Theme, UI, UI_R, mono, ts};
use crate::vault::hash;

#[derive(Clone)]
pub struct Src {
    pub path: Arc<str>,
    pub map: Rc<[(usize, usize)]>,
    pub depth: u8,
    pub key: u64,
}

impl Src {
    pub fn at(path: Arc<str>, off: usize) -> Self {
        Self { path, map: [(0, off)].into(), depth: 0, key: off as u64 }
    }

    pub fn abs(&self, i: usize) -> usize {
        let j = self.map.partition_point(|m| m.0 <= i).saturating_sub(1);
        self.map[j].1 + i - self.map[j].0
    }

    fn quoted(&self, t: &str, at: usize) -> Self {
        let (mut l, mut o, mut m) = (0, at, Vec::new());
        for s in t.split_inclusive('\n') {
            let n = if s.starts_with("> ") { 2 } else { usize::from(s.starts_with('>')) };
            m.push((l, self.abs(o + n)));
            l += s.len() - n;
            o += s.len();
        }
        Self { path: self.path.clone(), map: m.into(), depth: self.depth + 1, key: hash(t) ^ at as u64 }
    }

    fn shift(&self, by: usize) -> Self {
        let mut m: Vec<_> = self.map.iter().filter(|x| x.0 >= by).map(|x| (x.0 - by, x.1)).collect();
        if m.first().is_none_or(|x| x.0 > 0) {
            m.insert(0, (0, self.abs(by)));
        }
        Self { map: m.into(), ..self.clone() }
    }
}

pub fn style(a: &App) -> TextStyle {
    ts(a.px(), a.px() * a.set.leading, 400.0).family(a.note_family())
}

pub fn painted(a: &App, t: &str, mut p: Paint, st: TextStyle, src: &Src) -> El {
    if let Some(v) = a.set.vaults.get(&a.vkey()) {
        editor::tint(&a.th, &v.colours, &mut p);
    }
    let mut e = rich(t.to_string(), p.spans).font(st).color(a.th.text).wrap().conceal(p.hide).selectable(true).min_w(0.0);
    if !p.swap.is_empty() {
        e = e.replace_ranges(p.swap);
    }
    if !p.fam.is_empty() {
        e = e.span_families(p.fam);
    }
    if !p.deco.is_empty() {
        e = e.text_decorations(p.deco);
    }
    for (r, k) in p.math {
        if let Some(i) = a.tex(&t[r.clone()], st.size * k) {
            e = e.inline_image(r, i.inline());
        }
    }
    if !p.links.is_empty() {
        for (r, id) in p.links {
            e = e.link(Link::new(r, id));
        }
        let (f, g) = (src.path.clone(), src.path.clone());
        e = e.on_link(move |s: &mut App, id: &str, tx: &mut Tx| {
            let new = s.set.new_tab;
            s.follow(&f, id, new, tx);
        });
        e = e.on_link_hover(move |s: &mut App, id: Option<&str>, r: Option<[f32; 4]>, tx: &mut Tx| s.point(&g, id, r, tx));
        if a.hover.as_ref().is_some_and(|h| h.from == src.path) && let Some(n) = a.hovered_note() {
            let side = n.clone();
            e = e
                .on_press_with(Mods { ctrl: true, shift: true, ..Mods::NONE }, move |s: &mut App, tx: &mut Tx| s.peek(&side, tx))
                .on_secondary_press(move |s: &mut App, at, _| {
                    s.hover = None;
                    let items = vec![mi("open-tab", tr("Open in new tab"), format!("open-tab:{n}")), mi("sidebar", tr("Open at the side"), format!("at-side:{n}"))];
                    s.menu = Some(Menu { key: None, at: [at.x, at.y, 1.0, 1.0], items, sel: 0 });
                });
        }
    }
    if t.chars().any(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfefc)) { e.dir_by_paragraph() } else { e }
}

pub fn line(a: &App, t: &str, st: TextStyle, src: &Src) -> El {
    let mut p = Paint::default();
    editor::ink(t, 0..t.len(), false, &a.th, &mut p);
    editor::lost(&mut p, &a.th, &|d, m| a.ix.find(&src.path, d, m).is_some());
    painted(a, t, p, st, src)
}

pub fn check(th: &Theme, state: u8) -> El {
    let on = matches!(state, b'x' | b'X');
    let b = el().size(18.0, 18.0).radius(6.0).center();
    if on {
        b.fill(th.acc).child(th.icm("check", 14.0, th.onacc))
    } else {
        let b = b.border(1.5, th.icon);
        if state == b'/' { b.child(el().size(8.0, 8.0).radius(3.0).fill(th.icon)) } else { b }
    }
}

pub fn start_of(t: &str, at: usize) -> usize {
    let bs = md::blocks(t, md::front(t));
    let mut i = bs.iter().rposition(|b| b.at.start <= at).unwrap_or(0);
    while i > 0 && bs[i].kind == Kind::Para && bs[i - 1].kind == Kind::Para {
        i -= 1;
    }
    bs.get(i).map_or(0, |b| b.at.start)
}

pub fn blocks(a: &App, t: &str, src: &Src, folded: &[usize]) -> El {
    let mut c = col().w_full().min_w(0.0);
    let st = style(a);
    let bs = md::blocks(t, if src.depth == 0 { md::front(t) } else { 0 });
    let mut i = 0;
    let gap = a.px() * 0.7;
    let fonts = editor::Fonts { size: a.px(), ..a.fonts.clone() };
    let mut fold = None;
    let arrows = if src.depth == 0 { editor::folds(&bs, folded) } else { Vec::new() };
    let only = a.docs.get(&src.path).filter(|_| src.depth == 0).and_then(|d| d.only).map(|at| editor::within(t, at));
    let last = if src.depth == 0 && a.grab.is_some_and(|g| g.1 == t.len()) { editor::units(t).pop().map(|u| u.at.start) } else { None };
    while i < bs.len() {
        let b = &bs[i];
        i += 1;
        let repeats = src.depth != 1 && matches!(b.kind, Kind::Head(_)) && t[md::front(t)..b.at.start].trim().is_empty() && md::plain(&t[b.mark..b.at.end]).trim() == stem(&src.path);
        if editor::tucked(&mut fold, b, folded) || repeats || only.as_ref().is_some_and(|r| !r.contains(&b.at.start)) {
            continue;
        }
        let e = match b.kind {
            Kind::Blank => {
                c = c.child(el().h(gap));
                continue;
            }
            Kind::Comment => continue,
            Kind::Head(n) => {
                let mut p = Paint::default();
                let s = &t[b.at.clone()];
                let off = b.at.start;
                let lb = Block { at: 0..s.len(), mark: b.mark - off, ..b.clone() };
                editor::head(s, &lb, n, false, &a.th, &fonts, &mut p);
                let top = if i > 1 { 10.0 } else { 0.0 };
                row().w_full().pt(top).key(format!("h{}", src.abs(off))).child(painted(a, s, p, st, &src.shift(off)).w_full())
            }
            Kind::Para => {
                let mut end = b.at.end;
                while bs.get(i).is_some_and(|n| n.kind == Kind::Para) {
                    end = bs[i].at.end;
                    i += 1;
                }
                let s = t[b.at.start..end].trim();
                if s.starts_with("%%") && s.ends_with("%%") && s.matches("%%").count() == 2 || s.starts_with('^') && md::plain(s).is_empty() {
                    continue;
                }
                line(a, &t[b.at.start..end], st, src).w_full().key(format!("at{}", src.abs(b.at.start)))
            }
            Kind::Item => item(a, t, b, st, src),
            Kind::Quote => {
                let q = unquote(&t[b.at.clone()]);
                row().w_full().gap(14.0).child(el().w(3.0).radius(1.5).fill(a.th.strong)).child(blocks(a, &q, &src.quoted(&t[b.at.clone()], b.at.start), &[]).grow(1.0))
            }
            _ => el().w_full().py(6.0).child(widget(a, t, b, src)),
        };
        let e = if src.depth == 0 {
            let at = b.at.start;
            let (x, y) = match b.kind {
                Kind::Item => (b.indent as f32 * 7.0, (a.px() * a.set.leading - 18.0) / 2.0 + 1.0),
                Kind::Head(_) => (0.0, if i > 1 { 18.0 } else { 8.0 }),
                _ => (0.0, 5.0),
            };
            let mut e = row().ml(-GUTTER).pl(GUTTER).hover_group().child(e).child(handle(a, &src.path, at).absolute(x + 2.0, y));
            if let Some(&(_, shut)) = arrows.iter().find(|x| x.0 == at) {
                e = e.child(fold_arrow(a, &src.path, at, shut).absolute(x + 22.0, y));
            }
            if a.grab.is_some_and(|g| g.1 == at) {
                e = e.child(landing(a).w(a.width()).absolute(x + GUTTER, -3.0));
            }
            if last == Some(at) {
                e = e.child(landing(a).w(a.width()).absolute(x + GUTTER, y + 24.0));
            }
            e
        } else {
            e
        };
        c = c.child(e);
    }
    c
}

pub fn fold_arrow(a: &App, path: &Arc<str>, at: usize, shut: bool) -> El {
    let p = path.clone();
    let e = row().key(format!("fold{at}")).role("button").label(if shut { tr("Unfold") } else { tr("Fold") }).size(18.0, 18.0).radius(5.0).center().hover_fill(a.th.sunk).cursor(Cursor::Pointer).child(a.th.icm(if shut { "right" } else { "down" }, 12.0, a.th.faint)).on_press(move |s: &mut App| s.fold(&p, at));
    if shut { e } else { e.group_opacity(0.0, 1.0) }
}

pub fn handle(a: &App, path: &Arc<str>, at: usize) -> El {
    let p = path.clone();
    let e = row().key(format!("grab{at}")).role("button").label(tr("Move block")).size(18.0, 18.0).radius(5.0).center().hover_fill(a.th.sunk).cursor(Cursor::Grab).child(a.th.icm("drag", 13.0, a.th.faint)).on_layout(move |s: &mut App, r| {
        s.tops.insert(at, r[1]);
    }).on_drag(move |s: &mut App, d, tx| s.drag_block(&p, at, d, tx));
    if a.grab.is_some_and(|g| g.0 == at) {
        e
    } else if a.tops.get(&at).is_some_and(|y| (a.mouse[1] - y - 9.0).abs() < 15.0) {
        e.group_opacity(0.0, 1.0)
    } else {
        e.opacity(0.0)
    }
}

pub fn landing(a: &App) -> El {
    el().h(2.0).radius(1.0).fill(a.th.acc)
}

fn item(a: &App, t: &str, b: &Block, st: TextStyle, src: &Src) -> El {
    let th = &a.th;
    let lead = t[b.at.start..b.mark].trim();
    let body = if b.task.is_some() { (b.mark + 4).min(b.at.end) } else { b.mark };
    let lh = a.px() * a.set.leading;
    let mark = match b.task {
        Some(s) => {
            let (p, at) = (src.path.clone(), src.abs(b.mark + 1));
            check(th, s).key(format!("tick{at}")).role("checkbox").checked(matches!(s, b'x' | b'X')).label(t[body..b.at.end].to_string()).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.toggle_task(&p, at, tx))
        }
        None if lead.starts_with(|c: char| c.is_ascii_digit()) => text(lead.to_string()).font(st).color(th.mut_),
        None => el().size(18.0, 18.0).center().child(el().size(5.0, 5.0).radius(2.5).fill(th.icon)),
    };
    let s = &t[body..b.at.end];
    let mut p = Paint::default();
    editor::ink(s, 0..s.len(), false, th, &mut p);
    let done = matches!(b.task, Some(b'x' | b'X' | b'-'));
    if b.task.is_some() {
        editor::dates(s, 0..s.len(), done, th, &mut p);
    }
    if done {
        p.deco.push(rune::TextDecoration::strikethrough(0..s.len()));
    }
    let mut e = painted(a, s, p, st, &src.shift(body)).grow(1.0);
    if done {
        e = e.color(th.faint);
    }
    row().w_full().gap(11.0).pl(b.indent as f32 / 2.0 * 14.0).py(1.0).child(el().h(lh).min_w(18.0).center().child(mark)).child(e)
}

pub fn widget(a: &App, t: &str, b: &Block, src: &Src) -> El {
    let s = &t[b.at.clone()];
    let at = src.abs(b.at.start);
    let k = hash(s) ^ at as u64 ^ src.key.rotate_left(src.depth as u32 * 9);
    let th = &a.th;
    match b.kind {
        Kind::Rule => el().w_full().py(14.0).child(el().w_full().h(1.0).fill(th.line)),
        Kind::Code => code(a, t, b, src, k),
        Kind::Table => table(a, t, b, src),
        Kind::Math => math(a, s.trim().trim_start_matches("$$").trim_end_matches("$$").trim(), k),
        Kind::Callout => callout(a, s, src, b.at.start, k),
        Kind::Embed => embed(a, s.trim(), src, at),
        Kind::Html => {
            let open = s.find('>').map_or(0, |i| i + 1);
            let sum = s.find("<summary>").zip(s.find("</summary>"));
            let title = sum.map_or(tr("Details"), |(x, y)| &s[x + 9..y]);
            let from = sum.map_or(open, |x| x.1 + 10);
            let body = &s[from..s.rfind("</details>").unwrap_or(s.len())];
            toggle(a, title, body, src, k, true)
        }
        _ => el(),
    }
}

fn toggle(a: &App, title: &str, body: &str, src: &Src, k: u64, closed: bool) -> El {
    let open = a.folds.contains(&k) == closed;
    let st = style(a);
    let head = row().w_full().gap(8.0).center_y().key(format!("fold{k}")).role("button").label(title.to_string()).cursor(Cursor::Pointer).on_press(move |s: &mut App| {
        if !s.folds.remove(&k) {
            s.folds.insert(k);
        }
    });
    let head = head.child(a.th.icm(if open { "down" } else { "right" }, 14.0, a.th.mut_)).child(line(a, title, st.wt(600.0), src));
    let mut c = col().w_full().child(head);
    if open {
        c = c.child(el().w_full().pl(22.0).pt(4.0).child(blocks(a, body.trim_matches('\n'), &Src { depth: src.depth + 1, ..src.clone() }, &[])));
    }
    c
}

fn kind_of(k: &str) -> (&'static str, &'static str) {
    match k {
        "warning" | "caution" | "attention" => ("amber", "warning"),
        "danger" | "error" | "bug" | "failure" | "fail" | "missing" => ("red", "blocked"),
        "success" | "check" | "done" => ("green", "done"),
        "tip" | "hint" => ("green", "star"),
        "important" => ("violet", "p-flag"),
        "question" | "help" | "faq" => ("orange", "callout"),
        "quote" | "cite" => ("grey", "p-quotes"),
        "example" => ("violet", "p-pattern"),
        "todo" => ("blue", "tasks"),
        "reminder" | "time" => ("amber", "reminder"),
        "abstract" | "summary" | "tldr" => ("blue", "p-library"),
        _ => ("blue", "callout"),
    }
}

fn callout(a: &App, s: &str, src: &Src, at: usize, k: u64) -> El {
    let inner = unquote(s);
    let q = src.quoted(s, at);
    let (h, body) = inner.split_once('\n').unwrap_or((&inner, ""));
    let e = h.find(']').unwrap_or(h.len());
    let kind = h.get(2..e).unwrap_or("").split('|').next().unwrap_or("").to_lowercase();
    let rest = h.get(e + 1..).unwrap_or("");
    let fold = rest.starts_with(['-', '+']);
    let title = rest.trim_start_matches(['-', '+']).trim();
    let bq = q.shift((h.len() + 1).min(inner.len()));
    if kind == "toggle" {
        return toggle(a, if title.is_empty() { tr("Toggle") } else { title }, body, &bq, k, rest.starts_with('-'));
    }
    if kind == "columns" || kind == "multi-column" {
        let mut r = row().w_full().gap(28.0);
        let mut off = 0;
        for part in body.split("\n---\n") {
            r = r.child(col().flex_basis(0.0).grow(1.0).min_w(0.0).child(blocks(a, part, &bq.shift(off.min(body.len())), &[])));
            off += part.len() + 5;
        }
        return r;
    }
    let (color, icon) = kind_of(&kind);
    let (bg, fg) = a.th.label(color);
    let open = !fold || a.folds.contains(&k) == rest.starts_with('-');
    let mut c = col().grow(1.0).min_w(0.0).gap(2.0);
    let st = style(a);
    if !title.is_empty() || body.trim().is_empty() {
        let name = if title.is_empty() { crate::app::cap(&kind) } else { title.to_string() };
        let mut l = row().w_full().gap(8.0).center_y().child(line(a, &name, if body.trim().is_empty() { st } else { st.wt(600.0) }, &q).grow(1.0));
        if fold {
            l = l.child(a.th.icm(if open { "down" } else { "right" }, 14.0, fg)).key(format!("co{k}")).role("button").label(name).cursor(Cursor::Pointer).on_press(move |s: &mut App| {
                if !s.folds.remove(&k) {
                    s.folds.insert(k);
                }
            });
        }
        c = c.child(l);
    }
    if open && !body.trim().is_empty() {
        c = c.child(blocks(a, body, &bq, &[]));
    }
    row().w_full().radius(12.0).fill(bg).px(16.0).py(12.0).gap(12.0).child(el().h(a.px() * a.set.leading).center().child(a.th.icm(icon, 20.0, fg))).child(c)
}

pub const OUT: f32 = 12.0;
pub const GUTTER: f32 = 44.0;

pub fn copy_btn(a: &App, k: u64, what: String) -> El {
    let th = &a.th;
    let done = a.copied == Some(k);
    row()
        .key(format!("copy{k}"))
        .role("button")
        .label(tr("Copy"))
        .h(30.0)
        .radius(9.0)
        .pl(8.0)
        .pr(11.0)
        .gap(6.0)
        .center_y()
        .fill(th.raise)
        .border(1.0, th.line)
        .hover_fill(th.sel)
        .cursor(Cursor::Pointer)
        .child(if done { th.icm("check", 16.0, th.vivid(6)) } else { th.ic("copy", 16.0) })
        .child(text(if done { tr("Copied") } else { tr("Copy") }).font(SMALL_M).color(th.text))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            tx.copy(what.clone());
            s.copied = Some(k);
            s.later(2.0, tx, move |s, _| {
                if s.copied == Some(k) {
                    s.copied = None;
                }
            });
        })
}

pub fn kit(th: &Theme) -> Kit {
    Kit::neutral(th.dark)
}

pub fn diagram_style(th: &Theme, wide: f32) -> rune_mermaid::DiagramStyle {
    let mut s = rune_mermaid::DiagramStyle::neutral(th.dark);
    s.text = th.text;
    s.muted = th.mut_;
    s.surface = rune::Color::TRANSPARENT;
    s.surface_border = rune::Color::TRANSPARENT;
    s.node_fill = th.float;
    s.node_border = th.strong;
    s.line = th.icon;
    s.cluster_fill = th.sunk;
    s.font = ts(14.0, 20.0, 500.0);
    s.max_width = wide - 44.0;
    s
}

pub fn svg(a: &App, src: &str) -> Option<String> {
    rune_mermaid::try_render_svg(src, &diagram_style(&a.th, a.width())).ok()
}

pub fn drawing(a: &App, src: &str) -> Option<(El, [f32; 2])> {
    let mut st = diagram_style(&a.th, a.width());
    st.max_width = 1e5;
    rune_mermaid::render_drawing(&decide(src, &a.th), &st, rune_mermaid::Hover::Off, a.th.text).map(|d| (d.el, d.size))
}

pub fn diagram(a: &App, src: &str, k: u64) -> Result<El, String> {
    use rune_mermaid::MermaidError as E;
    let st = diagram_style(&a.th, a.width());
    if let Err(e) = rune_mermaid::try_render(src, &st) {
        return Err(match e {
            E::Empty => tr("Write some Mermaid code to see a diagram.").into(),
            E::UnsupportedDiagram { header } => trf("Mike cannot draw \"{}\" diagrams yet.", &[&header]),
            E::ItemLimitExceeded { limit, .. } => trf("This diagram has more than {} parts.", &[&limit]),
            _ => {
                let n = |c: char| src.matches(c).count();
                let miss = [('[', ']'), ('(', ')'), ('{', '}')].iter().find(|x| n(x.0) != n(x.1)).map(|x| if n(x.0) > n(x.1) { x.1 } else { x.0 });
                miss.map_or(tr("This diagram has a mistake.").into(), |m| trf("This diagram has a mistake. Check for a missing \"{}\".", &[&m]))
            }
        });
    }
    let (s, th) = (decide(src, &a.th), a.th);
    Ok(memo(format!("mm{k}"), hash(src) ^ th.dark as u64 ^ a.width().to_bits() as u64, move || rune_mermaid::render(&s, &st).unwrap_or_else(el)))
}

fn decide(src: &str, th: &Theme) -> String {
    let mut o = src.to_string();
    let head = src.trim_start();
    if !(head.starts_with("graph") || head.starts_with("flowchart")) {
        return o;
    }
    let (bg, fg) = th.label("violet");
    let css = |c: rune::Color| {
        let v = [c.r, c.g, c.b].map(|x| (x * 255.0).round() as u8);
        format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
    };
    let mut seen: Vec<&str> = Vec::new();
    for (i, _) in src.match_indices('{') {
        let n = src[..i].bytes().rev().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')).count();
        let id = src[i - n..i].trim_start_matches('-');
        if id.is_empty() || seen.contains(&id) || src.contains(&format!("style {id} ")) || src.contains(&format!("class {id} ")) {
            continue;
        }
        seen.push(id);
        o.push_str(&format!("\nstyle {id} fill:{},stroke:{},color:{}", css(bg), css(fg.mix(bg, 0.5)), css(fg)));
    }
    o
}

pub fn highlighted(th: &Theme, lang: &str, body: &str) -> El {
    let spans = if lang.is_empty() || matches!(lang, "ascii" | "text" | "txt") {
        Vec::new()
    } else {
        SyntaxTheme::from_kit(&kit(th)).spans(&Highlighter::builtin().highlight(Some(lang), body), 0)
    };
    rich(body.to_string(), spans).font(mono(14.0, 24.0)).color(th.text).selectable(true)
}

fn code(a: &App, t: &str, b: &Block, src: &Src, k: u64) -> El {
    let th = &a.th;
    let lang = t[b.lang.clone()].split([' ', '{']).next().unwrap_or("").to_string();
    let body = b.code_body(t).to_string();
    match lang.as_str() {
        "toc" => return toc(a, src),
        "button" => return crate::button::block(a, &body, src, src.abs(b.at.end), k),
        "query" => return query(a, &body, src),
        "card" | "bookmark" => return web_card(a, body.trim()),
        "math" | "latex" => return math(a, &body, k),
        "base" => return crate::grid::inline(a, &body, &src.path),
        _ => {}
    }
    let inner = src.abs(b.at.start) + t[b.at.clone()].find('\n').map_or(0, |i| i + 1);
    let p = src.path.clone();
    let enter = move |s: &mut App, tx: &mut Tx| {
        if s.docs.get(&p).is_some_and(|d| d.mode == Mode::Write) {
            s.jump_to(&p, inner, tx);
        }
    };
    let bar = |name: &str, icon: &str| row().w_full().h(46.0).pl(OUT).pr(8.0).gap(8.0).center_y().child(th.ic(icon, 18.0)).child(text(name.to_string()).font(SMALL_M).color(th.mut_));
    if lang == "mermaid" {
        let r = diagram(a, &body, k);
        let as_code = a.code_view.contains(&k);
        let head = bar("Mermaid", "diagram").child(spacer());
        let head = match &r {
            Ok(_) => {
                let z = body.clone();
                head.child(seg(a, &[(tr("Diagram"), !as_code), (tr("Code"), as_code)], move |s: &mut App, i, _| {
                    if i == 1 { s.code_view.insert(k); } else { s.code_view.remove(&k); }
                }, &format!("dv{k}")))
                .child(icon_btn(a, "expand", tr("Open full size"), &format!("zoom{k}")).size(30.0, 30.0).radius(9.0).fill(th.raise).border(1.0, th.line).on_press(move |s: &mut App| s.ask = Some(Ask::Zoom { src: z.clone(), k: 1.0, pan: [0.0; 2], last: [0.0; 2] })))
            }
            Err(_) => head,
        }
        .child(copy_btn(a, k, body.clone()));
        let c = col().mx(-OUT).grow(1.0).radius(14.0).min_w(0.0);
        return match r {
            Ok(d) if !as_code => c.border(1.0, th.line).child(head).child(row().w_full().px(22.0).pb(22.0).pt(6.0).center().child(d)),
            Ok(_) => c.fill(th.sunk).child(head).child(el().w_full().px(OUT).pb(16.0).scroll_x().child(highlighted(th, "mermaid", &body)).on_press(enter)),
            Err(why) => c.fill(th.sunk).child(head).child(el().w_full().px(OUT).pb(10.0).scroll_x().child(highlighted(th, "mermaid", &body)).on_press(enter)).child(
                row().px(16.0).pb(14.0).gap(8.0).center_y().child(th.ic("warning", 18.0)).child(text(why).font(UI_R).color(th.text).wrap()),
            ),
        };
    }
    let (name, icon) = match lang.as_str() {
        "ascii" => ("ASCII".to_string(), "ascii"),
        "" => (tr("Text").into(), "code"),
        l => (lang_name(l), "code"),
    };
    let (p2, r) = (src.path.clone(), src.abs(b.lang.start)..src.abs(b.lang.end));
    let pick = row().key(format!("lang{k}")).role("button").label(tr("Language")).gap(8.0).center_y().h(30.0).radius(8.0).cursor(Cursor::Pointer).child(th.ic(icon, 18.0)).child(text(name).font(SMALL_M).color(th.mut_)).child(th.icm("down", 11.0, th.mut_)).on_press(move |s: &mut App| {
        let items = LANGS.iter().map(|l| crate::app::mi("", if *l == "ascii" { tr("ASCII drawing") } else if l.is_empty() { tr("Text") } else { l }, format!("lang:{}:{}:{}:{l}", r.start, r.end, p2))).collect();
        s.menu = Some(crate::app::Menu { key: Some(format!("lang{k}")), at: [0.0; 4], items, sel: 0 });
    });
    col()
        .mx(-OUT)
        .grow(1.0)
        .min_w(0.0)
        .radius(14.0)
        .fill(th.sunk)
        .child(row().w_full().h(46.0).pl(OUT).pr(8.0).center_y().child(pick).child(spacer()).child(copy_btn(a, k, body.clone())))
        .child(el().w_full().px(OUT).pb(16.0).pt(2.0).scroll_x().child(highlighted(th, &lang, &body)).on_press(enter))
}

const LANGS: &[&str] = &["", "ascii", "mermaid", "bash", "c", "cpp", "csharp", "css", "diff", "go", "html", "java", "javascript", "json", "kotlin", "lua", "markdown", "php", "python", "ruby", "rust", "sql", "swift", "toml", "typescript", "yaml"];

fn lang_name(l: &str) -> String {
    match l {
        "js" | "javascript" => "JavaScript".into(),
        "ts" | "typescript" => "TypeScript".into(),
        "cpp" => "C++".into(),
        "csharp" | "cs" => "C#".into(),
        "sh" | "bash" => "Shell".into(),
        "html" | "css" | "sql" | "json" | "yaml" | "toml" | "php" => l.to_uppercase(),
        "py" => "Python".into(),
        "rs" => "Rust".into(),
        l => crate::app::cap(l),
    }
}

fn math(a: &App, s: &str, _k: u64) -> El {
    if s.is_empty() {
        return el();
    }
    let Some(p) = a.tex(&format!("$${s}$$"), a.px() * 1.12) else {
        return row().w_full().center().py(8.0).child(text(s.to_string()).font(mono(14.0, 22.0)).color(a.th.mut_).wrap());
    };
    let h = p.up + p.down;
    let k = (a.width() / p.w).min(1.0);
    row().w_full().center().py(6.0).child(el().role("img").label(s.to_string()).size(p.w * k, h * k).pixels_fit(&p.px, SurfaceFit::Fit))
}

pub fn seg(a: &App, items: &[(&str, bool)], f: impl Fn(&mut App, usize, &mut Tx) + Clone + 'static, key: &str) -> El {
    let th = &a.th;
    let mut r = row().fill(th.sunk).radius(10.0).padding(3.0);
    for (i, (n, on)) in items.iter().enumerate() {
        let f = f.clone();
        let mut b = row().key(format!("{key}:{i}")).role("tab").checked(*on).label(n.to_string()).h(28.0).px(13.0).radius(7.0).center().cursor(Cursor::Pointer).child(text(n.to_string()).font(UI).color(if *on { th.text } else { th.mut_ })).on_press(move |s: &mut App, tx: &mut Tx| f(s, i, tx));
        if *on {
            b = b.fill(th.raise).border(1.0, th.line);
        }
        r = r.child(b);
    }
    r
}

pub fn icon_btn(a: &App, icon: &str, label: &str, key: &str) -> El {
    el().key(key.to_string()).role("button").label(label.to_string()).help(label.to_string()).size(32.0, 32.0).radius(9.0).center().hover_fill(a.th.hover).cursor(Cursor::Pointer).child(a.th.ic(icon, 18.0))
}

fn table(a: &App, t: &str, b: &Block, src: &Src) -> El {
    let th = &a.th;
    let s = &t[b.at.clone()];
    let mut rows: Vec<Vec<R>> = Vec::new();
    let mut i = b.at.start;
    for (n, l) in s.split_inclusive('\n').enumerate() {
        if n != 1 {
            rows.push(md::cells(l.trim_end_matches('\n')).into_iter().map(|r| r.start + i..r.end + i).collect());
        }
        i += l.len();
    }
    let n = rows.first().map_or(0, Vec::len);
    let w: Vec<f32> = (0..n).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|r| r.len()).max().unwrap_or(4).clamp(5, 36) as f32).collect();
    let write = a.docs.get(&src.path).is_some_and(|d| d.mode != Mode::Read);
    let mut g = col().w_full().key(format!("tb{}", src.abs(b.at.start)));
    for (y, r) in rows.iter().enumerate() {
        let mut line_ = row().w_full().min_h(44.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line);
        for (x, wx) in w.iter().enumerate() {
            let at = r.get(x).cloned().unwrap_or(0..0);
            let ab = src.abs(at.start)..src.abs(at.start) + at.len();
            let txt = &t[at.clone()];
            let key = format!("cell{}:{y}:{x}", src.abs(b.at.start));
            let mut c = row().key(key).flex_basis(0.0).grow(*wx).min_w(0.0).min_h(44.0).pr(12.0).py(8.0).center_y();
            let active = a.cell.as_ref().filter(|c| c.path == src.path && c.at.start == ab.start && r.get(x).is_some());
            if let Some(cell) = active {
                c = c.child(
                    text_input(&cell.edit, UI_R.lh(24.0)).key("cell").single_line().color(th.text).grow(1.0).on_edit_opt(|s: &mut App| s.cell.as_mut().map(|c| &mut c.edit)).on_input_key(|s: &mut App, ev, tx| crate::ui::cell_key(s, ev, tx)).on_focus_lost(|s: &mut App, tx: &mut Tx| crate::ui::cell_done(s, tx)),
                );
            } else {
                let tick = txt.strip_prefix('[').and_then(|z| z.get(1..2).filter(|z| *z == "]")).map(|_| txt.as_bytes()[1]);
                if let Some(st) = tick {
                    let (p, at) = (src.path.clone(), ab.start + 1);
                    c = c.gap(9.0).child(check(th, st).key(format!("tc{at}")).role("checkbox").checked(st == b'x').label(tr("Done")).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.toggle_task(&p, at, tx)));
                }
                let show = if tick.is_some() { txt.get(3..).unwrap_or("").trim_start() } else { txt };
                let st = if y == 0 { SMALL_M } else { UI_R.lh(22.0) };
                let mut e = line(a, &show.replace("\\|", "|"), st, src);
                if y == 0 {
                    e = e.color(th.mut_);
                }
                c = c.child(e.grow(1.0));
                if write && r.get(x).is_some() {
                    let (p, txt) = (src.path.clone(), txt.to_string());
                    c = c.cursor(Cursor::Text).on_press(move |s: &mut App, tx: &mut Tx| {
                        crate::ui::cell_done(s, tx);
                        let mut edit = rune::TextEdit::new(txt.replace("\\|", "|"));
                        edit.set_selection(0, edit.text.len());
                        s.cell = Some(Cell { path: p.clone(), at: ab.clone(), edit });
                        tx.focus_when_shown("cell", false);
                    });
                }
            }
            line_ = line_.child(c);
        }
        g = g.child(line_);
    }
    if write {
        let (p, e) = (src.path.clone(), src.abs(b.at.end));
        let (p2, st) = (p.clone(), src.abs(b.at.start));
        let ed = e;
        let mini = |k: &str, l: &str| row().key(format!("{k}{e}")).role("button").label(l.to_string()).h(28.0).gap(6.0).px(8.0).radius(8.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(th.icm("add", 13.0, th.faint)).child(text(l.to_string()).font(SMALL).color(th.faint));
        g = g.child(row().gap(4.0).pt(4.0).child(mini("tr", tr("Row")).on_press(move |s: &mut App, tx: &mut Tx| s.change_text(&p, |t| format!("{}\n|{}{}", &t[..e], "  |".repeat(n), &t[e..]), tx))).child(mini("tcol", tr("Column")).on_press(move |s: &mut App, tx: &mut Tx| {
            s.change_text(
                &p2,
                |t| {
                    let new: Vec<_> = t[st..ed].lines().enumerate().map(|(i, l)| format!("{}{}", l.trim_end().trim_end_matches('|').trim_end(), if i == 1 { " | --- |" } else if i == 0 { " | New |" } else { " |  |" })).collect();
                    format!("{}{}{}", &t[..st], new.join("\n"), &t[ed..])
                },
                tx,
            );
        })));
    }
    g
}

pub fn image_el(a: &App, img: &Image, w: Option<f32>, key: &str) -> El {
    let [iw, ih] = img.size().map_or([640.0, 360.0], |s| [s[0] as f32, s[1] as f32]);
    let width = w.unwrap_or(iw).min(a.width());
    el().key(key.to_string()).w(width).max_w_full().aspect_ratio(iw / ih.max(1.0)).radius(12.0).fill(if img.is_ready() { a.th.panel } else { a.th.sunk }).pixels_fit(img.pixels(), SurfaceFit::Fit)
}

fn embed(a: &App, s: &str, src: &Src, at: usize) -> El {
    let th = &a.th;
    let (target, alt, md) = if let Some(x) = s.strip_prefix("![[") {
        let x = x.trim_end_matches("]]");
        let (t, a) = x.split_once('|').unwrap_or((x, ""));
        (t.to_string(), a.to_string(), false)
    } else {
        let x = &s[2..];
        let i = x.find("](").unwrap_or(0);
        (crate::note::unesc(x[i + 2..].trim_end_matches(')')), x[..i].to_string(), true)
    };
    let size = alt.rsplit('|').next().and_then(|x| x.split('x').next()).and_then(|x| x.trim().parse::<f32>().ok());
    let cap: String = alt.split('|').filter(|x| x.trim().split('x').next().is_none_or(|y| y.parse::<f32>().is_err())).collect::<Vec<_>>().join(" ");
    let (file, sub) = target.split_once('#').unwrap_or((&target, ""));
    if target.starts_with("http") {
        return match a.image(&target) {
            Some(i) => picture(a, &i, size, &cap, &target, src, (s, at)),
            None => web_card(a, &target),
        };
    }
    match a.ix.find(&src.path, file, md) {
        Some(Hit::File(i)) => {
            let f = a.ix.files[i as usize].clone();
            if is_image(&f) {
                return a.image(&f).map_or(el(), |i| picture(a, &i, size, &cap, &f, src, (s, at)));
            }
            if crate::pad::is_pad(&f) {
                return crate::pad::embed(a, &f);
            }
            if f.ends_with(".base") {
                return crate::grid::embed(a, &f);
            }
            if f.to_ascii_lowercase().ends_with(".pdf") {
                return crate::reader::view(a, &f, hash(s) ^ src.key, crate::reader::page_of(sub), Some(crate::reader::TALL));
            }
            if crate::media::kind(&f).is_some() {
                return crate::media::embed(a, &f);
            }
            file_row(a, &f)
        }
        Some(Hit::Note(i)) if crate::lock::sealed(&a.ix.notes[i as usize].text) => file_row(a, &a.ix.notes[i as usize].path),
        Some(Hit::Note(i)) if src.depth < 3 && *a.ix.notes[i as usize].path != *src.path => {
            let n = &a.ix.notes[i as usize];
            if crate::pad::is_pad(&n.path) {
                return crate::pad::embed(a, &n.path);
            }
            let live = a.docs.get(&n.path).map_or(&*n.text, |d| d.text());
            let (st, body) = if sub.is_empty() { (md::front(live), &live[md::front(live)..]) } else { md::section(live, sub).map_or((0, ""), |r| (r.start, &live[r])) };
            let p = n.path.to_string();
            let inner = Src { path: n.path.clone(), map: [(0, st)].into(), depth: src.depth + 1, key: hash(&p) };
            let editing = a.inline.as_ref().filter(|x| x.0 == n.path && x.1 == st && src.depth == 0);
            col()
                .w_full()
                .radius(14.0)
                .border(1.0, th.line)
                .px(18.0)
                .pt(10.0)
                .pb(16.0)
                .gap(4.0)
                .child(row().w_full().gap(8.0).center_y().child(row().grow(1.0).key(format!("em{}{}", src.key, hash(s))).role("button").label(trf("Open {}", &[&a.name_of(n)])).gap(8.0).h(28.0).center_y().cursor(Cursor::Pointer).child(note_icon(a, &a.icon_of(n), 16.0)).child(text(format!("{}{}", a.name_of(n), if sub.is_empty() { String::new() } else { format!(", {}", sub.trim_start_matches('^')) })).font(SMALL_M).color(th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p.clone()), false, tx))).child(row().key(format!("ed{}{}", src.key, hash(s))).role("button").label(tr("Edit here")).h(28.0).px(8.0).radius(8.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(text(if editing.is_some() { tr("Done") } else { tr("Edit") }).font(SMALL).color(th.faint)).on_press({
                    let (p, was, done) = (n.path.clone(), body.trim_end().to_string(), editing.is_some());
                    move |s: &mut App, tx: &mut Tx| {
                        s.inline_done(tx);
                        if !done {
                            s.inline = Some((p.clone(), st, was.clone(), rune::TextEdit::new(was.clone())));
                            tx.focus_when_shown("inline", false);
                        }
                    }
                })))
                .child(match editing {
                    Some(x) => text_input(&x.3, style(a)).return_inserts_newline(true).key("inline").label(tr("Embedded note")).color(th.text).w_full().on_edit_opt(|s: &mut App| s.inline.as_mut().map(|x| &mut x.3)).on_focus_lost(App::inline_done).on_input_key(|s: &mut App, ev, tx| {
                        let out = ev.key == rune::Key::Escape;
                        if out {
                            s.inline_done(tx);
                        }
                        out
                    }),
                    None => blocks(a, body, &inner, &[]),
                })
        }
        Some(Hit::Note(_)) => text(tr("This note is already shown above.")).font(SMALL).color(th.faint),
        None => {
            let (p, id) = (src.path.clone(), format!("n:{target}"));
            row().key(format!("miss{}", hash(s))).role("button").label(tr("Missing")).h(38.0).px(12.0).gap(8.0).radius(10.0).fill(th.sunk).center_y().cursor(Cursor::Pointer).child(th.ic("warning", 16.0)).child(text(trf("\"{}\" does not exist yet", &[&target])).font(SMALL_M).color(th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.follow(&p, &id, false, tx))
        }
    }
}

fn resized(embed: &str, width: u32) -> String {
    let sized = |x: &&str| x.trim().split('x').next().is_some_and(|y| y.parse::<f32>().is_ok());
    let alt = |old: &str| old.split('|').filter(|x| !sized(x)).map(str::to_string).chain([width.to_string()]).collect::<Vec<_>>().join("|");
    match embed.strip_prefix("![[") {
        Some(x) => {
            let (target, old) = x.trim_end_matches("]]").split_once('|').map_or((x.trim_end_matches("]]"), None), |x| (x.0, Some(x.1)));
            format!("![[{target}|{}]]", old.map_or_else(|| width.to_string(), alt))
        }
        None => match embed[2..].split_once("](") {
            Some((old, rest)) if old.is_empty() => format!("![{width}]({rest}"),
            Some((old, rest)) => format!("![{}]({rest}", alt(old)),
            None => embed.into(),
        },
    }
}

fn picture(a: &App, img: &Image, size: Option<f32>, cap: &str, f: &str, src: &Src, (embed, at): (&str, usize)) -> El {
    let fs = f.to_string();
    let k = hash(f) ^ src.key;
    let natural = img.size().map_or(640.0, |s| s[0] as f32);
    let width = a.resize.filter(|r| r.0 == k).map_or_else(|| size.unwrap_or(natural), |r| r.1).min(a.width());
    let pic = image_el(a, img, Some(width), &format!("img{k}")).w_full().role("button").label(if cap.is_empty() { stem(f).to_string() } else { cap.to_string() }).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| {
        if fs.starts_with("http") { s.web(&fs, tx) } else { s.open(View::File(fs.clone()), true, tx) }
    });
    let (path, old) = (src.path.clone(), embed.to_string());
    let grip = el().key(format!("grip{k}")).role("slider").label(tr("Resize picture")).w(12.0).h_full().center().cursor(Cursor::ResizeEw).child(el().w(4.0).h(40.0).radius(2.0).fill(a.th.icon).group_opacity(0.0, 1.0)).on_drag(move |s: &mut App, d, tx| {
        let from = s.resize.filter(|r| r.0 == k).map_or(width, |r| r.2);
        let now = (from + d.dx).clamp(60.0, s.width());
        s.resize = Some((k, now, from));
        if d.phase == rune::Phase::Up {
            s.resize = None;
            let new = resized(&old, now.round() as u32);
            s.change_text(&path, |t| t.get(at..).and_then(|rest| rest.find(&old)).map_or_else(|| t.into(), |i| format!("{}{new}{}", &t[..at + i], &t[at + i + old.len()..])), tx);
        }
    });
    let frame = el().w(width).max_w_full().hover_group().child(pic).child(row().absolute(0.0, 0.0).w_full().h_full().justify_end().child(grip));
    let mut c = col().w_full().gap(6.0).child(frame);
    if !cap.is_empty() {
        c = c.child(text(cap.to_string()).font(SMALL).color(a.th.faint).wrap());
    }
    c
}

pub fn is_image(f: &str) -> bool {
    let e = f.rsplit('.').next().unwrap_or("").to_lowercase();
    matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "svg" | "ico" | "tif" | "tiff")
}

pub fn file_icon(f: &str) -> &'static str {
    match f.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "opus" => "audio",
        "mp4" | "mov" | "webm" | "mkv" => "video",
        "base" => "database",
        "canvas" => "canvas",
        "excalidraw" => "drawing",
        "csv" | "tsv" => "table",
        _ if is_image(f) => "image",
        _ => "file",
    }
}

pub fn opens(f: &str) -> bool {
    crate::pad::is_pad(f) || [".base", ".csv", ".tsv"].iter().any(|e| f.ends_with(e))
}

pub fn file_row(a: &App, f: &str) -> El {
    let th = &a.th;
    let p = f.to_string();
    let d = dir(f);
    row().key(format!("file{}", hash(f))).role("button").label(stem(f).to_string()).w_full().h(52.0).px(14.0).gap(12.0).radius(12.0).border(1.0, th.line).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(th.ic(file_icon(f), 22.0)).child(col().grow(1.0).min_w(0.0).child(text(stem(f).to_string()).font(UI).color(th.text).truncate()).child(text(if d.is_empty() { tr("Vault").to_string() } else { d.to_string() }).font(SMALL).color(th.faint).truncate())).child(text(tr("Open")).font(SMALL_M).color(th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| if opens(&p) { s.open(View::File(p.clone()), false, tx) } else { s.act(&format!("open-file:{p}"), tx) })
}

pub fn web_card(a: &App, u: &str) -> El {
    let th = &a.th;
    let url = u.lines().next().unwrap_or("").trim().to_string();
    if !url.starts_with("http") {
        return text(tr("Paste a web address to make a card")).font(SMALL).color(th.faint);
    }
    let c = a.cards.get(&url).cloned().flatten();
    let (u1, u2) = (url.clone(), url.clone());
    let site = crate::web::site(&url);
    let mut info = col().grow(1.0).min_w(0.0).gap(3.0).py(14.0).px(16.0).child(text(c.as_ref().map_or(site.clone(), |c| c.title.clone())).font(UI.wt(600.0)).color(th.text).truncate());
    if let Some(c) = c.as_ref().filter(|c| !c.text.is_empty()) {
        info = info.child(text(c.text.clone()).font(SMALL).color(th.mut_).wrap().max_lines(2));
    }
    info = info.child(row().gap(6.0).center_y().pt(3.0).child(th.ic("globe", 14.0)).child(text(site).font(SMALL).color(th.faint)));
    let mut r = row().key(format!("card{}", hash(&url))).role("link").label(url.clone()).w_full().min_h(92.0).radius(14.0).border(1.0, th.line).hover_fill(th.sunk).cursor(Cursor::Pointer).on_mount(move |s: &mut App, tx: &mut Tx| s.card(&u1, tx)).on_press(move |s: &mut App, tx: &mut Tx| s.web(&u2, tx)).child(info);
    if let Some(i) = c.and_then(|c| c.image).and_then(|i| a.image(&i)).filter(|i| i.is_ready()) {
        r = r.child(el().w(190.0).corners([0.0, 13.0, 13.0, 0.0]).pixels_fit(i.pixels(), SurfaceFit::Fill));
    }
    r
}

fn toc(a: &App, src: &Src) -> El {
    let th = &a.th;
    let t = a.docs.get(&src.path).map(|d| d.text().to_string()).or_else(|| a.ix.get(&src.path).map(|n| n.text.to_string())).unwrap_or_default();
    let mut c = col().w_full().radius(14.0).fill(th.sunk).px(16.0).py(12.0).gap(2.0);
    let mut any = false;
    for b in md::blocks(&t, md::front(&t)) {
        if let Kind::Head(n) = b.kind {
            any = true;
            let (p, at) = (src.path.clone(), b.at.start);
            let name = md::plain(&t[b.mark..b.at.end]);
            c = c.child(row().key(format!("toc{at}")).role("link").label(name.clone()).h(28.0).pl((n - 1) as f32 * 16.0).center_y().cursor(Cursor::Pointer).child(text(name).font(UI_R).color(if n < 3 { th.text } else { th.mut_ }).truncate()).on_press(move |s: &mut App, tx: &mut Tx| s.jump_to(&p, at, tx)));
        }
    }
    if any { c } else { c.child(text(tr("Add headings to fill this list")).font(SMALL).color(th.faint)) }
}

fn query(a: &App, q: &str, _src: &Src) -> El {
    let th = &a.th;
    let q = q.trim();
    let hits = crate::find::search(&a.ix, q, 20);
    let mut c = col().w_full().radius(14.0).border(1.0, th.line).padding(6.0).child(row().h(32.0).px(10.0).gap(8.0).center_y().child(th.ic("results", 16.0)).child(text(if q.is_empty() { tr("Type a search inside this block").to_string() } else { q.to_string() }).font(SMALL_M).color(th.mut_).truncate().grow(1.0)).child(text(hits.len().to_string()).font(SMALL).color(th.faint)));
    for h in hits {
        c = c.child(note_row(a, h.id, "", &format!("q{}", hash(q))));
    }
    c
}

pub fn note_icon(a: &App, name: &str, size: f32) -> El {
    if crate::icons::has(name) || name.is_empty() {
        return a.th.ic(if name.is_empty() { "note" } else { name }, size);
    }
    if crate::app::is_pic(name) {
        return match a.small(name).filter(|i| i.is_ready()) {
            Some(i) => el().size(size, size).radius(size * 0.24).pixels_fit(i.pixels(), SurfaceFit::Fill),
            None => a.th.ic("image", size),
        };
    }
    let (n, c) = name.split_once(' ').unwrap_or((name, ""));
    if crate::icons::has(n) {
        return a.th.icm(n, size, a.th.vivid(crate::theme::vivid_id(c)));
    }
    if name.is_ascii() {
        return a.th.ic("note", size);
    }
    el().size(size, size).center().child(text(name.chars().take(2).collect::<String>()).font(ts(size * 0.86, size, 400.0)))
}

pub fn note_row(a: &App, id: u32, sub: &str, key: &str) -> El {
    let n = &a.ix.notes[id as usize];
    let th = &a.th;
    let (p, q) = (n.path.to_string(), n.path.to_string());
    let mut c = col().grow(1.0).min_w(0.0).child(marked(a, &a.name_of(n), "", UI).color(th.text));
    if !sub.is_empty() {
        c = c.child(marked(a, sub, "", SMALL).color(th.mut_));
    }
    row()
        .key(format!("{key}:{p}"))
        .role("button")
        .label(a.name_of(n))
        .w_full()
        .min_h(if sub.is_empty() { 38.0 } else { 52.0 })
        .px(10.0)
        .gap(11.0)
        .radius(10.0)
        .center_y()
        .hover_fill(th.sunk)
        .cursor(Cursor::Pointer)
        .child(note_icon(a, &a.icon_of(n), 20.0))
        .child(c)
        .on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p.clone()), false, tx))
        .on_middle_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(q.clone()), true, tx))
}

pub fn marked(a: &App, t: &str, q: &str, st: TextStyle) -> El {
    let t = &format!("\u{200e}{t}");
    let spans = crate::find::all(t, q)
        .take(if q.is_empty() { 0 } else { 8 })
        .map(|i| {
            let mut s = Span::new(i, i + q.len());
            s.bg = Some(a.th.mark);
            s
        })
        .collect();
    rich(t.to_string(), spans).font(st).truncate().align(Align::Start)
}

#[cfg(test)]
mod tests {
    use super::resized;

    #[test]
    fn a_new_width_replaces_the_old_one_and_keeps_the_caption() {
        assert_eq!(resized("![[a.png]]", 300), "![[a.png|300]]");
        assert_eq!(resized("![[a.png|Sea|200x100]]", 300), "![[a.png|Sea|300]]");
        assert_eq!(resized("![Sea](a.png)", 80), "![Sea|80](a.png)");
        assert_eq!(resized("![](a.png)", 80), "![80](a.png)");
    }
}
