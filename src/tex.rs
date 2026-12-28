use std::cell::RefCell;
use std::fmt::Write;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use rune::{AppHandle, Color, InlineImage, Pixels};
use rune_font::{Cmap, FontRef, GlyphId, GlyphScratch, OutlineSink};

use crate::app::App;

static PACK: &[u8] = include_bytes!("../assets/math/katex-fonts.pack.deflate");
const DENSITY: f32 = 2.0;
const EDGE: f32 = 2.0;

#[derive(Clone)]
pub struct Pic {
    pub px: Pixels,
    pub w: f32,
    pub up: f32,
    pub down: f32,
}

impl Pic {
    pub fn inline(&self) -> InlineImage {
        InlineImage::new(self.px.clone(), self.w - 2.0 * EDGE, self.up - EDGE, self.down - EDGE).bleed(EDGE)
    }
}

pub struct Job {
    pub key: String,
    pub src: String,
    pub size: f32,
    pub ink: Color,
}

pub fn raw(s: &str) -> Option<(&str, bool)> {
    let (t, big) = match s.strip_prefix("$$").and_then(|t| t.strip_suffix("$$")) {
        Some(t) => (t, true),
        None => (s.strip_prefix('$')?.strip_suffix('$')?, false),
    };
    let t = t.trim();
    (!t.is_empty()).then_some((t, big))
}

pub fn start(me: AppHandle<App>) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::spawn(move || {
        while let Ok(j) = rx.recv() {
            let mut done = vec![(j.key, draw(&j.src, j.size, j.ink))];
            while let Ok(j) = rx.try_recv() {
                done.push((j.key, draw(&j.src, j.size, j.ink)));
            }
            me.update(move |s, _| {
                let mut m = s.maths.borrow_mut();
                if m.len() > 2000 {
                    m.clear();
                }
                m.extend(done.into_iter().map(|(k, v)| (k, Some(v))));
            });
        }
    });
    tx
}

type Face = (&'static str, FontRef<'static>, Cmap<'static>, f32);

fn faces() -> &'static [Face] {
    static F: OnceLock<Vec<Face>> = OnceLock::new();
    F.get_or_init(|| {
        let mut out = Vec::new();
        if rune_deflate::inflate_raw_stream(PACK, 0, &mut out, 4 << 20).is_err() {
            return Vec::new();
        }
        let mut b = &*out.leak();
        let mut v = Vec::new();
        b = b.get(8..).unwrap_or(&[]);
        while let Some((&n, r)) = b.split_first() {
            let Some((name, r)) = r.split_at_checked(n as usize) else { break };
            let Some((len, r)) = r.split_first_chunk::<4>() else { break };
            let Some((data, r)) = r.split_at_checked(u32::from_le_bytes(*len) as usize) else { break };
            b = r;
            if let (Ok(name), Ok(f)) = (std::str::from_utf8(name), FontRef::from_data(data))
                && let (Ok(h), Ok(c)) = (f.head(), f.cmap())
            {
                v.push((bare(name), f, c, f32::from(h.units_per_em).max(1.0)));
            }
        }
        v
    })
}

fn bare(n: &str) -> &str {
    let n = n.strip_prefix("KaTeX_").unwrap_or(n);
    n.strip_suffix(".ttf").unwrap_or(n)
}

fn glyph(font: &str, c: char) -> Option<(&'static Face, GlyphId)> {
    [bare(font), "Main-Regular"].iter().find_map(|n| {
        let f = faces().iter().find(|f| f.0 == *n)?;
        f.2.map(c).filter(|g| *g != GlyphId::NOTDEF).map(|g| (f, g))
    })
}

struct Pen<'a> {
    o: &'a mut String,
    x: f32,
    y: f32,
}

impl Pen<'_> {
    fn put(&mut self, c: char, v: &[f32]) {
        self.o.push(c);
        for p in v.chunks_exact(2) {
            let _ = write!(self.o, "{:.3} {:.3} ", self.x + p[0], self.y - p[1]);
        }
    }
}

impl OutlineSink for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put('M', &[x, y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put('L', &[x, y]);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.put('Q', &[a, b, x, y]);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.put('C', &[a, b, c, d, x, y]);
    }
    fn close(&mut self) {
        self.o.push('Z');
    }
}

struct Wire<'a>(&'a [u8]);

impl<'a> Wire<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn int(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn num(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.int()?)).filter(|v| v.is_finite() && v.abs() < 16384.0)
    }
    fn tint(&mut self, ink: &str) -> Option<String> {
        let c = self.take(4)?;
        Some(if c[..3] == [0, 0, 0] { ink.into() } else { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) })
    }
}

fn draw(src: &str, size: f32, ink: Color) -> Option<Pic> {
    let bytes = rune_kit::math::eval_wire_for_proof(src)?;
    let mut w = Wire(&bytes);
    if w.take(4)? != b"RM01" {
        return None;
    }
    let ink = format!("#{:02x}{:02x}{:02x}", (ink.r * 255.0).round() as u8, (ink.g * 255.0).round() as u8, (ink.b * 255.0).round() as u8);
    let em = size * DENSITY;
    let m = EDGE * DENSITY;
    let (bw, up, down) = (w.num()?, w.num()?, w.num()?);
    let (pw, ph) = ((bw * em + 2.0 * m).ceil(), ((up + down) * em + 2.0 * m).ceil());
    if !(1.0..=8192.0).contains(&pw) || !(1.0..=8192.0).contains(&ph) || pw * ph > 16e6 {
        return None;
    }
    let mut o = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {pw} {ph}">"#);
    let mut scratch = GlyphScratch::new();
    for _ in 0..w.int()?.min(4096) {
        let kind = w.byte()?;
        let (x, y) = (m + w.num()? * em, m + w.num()? * em);
        match kind {
            0 => {
                let scale = w.num()?;
                let c = char::from_u32(w.int()?)?;
                let fill = w.tint(&ink)?;
                let n = w.byte()? as usize;
                let font = std::str::from_utf8(w.take(n)?).ok()?;
                if c.is_whitespace() {
                    continue;
                }
                let (f, g) = glyph(font, c)?;
                let _ = write!(o, r#"<path fill="{fill}" d=""#);
                f.1.outline_glyph_scaled(g, &[], scale * em / f.3, &mut scratch, &mut Pen { o: &mut o, x, y }).ok()?;
                o.push_str("\"/>");
            }
            1 => {
                let (lw, lh) = (w.num()? * em, (w.num()? * em).max(DENSITY));
                let fill = w.tint(&ink)?;
                let dash = if w.byte()? == 1 { format!(r#" stroke-dasharray="{} {}""#, 0.18 * em, 0.12 * em) } else { String::new() };
                let _ = write!(o, r#"<path stroke="{fill}" stroke-width="{lh}"{dash} d="M{x} {y}H{}"/>"#, x + lw);
            }
            2 => {
                let (rw, rh) = (w.num()? * em, w.num()? * em);
                let fill = w.tint(&ink)?;
                let _ = write!(o, r#"<rect x="{x}" y="{y}" width="{rw}" height="{rh}" fill="{fill}"/>"#);
            }
            3 => {
                let solid = w.byte()? == 1;
                let c = w.tint(&ink)?;
                let _ = if solid { write!(o, r#"<path fill="{c}" d=""#) } else { write!(o, r#"<path fill="none" stroke="{c}" stroke-width="{}" d=""#, 0.04 * em) };
                for _ in 0..w.int()?.min(16384) {
                    let (l, n) = *[('M', 2), ('L', 2), ('Q', 4), ('C', 6), ('Z', 0)].get(w.byte()? as usize)?;
                    o.push(l);
                    for i in 0..n {
                        let _ = write!(o, "{:.3} ", if i % 2 == 0 { x } else { y } + w.num()? * em);
                    }
                }
                o.push_str("\"/>");
            }
            _ => return None,
        }
    }
    o.push_str("</svg>");
    let (iw, ih, rgba) = rune_image::svg_rgba(o.as_bytes(), pw.max(ph) as u32).ok()?;
    let up = EDGE + up * size;
    Some(Pic { px: Pixels::from_rgba(iw, ih, rgba), w: pw / DENSITY, up, down: ph / DENSITY - up })
}

thread_local! {
    pub static ASKED: RefCell<Option<Sender<Job>>> = const { RefCell::new(None) };
}

pub fn print(src: &str, size: f32) -> Option<crate::bits::Pic> {
    let p = draw(src, 44.0, Color::srgb(0x121212))?;
    let (w, h, px) = p.px.to_rgba()?;
    let k = size / 44.0;
    Some(crate::bits::Pic { data: rune_image::encode_png_rgba8(w, h, &px).ok()?, kind: "png", w: p.w * k, h: (p.up + p.down) * k, down: p.down * k })
}
