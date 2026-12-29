
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

use krilla::action::LinkAction;
use krilla::annotation::{LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use resvg::usvg::fontdb;

use crate::lang::{tr};
use crate::bits::{Bit, Body, Look, Pic, Run, Shape};

const PAGE: (f32, f32) = (595.28, 841.89);
const M: f32 = 64.0;
const INK: [u8; 3] = [0x1c, 0x1b, 0x1a];
const SOFT: [u8; 3] = [0x7a, 0x77, 0x72];
const LINE: [u8; 3] = [0xe0, 0xde, 0xd9];
const SUNK: [u8; 3] = [0xf5, 0xf4, 0xf1];

struct Face {
    font: Font,
    rb: rustybuzz::Face<'static>,
}

fn face(data: &'static [u8], i: u32, weight: f32) -> Option<Arc<Face>> {
    let mut rb = rustybuzz::Face::from_slice(data, i)?;
    rb.set_variation(rustybuzz::ttf_parser::Tag::from_bytes(b"wght"), weight);
    Some(Arc::new(Face { font: Font::new_variable(data.into(), i, &[(Tag::new(b"wght"), weight)])?, rb }))
}

fn other(c: char) -> Option<Arc<Face>> {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    static HAD: Mutex<Vec<(fontdb::ID, Arc<Face>)>> = Mutex::new(Vec::new());
    let mut had = HAD.lock().ok()?;
    if let Some(f) = had.iter().find(|f| f.1.rb.glyph_index(c).is_some()) {
        return Some(f.1.clone());
    }
    let db = DB.get_or_init(|| {
        let mut d = fontdb::Database::new();
        d.load_system_fonts();
        d
    });
    let has = |f: &&fontdb::FaceInfo| db.with_face_data(f.id, |d, i| rustybuzz::ttf_parser::Face::parse(d, i).is_ok_and(|f| f.glyph_index(c).is_some())) == Some(true);
    let plain = |f: &&fontdb::FaceInfo| f.style == fontdb::Style::Normal && f.weight.0 == 400 && !f.monospaced;
    let f = db.faces().filter(plain).find(has).or_else(|| db.faces().find(has))?;
    let data: &'static [u8] = Vec::leak(db.with_face_data(f.id, |d, _| d.to_vec())?);
    let x = face(data, f.index, 400.0)?;
    had.push((f.id, x.clone()));
    Some(x)
}

struct Set {
    plain: Arc<Face>,
    bold: Arc<Face>,
    mono: Arc<Face>,
}

#[derive(Clone)]
struct Atom {
    face: Option<Arc<Face>>,
    glyphs: Vec<KrillaGlyph>,
    text: String,
    size: f32,
    w: f32,
    look: Look,
    pic: Option<Pic>,
    rtl: bool,
}

impl Atom {
    fn space(&self) -> bool {
        self.pic.is_none() && self.text.trim().is_empty()
    }
}

pub fn starts_rtl(r: &[Run]) -> bool {
    r.iter().find_map(|r| match r {
        Run::Text(t, _) => t.chars().find(|c| c.is_alphabetic()).map(is_rtl),
        Run::Pic(_) => None,
    }) == Some(true)
}

fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff)
}

fn wide(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff)
}

fn shape(f: &Face, t: &str) -> (Vec<KrillaGlyph>, f32) {
    let mut b = rustybuzz::UnicodeBuffer::new();
    b.push_str(t);
    b.guess_segment_properties();
    let out = rustybuzz::shape(&f.rb, &[], b);
    let em = f.rb.units_per_em() as f32;
    let (inf, pos) = (out.glyph_infos(), out.glyph_positions());
    let mut starts: Vec<usize> = inf.iter().map(|i| i.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut w = 0.0;
    let g = inf
        .iter()
        .zip(pos)
        .map(|(i, p)| {
            let s = i.cluster as usize;
            let e = starts.iter().find(|x| **x > s).copied().unwrap_or(t.len());
            let v = |x: i32| x as f32 / em;
            w += v(p.x_advance);
            KrillaGlyph::new(GlyphId::new(i.glyph_id), v(p.x_advance), v(p.x_offset), v(p.y_offset), v(p.y_advance), s..e, None)
        })
        .collect();
    (g, w)
}

impl Set {
    fn new(name: &str) -> Option<Set> {
        let at = |n: &str| {
            crate::FONTS.iter().copied().find(|f| {
                rustybuzz::Face::from_slice(f, 0).is_some_and(|f| f.names().into_iter().any(|x| x.name_id == 1 && x.to_string().is_some_and(|x| x.starts_with(n))))
            })
        };
        let t = at(name).or_else(|| at("Schibsted Grotesk"))?;
        Some(Set { plain: face(t, 0, 400.0)?, bold: face(t, 0, 650.0)?, mono: face(at("Geist Mono")?, 0, 400.0)? })
    }

    fn atoms(&self, runs: &[Run], size: f32, bold: bool) -> Vec<Atom> {
        let mut out = Vec::new();
        for r in runs {
            let (t, l) = match r {
                Run::Text(t, l) => (t, l),
                Run::Pic(p) => {
                    out.push(Atom { face: None, glyphs: vec![], text: String::new(), size, w: p.w, look: Look::default(), pic: Some(p.clone()), rtl: false });
                    continue;
                }
            };
            let f = if l.code { &self.mono } else if l.bold || bold { &self.bold } else { &self.plain };
            let size = if l.sup { size * 0.7 } else if l.code { size * 0.9 } else { size };
            let mut from = 0;
            let mut last: Option<(Arc<Face>, u8)> = None;
            let mut cut = |x: Range<usize>, f: Arc<Face>| {
                let s = &t[x];
                if !s.is_empty() {
                    let (glyphs, w) = shape(&f, s);
                    out.push(Atom { face: Some(f), glyphs, text: s.into(), size, w: w * size, look: l.clone(), pic: None, rtl: s.chars().any(is_rtl) });
                }
            };
            for (i, c) in t.char_indices() {
                let joins = matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{fe0e}') || matches!(c as u32, 0x300..=0x36f | 0x1f3fb..=0x1f3ff);
                let kind = if c.is_whitespace() { 0 } else if wide(c) { 2 } else { 1 };
                let g = match &last {
                    Some((f, _)) if joins => f.clone(),
                    _ if c.is_whitespace() || f.rb.glyph_index(c).is_some() => f.clone(),
                    _ => other(c).unwrap_or_else(|| f.clone()),
                };
                if let Some((p, k)) = &last
                    && !joins
                    && (!Arc::ptr_eq(p, &g) || *k != kind || kind == 2)
                {
                    cut(from..i, p.clone());
                    from = i;
                }
                last = Some((g, if joins { last.as_ref().map_or(1, |x| x.1) } else { kind }));
            }
            if let Some((f, _)) = last {
                cut(from..t.len(), f);
            }
        }
        out
    }

    fn lines(&self, runs: &[Run], size: f32, bold: bool, wide: f32) -> Vec<Vec<Atom>> {
        let mut out: Vec<Vec<Atom>> = vec![vec![]];
        let mut x = 0.0;
        let atoms = self.atoms(runs, size, bold);
        let mut i = 0;
        while i < atoms.len() {
            let mut j = i + 1;
            if !atoms[i].space() {
                while j < atoms.len() && !atoms[j].space() && atoms[j].pic.is_none() && atoms[i].pic.is_none() && !atoms[j].text.starts_with(self::wide) && !atoms[j - 1].text.starts_with(self::wide) {
                    j += 1;
                }
            }
            let w: f32 = atoms[i..j].iter().map(|a| a.w).sum();
            if x + w > wide && x > 0.0 && !atoms[i].space() {
                while out.last().and_then(|l| l.last()).is_some_and(Atom::space) {
                    out.last_mut().map(Vec::pop);
                }
                out.push(vec![]);
                x = 0.0;
            }
            for a in &atoms[i..j] {
                if a.w > wide && a.pic.is_none() && let Some(f) = &a.face {
                    for c in a.text.chars() {
                        let (glyphs, w) = shape(f, c.encode_utf8(&mut [0; 4]));
                        let w = w * a.size;
                        if x + w > wide {
                            out.push(vec![]);
                            x = 0.0;
                        }
                        x += w;
                        out.last_mut().unwrap().push(Atom { glyphs, w, text: c.to_string(), ..a.clone() });
                    }
                } else if !(x == 0.0 && out.len() > 1 && a.space()) {
                    x += a.w;
                    out.last_mut().unwrap().push(a.clone());
                }
            }
            i = j;
        }
        out
    }
}

fn order(l: &mut [Atom], rtl: bool) {
    if rtl {
        l.reverse();
    }
    let mut i = 0;
    while i < l.len() {
        if l[i].rtl == rtl || l[i].space() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut end = j;
        while j < l.len() && (l[j].rtl != rtl || l[j].space()) {
            j += 1;
            if !l[j - 1].space() {
                end = j;
            }
        }
        l[i..end].reverse();
        i = j;
    }
}

enum Op {
    Text { x: f32, y: f32, a: Atom, ink: [u8; 3] },
    Rect { x: f32, y: f32, w: f32, h: f32, ink: [u8; 3] },
    Pic { x: f32, y: f32, p: Pic },
    Tick { x: f32, y: f32, on: bool },
}

#[derive(Default)]
struct Sheet {
    ops: Vec<Op>,
    links: Vec<([f32; 4], String)>,
}

struct Paper {
    set: Set,
    pages: Vec<Sheet>,
    y: f32,
    heads: Vec<(u8, String, usize, f32)>,
}

impl Paper {
    fn put(&mut self, op: Op) {
        self.pages.last_mut().unwrap().ops.push(op);
    }

    fn room(&mut self, h: f32) -> bool {
        if self.y + h <= PAGE.1 - M || self.y <= M {
            return false;
        }
        self.pages.push(Sheet::default());
        self.y = M;
        true
    }

    fn line(&mut self, mut l: Vec<Atom>, x: f32, base: f32, wide: f32, rtl: bool, ink: [u8; 3]) {
        order(&mut l, rtl);
        let w: f32 = l.iter().map(|a| a.w).sum();
        let mut x = if rtl { x + wide - w } else { x };
        for a in l {
            let w = a.w;
            if let Some(p) = a.pic {
                self.put(Op::Pic { x, y: base - p.h + p.down, p });
                x += w;
                continue;
            }
            let s = a.size;
            if a.look.mark {
                self.put(Op::Rect { x, y: base - s * 0.95, w, h: s * 1.25, ink: [0xfb, 0xee, 0xa8] });
            }
            if a.look.code {
                self.put(Op::Rect { x: x - 1.5, y: base - s * 1.0, w: w + 3.0, h: s * 1.35, ink: [0xee, 0xec, 0xe8] });
            }
            let ink = a.look.ink.unwrap_or(if a.look.link.is_some() { [0x1f, 0x55, 0xc4] } else { ink });
            if a.look.under {
                self.put(Op::Rect { x, y: base + s * 0.14, w, h: s * 0.055, ink });
            }
            if a.look.strike {
                self.put(Op::Rect { x, y: base - s * 0.28, w, h: s * 0.065, ink });
            }
            if let Some(u) = &a.look.link {
                self.pages.last_mut().unwrap().links.push(([x, base - s, w, s * 1.3], u.clone()));
            }
            let up = if a.look.sup { s * 0.5 } else { 0.0 };
            if !a.space() {
                self.put(Op::Text { x, y: base - up, a, ink });
            }
            x += w;
        }
    }

    fn text(&mut self, r: &[Run], size: f32, bold: bool, x: f32, wide: f32, high: f32, ink: [u8; 3], bars: &[f32]) {
        let rtl = starts_rtl(r);
        for l in self.set.lines(r, size, bold, wide) {
            let up = l.iter().filter_map(|a| a.pic.as_ref()).map(|p| p.h - p.down).fold(size * 0.8, f32::max) - size * 0.8;
            let down = l.iter().filter_map(|a| a.pic.as_ref()).map(|p| p.down).fold(size * 0.25, f32::max) - size * 0.25;
            let h = high + up + down;
            self.room(h);
            for b in bars {
                self.put(Op::Rect { x: *b, y: self.y, w: 2.0, h, ink: LINE });
            }
            let base = self.y + up + (high + size * 0.72) / 2.0;
            self.line(l, x, base, wide, rtl, ink);
            self.y += h;
        }
    }

    fn gap(&mut self, h: f32, bars: &[f32]) {
        if self.y > M && self.y + h < PAGE.1 - M {
            for b in bars {
                self.put(Op::Rect { x: *b, y: self.y, w: 2.0, h, ink: LINE });
            }
            self.y += h;
        }
    }

    fn table(&mut self, t: &[Vec<Vec<Run>>], x: f32, wide: f32) {
        const S: f32 = 9.5;
        let n = t.iter().map(Vec::len).max().unwrap_or(0);
        if n == 0 {
            return;
        }
        let mut want = vec![30.0_f32; n];
        let mut least = vec![24.0_f32; n];
        for (i, r) in t.iter().enumerate() {
            for (c, r) in r.iter().enumerate() {
                let a = self.set.atoms(r, S, i == 0);
                want[c] = want[c].max(a.iter().map(|a| a.w).sum::<f32>() + 14.0);
                least[c] = least[c].max(a.iter().map(|a| a.w).fold(0.0, f32::max).min(wide / n as f32 - 14.0) + 14.0);
            }
        }
        let (sum, min): (f32, f32) = (want.iter().sum(), least.iter().sum());
        let k = if sum > wide { ((wide - min) / (sum - min).max(1.0)).max(0.0) } else { 1.0 };
        let mut w: Vec<f32> = want.iter().zip(&least).map(|(w, l)| l + (w - l) * k).collect();
        let grow = (wide - w.iter().sum::<f32>()).max(0.0) / n as f32;
        w.iter_mut().for_each(|w| *w += grow);
        let mut i = 0;
        let mut head = false;
        while i < t.len() {
            let row = if head { 0 } else { i };
            let cells: Vec<Vec<Vec<Atom>>> = (0..n).map(|c| t[row].get(c).map_or(vec![vec![]], |r| self.set.lines(r, S, row == 0, w[c] - 14.0))).collect();
            let h = cells.iter().map(Vec::len).max().unwrap_or(1) as f32 * 14.0 + 9.0;
            if self.room(h) && i > 0 {
                head = true;
                continue;
            }
            if row == 0 {
                self.put(Op::Rect { x, y: self.y, w: wide, h, ink: SUNK });
            }
            let mut cx = x;
            for (c, ls) in cells.into_iter().enumerate() {
                for (k, l) in ls.into_iter().enumerate() {
                    let rtl = l.iter().find(|a| !a.space()).is_some_and(|a| a.rtl);
                    self.line(l, cx + 7.0, self.y + 4.5 + k as f32 * 14.0 + 10.3, w[c] - 14.0, rtl, INK);
                }
                cx += w[c];
            }
            self.y += h;
            self.put(Op::Rect { x, y: self.y - 0.6, w: wide, h: 0.6, ink: LINE });
            if head {
                head = false;
            } else {
                i += 1;
            }
        }
    }

    fn bit(&mut self, b: &Bit, next: Option<&Bit>) {
        let bars: Vec<f32> = (0..b.deep).map(|i| M + i as f32 * 14.0).collect();
        let x = M + b.deep as f32 * 14.0;
        let wide = PAGE.0 - M - x;
        let mut after = 7.0;
        match &b.body {
            Body::Text(Shape::Head(n), r) => {
                let s = [21.0, 16.5, 13.5, 12.0, 11.0, 10.5][(*n as usize).clamp(1, 6) - 1];
                if self.y > M {
                    self.gap(if *n < 3 { 12.0 } else { 7.0 }, &bars);
                }
                self.room(s * 1.35 + 40.0);
                let t: String = r.iter().map(|r| if let Run::Text(t, _) = r { t.as_str() } else { "" }).collect();
                self.heads.push((*n, t, self.pages.len() - 1, self.y));
                self.text(r, s, true, x, wide, s * 1.35, INK, &bars);
                after = 5.0;
            }
            Body::Text(Shape::Para, r) => self.text(r, 10.5, false, x, wide, 16.5, if b.deep > 0 { [0x4a, 0x48, 0x44] } else { INK }, &bars),
            Body::Text(k, r) => {
                let (lv, mark) = match k {
                    Shape::Bullet(l) => (*l, Some(if l % 2 == 0 { "•".into() } else { "◦".to_string() })),
                    Shape::Number(l, n) => (*l, Some(format!("{n}."))),
                    Shape::Task(l, _) => (*l, None),
                    _ => (0, None),
                };
                let x = x + lv as f32 * 18.0;
                self.room(16.5);
                match mark {
                    Some(m) => {
                        let l = self.set.atoms(&[Run::Text(m, Look::default())], 10.5, false);
                        let w: f32 = l.iter().map(|a| a.w).sum();
                        let at = (x + 13.0 - w).max(x);
                        self.line(l, at, self.y + 12.0, w, false, SOFT);
                    }
                    None => self.put(Op::Tick { x: x + 3.0, y: self.y + 3.6, on: matches!(k, Shape::Task(_, true)) }),
                }
                let done = matches!(k, Shape::Task(_, true));
                self.text(r, 10.5, false, x + 19.0, wide - 19.0 - lv as f32 * 18.0, 16.5, if done { SOFT } else { INK }, &bars);
                if matches!(next, Some(Bit { body: Body::Text(Shape::Bullet(_) | Shape::Number(..) | Shape::Task(..), _), .. })) {
                    after = 2.0;
                }
            }
            Body::Code(t) => {
                self.gap(3.0, &bars);
                self.code_edge(x, wide);
                for l in t.split('\n') {
                    let r = [Run::Text(l.trim_end().replace(' ', "\u{a0}"), Look::default())];
                    let mono = Set { plain: self.set.mono.clone(), bold: self.set.mono.clone(), mono: self.set.mono.clone() };
                    for l in mono.lines(&r, 8.8, false, wide - 20.0) {
                        self.room(13.5);
                        self.put(Op::Rect { x, y: self.y, w: wide, h: 13.7, ink: SUNK });
                        self.line(l, x + 10.0, self.y + 10.0, wide - 20.0, false, INK);
                        self.y += 13.5;
                    }
                }
                self.code_edge(x, wide);
                after = 9.0;
            }
            Body::Table(t) => {
                self.gap(3.0, &bars);
                self.table(t, x, wide);
                after = 10.0;
            }
            Body::Pic(p) => {
                let k = (wide / p.w).min(1.0);
                let p = Pic { w: p.w * k, h: p.h * k, ..p.clone() };
                self.room(p.h + 6.0);
                let (y, h) = (self.y + 3.0, p.h);
                let x = if p.kind == "png" && p.down > 0.0 { x + (wide - p.w) / 2.0 } else { x };
                self.put(Op::Pic { x, y, p });
                self.y += h + 6.0;
            }
            Body::Rule => {
                self.gap(6.0, &bars);
                self.put(Op::Rect { x, y: self.y, w: wide, h: 0.7, ink: LINE });
                after = 13.0;
            }
        }
        let keep = next.map_or(0, |n| n.deep.min(b.deep)) as usize;
        self.gap(after, &bars[..keep]);
    }

    fn code_edge(&mut self, x: f32, w: f32) {
        self.put(Op::Rect { x, y: self.y, w, h: 7.2, ink: SUNK });
        self.y += 7.0;
    }
}

fn fill(s: &mut Surface, c: [u8; 3]) {
    s.set_stroke(None);
    s.set_fill(Some(Fill { paint: rgb::Color::new(c[0], c[1], c[2]).into(), ..Default::default() }));
}

fn draw(s: &mut Surface, o: &Op) {
    match o {
        Op::Rect { x, y, w, h, ink } => {
            fill(s, *ink);
            let mut b = PathBuilder::new();
            if let Some(r) = Rect::from_xywh(*x, *y, w.max(0.1), h.max(0.1)) {
                b.push_rect(r);
            }
            if let Some(p) = b.finish() {
                s.draw_path(&p);
            }
        }
        Op::Text { x, y, a, ink } => {
            let Some(f) = &a.face else { return };
            fill(s, *ink);
            let lean = if a.look.italic { -0.2 } else { 0.0 };
            s.push_transform(&Transform::from_row(1.0, 0.0, lean, 1.0, *x, *y));
            s.draw_glyphs(Point::from_xy(0.0, 0.0), &a.glyphs, f.font.clone(), &a.text, a.size, false);
            s.pop();
        }
        Op::Pic { x, y, p } => {
            let d = p.data.clone().into();
            let i = match p.kind {
                "jpeg" => Image::from_jpeg(d, true),
                "gif" => Image::from_gif(d, true),
                _ => Image::from_png(d, true),
            };
            if let (Ok(i), Some(z)) = (i, Size::from_wh(p.w, p.h)) {
                s.push_transform(&Transform::from_translate(*x, *y));
                s.draw_image(i, z);
                s.pop();
            }
        }
        Op::Tick { x, y, on } => {
            let k = rgb::Color::new(SOFT[0], SOFT[1], SOFT[2]);
            s.set_fill(None);
            s.set_stroke(Some(Stroke { paint: k.into(), width: 0.9, ..Default::default() }));
            let mut b = PathBuilder::new();
            if let Some(r) = Rect::from_xywh(*x, *y, 9.0, 9.0) {
                b.push_rect(r);
            }
            if *on {
                b.move_to(x + 2.0, y + 4.7);
                b.line_to(x + 3.9, y + 6.6);
                b.line_to(x + 7.1, y + 2.6);
            }
            if let Some(p) = b.finish() {
                s.draw_path(&p);
            }
        }
    }
}

pub fn make(title: &str, font: &str, bits: &[Bit]) -> Result<Vec<u8>, String> {
    let set = Set::new(font).ok_or(tr("The fonts could not be read."))?;
    let mut p = Paper { set, pages: vec![Sheet::default()], y: M, heads: vec![] };
    if !matches!(bits.first(), Some(Bit { body: Body::Text(Shape::Head(1), _), .. })) {
        p.text(&[Run::Text(title.into(), Look::default())], 24.0, true, M, PAGE.0 - 2.0 * M, 32.0, INK, &[]);
        p.gap(10.0, &[]);
    }
    for (i, b) in bits.iter().enumerate() {
        p.bit(b, bits.get(i + 1));
    }
    let n = p.pages.len();
    if n > 1 {
        for i in 0..n {
            let l = p.set.atoms(&[Run::Text(format!("{} of {n}", i + 1), Look::default())], 8.5, false);
            let mut x = (PAGE.0 - l.iter().map(|a| a.w).sum::<f32>()) / 2.0;
            for a in l {
                let w = a.w;
                p.pages[i].ops.push(Op::Text { x, y: PAGE.1 - 32.0, a, ink: SOFT });
                x += w;
            }
        }
    }
    let mut d = krilla::Document::new();
    d.set_metadata(krilla::metadata::Metadata::new().title(title.into()).creator("Mike".into()));
    let mut o = Outline::new();
    let mut open: Vec<(u8, OutlineNode)> = Vec::new();
    let shut = |open: &mut Vec<(u8, OutlineNode)>, o: &mut Outline| {
        if let Some((_, n)) = open.pop() {
            match open.last_mut() {
                Some(x) => x.1.push_child(n),
                None => o.push_child(n),
            }
        }
    };
    for (l, t, i, y) in &p.heads {
        while open.last().is_some_and(|x| x.0 >= *l) {
            shut(&mut open, &mut o);
        }
        open.push((*l, OutlineNode::new(t.clone(), XyzDestination::new(*i, Point::from_xy(M, *y)))));
    }
    while !open.is_empty() {
        shut(&mut open, &mut o);
    }
    if !p.heads.is_empty() {
        d.set_outline(o);
    }
    for sh in &p.pages {
        let mut g = d.start_page_with(PageSettings::from_wh(PAGE.0, PAGE.1).ok_or("bad page")?);
        let mut s = g.surface();
        sh.ops.iter().for_each(|o| draw(&mut s, o));
        s.finish();
        for ([x, y, w, h], u) in &sh.links {
            if let Some(r) = Rect::from_xywh(*x, *y, *w, *h) {
                g.add_annotation(LinkAnnotation::new(r, Target::Action(LinkAction::new(u.clone()).into())).into());
            }
        }
        g.finish();
    }
    d.finish().map_err(|e| format!("{e:?}"))
}
