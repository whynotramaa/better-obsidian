
use std::path::PathBuf;
use std::sync::Arc;

use rune_image::{encode_png_rgba8, probe_raster, raster_rgba_contain};
use rune_mermaid::DiagramStyle;

use crate::html::unquote;
use crate::lang::trf;
use crate::md::{self, Ink, Kind};
use crate::note::{Hit, Index, stem};

pub struct Desk {
    pub ix: Arc<Index>,
    pub root: PathBuf,
    pub web: bool,
    pub style: DiagramStyle,
}

pub fn paper_style() -> DiagramStyle {
    crate::block::diagram_style(&crate::theme::light(), 620.0)
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub under: bool,
    pub code: bool,
    pub mark: bool,
    pub sup: bool,
    pub link: Option<String>,
    pub ink: Option<[u8; 3]>,
}

#[derive(Clone, Debug)]
pub struct Pic {
    pub data: Vec<u8>,
    pub kind: &'static str,
    pub w: f32,
    pub h: f32,
    pub down: f32,
}

#[derive(Clone, Debug)]
pub enum Run {
    Text(String, Look),
    Pic(Pic),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Head(u8),
    Para,
    Bullet(u8),
    Number(u8, u32),
    Task(u8, bool),
}

#[derive(Clone, Debug)]
pub enum Body {
    Text(Shape, Vec<Run>),
    Code(String),
    Table(Vec<Vec<Vec<Run>>>),
    Pic(Pic),
    Rule,
}

#[derive(Clone, Debug)]
pub struct Bit {
    pub body: Body,
    pub deep: u8,
}

fn color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
        let at = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        return Some([at(0)?, at(2)?, at(4)?]);
    }
    Some(match s {
        "red" => [0xc2, 0x2a, 0x2a],
        "orange" => [0xc2, 0x5a, 0x10],
        "yellow" | "amber" => [0x9a, 0x6a, 0x00],
        "green" => [0x1c, 0x7a, 0x3a],
        "blue" => [0x1f, 0x55, 0xc4],
        "purple" | "violet" => [0x6a, 0x3f, 0xc4],
        "pink" => [0xb8, 0x2a, 0x70],
        "gray" | "grey" => [0x6a, 0x68, 0x64],
        _ => return None,
    })
}

pub fn runs(s: &str) -> Vec<Run> {
    let mut k = Vec::new();
    md::inline(s, 0..s.len(), &mut k);
    let mut cuts = vec![0, s.len()];
    for t in &k {
        cuts.extend([t.at.start, t.at.end, t.body.start, t.body.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Run> = Vec::new();
    'next: for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let mut l = Look::default();
        for t in k.iter().filter(|t| t.at.start <= a && b <= t.at.end) {
            let inside = t.body.start <= a && b <= t.body.end;
            match t.ink {
                Ink::Tag => l.ink = Some([0x6a, 0x68, 0x64]),
                Ink::Math if inside => {
                    if let Some(p) = crate::tex::print(&s[a..b], 10.5) {
                        out.push(Run::Pic(p));
                        continue 'next;
                    }
                    l.italic = true;
                }
                Ink::Comment | Ink::BlockId => continue 'next,
                _ if !inside => continue 'next,
                Ink::Bold => l.bold = true,
                Ink::Italic => l.italic = true,
                Ink::Strike => l.strike = true,
                Ink::Under => l.under = true,
                Ink::Code => l.code = true,
                Ink::Mark | Ink::Back => l.mark = true,
                Ink::Color => l.ink = color(&s[t.dest.clone()]),
                Ink::Foot => l.sup = true,
                Ink::Link | Ink::Url if s[t.dest.clone()].contains(':') => {
                    l.under = true;
                    l.link = Some(s[t.dest.clone()].to_string());
                }
                _ => {}
            }
        }
        let x = s[a..b].replace('\n', " ").replace("<br>", " ");
        match out.last_mut() {
            Some(Run::Text(t, m)) if *m == l => t.push_str(&x),
            _ => out.push(Run::Text(x, l)),
        }
    }
    out
}

const WIDE: f32 = 467.0;

fn fit(mut p: Pic, want: Option<f32>) -> Pic {
    let r = p.h / p.w.max(1.0);
    p.w = want.unwrap_or(p.w).min(WIDE);
    p.h = p.w * r;
    if p.h > 620.0 {
        p.h = 620.0;
        p.w = p.h / r;
    }
    p
}

pub fn svg(t: &[u8]) -> Option<Pic> {
    use resvg::{tiny_skia, usvg};
    let mut db = usvg::fontdb::Database::new();
    crate::FONTS.iter().for_each(|f| db.load_font_data(f.to_vec()));
    db.set_sans_serif_family("Schibsted Grotesk");
    db.set_monospace_family("Geist Mono");
    let font = usvg::FontdbResolver::new(move || db);
    let o = usvg::Options { font_family: "Schibsted Grotesk".into(), ..Default::default() };
    let t = usvg::Tree::from_data(t, &o, &usvg::Resolvers { font: &font, ..Default::default() }).ok()?;
    let (w, h) = (t.size().width(), t.size().height());
    let z = 2.5_f32.min(6000.0 / w.max(h));
    let mut m = tiny_skia::Pixmap::new((w * z).ceil() as u32, (h * z).ceil() as u32)?;
    resvg::render(&t, tiny_skia::Transform::from_scale(z, z), &mut m.as_mut());
    Some(Pic { data: m.encode_png().ok()?, kind: "png", w: w * 0.75, h: h * 0.75, down: 0.0 })
}

pub fn raster(name: &str, b: Vec<u8>) -> Option<Pic> {
    if name.to_lowercase().ends_with(".svg") {
        return svg(&b);
    }
    let i = probe_raster(&b, Default::default()).ok()?;
    let size = i.upright_size.unwrap_or(i.encoded_size);
    let [w, h] = size.map(|v| v as f32 * 0.75);
    let kind = match b.get(..4)? {
        [0x89, b'P', b'N', b'G'] => "png",
        [0xff, 0xd8, ..] if size == i.encoded_size => "jpeg",
        b"GIF8" => "gif",
        _ => {
            let (iw, ih, px) = raster_rgba_contain(&b, size[0], size[1], Default::default()).ok()?;
            return Some(Pic { data: encode_png_rgba8(iw, ih, &px).ok()?, kind: "png", w, h, down: 0.0 });
        }
    };
    Some(Pic { data: b, kind, w, h, down: 0.0 })
}

pub fn read(a: &Desk, from: &str, t: &str) -> Vec<Bit> {
    let mut o = Vec::new();
    walk(a, from, t, 0, 0, &mut o);
    o
}

fn walk(a: &Desk, from: &str, t: &str, deep: u8, level: u8, o: &mut Vec<Bit>) {
    let push = |o: &mut Vec<Bit>, body: Body| o.push(Bit { body, deep });
    let bs = md::blocks(t, if deep == 0 { md::front(t) } else { 0 });
    let mut nums: Vec<(u16, u32)> = Vec::new();
    let mut i = 0;
    while i < bs.len() {
        let b = &bs[i];
        i += 1;
        let s = &t[b.at.clone()];
        if !matches!(b.kind, Kind::Item | Kind::Blank) {
            nums.clear();
        }
        match b.kind {
            Kind::Blank | Kind::Comment => {}
            Kind::Head(n) => push(o, Body::Text(Shape::Head(n), runs(t[b.mark..b.at.end].trim_end().trim_end_matches('#').trim_end()))),
            Kind::Para => {
                let mut end = b.at.end;
                while bs.get(i).is_some_and(|n| n.kind == Kind::Para) {
                    end = bs[i].at.end;
                    i += 1;
                }
                let s = t[b.at.start..end].trim();
                if !(s.starts_with("%%") && s.ends_with("%%")) {
                    push(o, Body::Text(Shape::Para, runs(s)));
                }
            }
            Kind::Item => {
                let lead = t[b.at.start..b.mark].trim();
                let lv = (b.indent / 2).min(8) as u8;
                let from = if b.task.is_some() { (b.mark + 4).min(b.at.end) } else { b.mark };
                let shape = match b.task {
                    Some(c) => Shape::Task(lv, matches!(c, b'x' | b'X')),
                    None => match lead.trim_end_matches(['.', ')']).parse::<u32>() {
                        Ok(n) => {
                            nums.retain(|x| x.0 <= b.indent);
                            let v = match nums.last_mut().filter(|x| x.0 == b.indent) {
                                Some(x) => {
                                    x.1 += 1;
                                    x.1
                                }
                                None => {
                                    nums.push((b.indent, n));
                                    n
                                }
                            };
                            Shape::Number(lv, v)
                        }
                        Err(_) => Shape::Bullet(lv),
                    },
                };
                push(o, Body::Text(shape, runs(&t[from..b.at.end])));
            }
            Kind::Quote => walk(a, from, &unquote(s), deep + 1, level, o),
            Kind::Callout => {
                let q = unquote(s);
                let (h, r) = q.split_once('\n').unwrap_or((&q, ""));
                let kind = h.get(2..).and_then(|h| h.split(['|', ']']).next()).unwrap_or("").to_string();
                let title = h.split_once(']').map_or("", |x| x.1).trim_start_matches(['-', '+']).trim();
                let bare = matches!(kind.as_str(), "columns" | "multi-column");
                let title = if title.is_empty() && !bare { crate::app::cap(&kind) } else { title.to_string() };
                if !title.is_empty() {
                    o.push(Bit { body: Body::Text(Shape::Para, vec![Run::Text(title, Look { bold: true, ..Look::default() })]), deep: deep + 1 });
                }
                if bare {
                    r.split("\n---\n").for_each(|p| walk(a, from, p, deep + 1, level, o));
                } else {
                    walk(a, from, r, deep + 1, level, o);
                }
            }
            Kind::Html => {
                let title = s.find("<summary>").zip(s.find("</summary>")).filter(|x| x.0 < x.1);
                let at = title.map_or(s.find('>').map_or(0, |i| i + 1), |x| x.1 + 10);
                if let Some((x, y)) = title {
                    push(o, Body::Text(Shape::Para, vec![Run::Text(s[x + 9..y].to_string(), Look { bold: true, ..Look::default() })]));
                }
                walk(a, from, &s[at.min(s.len())..s.rfind("</details>").unwrap_or(s.len()).max(at.min(s.len()))], deep + 1, level, o);
            }
            Kind::Code => {
                let c = b.code_body(t);
                match &t[b.lang.clone()] {
                    "mermaid" => match rune_mermaid::try_render_svg(c, &a.style).ok().and_then(|s| svg(s.as_bytes())) {
                        Some(p) => push(o, Body::Pic(fit(p, None))),
                        None => push(o, Body::Code(c.to_string())),
                    },
                    "query" | "toc" | "base" | "button" => {}
                    _ => push(o, Body::Code(c.replace('\t', "    "))),
                }
            }
            Kind::Math => {
                let m = s.trim().trim_start_matches("$$").trim_end_matches("$$").trim();
                match crate::tex::print(m, 12.0) {
                    Some(p) => push(o, Body::Pic(fit(p, None))),
                    None => push(o, Body::Code(m.to_string())),
                }
            }
            Kind::Rule => push(o, Body::Rule),
            Kind::Table => push(o, Body::Table(s.lines().enumerate().filter(|x| x.0 != 1).map(|(_, l)| md::cells(l).into_iter().map(|r| runs(&l[r])).collect()).collect())),
            Kind::Embed => {
                let s = s.trim();
                let (target, alt, md_) = match s.strip_prefix("![[") {
                    Some(x) => {
                        let x = x.trim_end_matches("]]");
                        let (t, a) = x.split_once('|').unwrap_or((x, ""));
                        (t.to_string(), a.to_string(), false)
                    }
                    None => {
                        let i = s.find("](").unwrap_or(s.len() - 2);
                        (crate::note::unesc(s[i + 2..].trim_end_matches(')')), s[2..i.max(2)].to_string(), true)
                    }
                };
                let size = alt.rsplit('|').next().and_then(|x| x.split('x').next()).and_then(|x| x.trim().parse::<f32>().ok()).map(|x| x * 0.75);
                let (file, sub) = target.split_once('#').unwrap_or((&target, ""));
                let hit = if target.starts_with("http") { None } else { a.ix.find(from, file, md_) };
                let bytes = match &hit {
                    Some(Hit::File(i)) => std::fs::read(a.root.join(&*a.ix.files[*i as usize])).ok(),
                    None if target.starts_with("http") && a.web => crate::web::bytes(&target, 12_000_000).ok(),
                    _ => None,
                };
                if let Some(p) = bytes.and_then(|b| raster(file, b)) {
                    push(o, Body::Pic(fit(p, size)));
                    if !alt.is_empty() && size.is_none() {
                        push(o, Body::Text(Shape::Para, vec![Run::Text(alt, Look { italic: true, ink: color("grey"), ..Look::default() })]));
                    }
                } else if let Some(Hit::Note(i)) = hit.as_ref().filter(|h| matches!(h, Hit::Note(i) if crate::lock::sealed(&a.ix.notes[*i as usize].text))) {
                    let locked = trf("{} is locked and was left out", &[&stem(&a.ix.notes[*i as usize].path)]);
                    push(o, Body::Text(Shape::Para, vec![Run::Text(locked, Look { italic: true, ink: color("grey"), ..Look::default() })]));
                } else if let Some(Hit::Note(i)) = hit.filter(|_| level < 3) {
                    let n = &a.ix.notes[i as usize];
                    let live = &*n.text;
                    let body = if sub.is_empty() { &live[md::front(live)..] } else { md::section(live, sub).map_or("", |r| &live[r]) };
                    walk(a, &n.path, body, deep + 1, level + 1, o);
                } else {
                    let l = target.starts_with("http").then(|| target.clone());
                    push(o, Body::Text(Shape::Para, vec![Run::Text(if l.is_some() { target.clone() } else { format!("Attached: {}", stem(file)) }, Look { under: l.is_some(), link: l, ..Look::default() })]));
                }
            }
        }
    }
}
