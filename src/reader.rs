use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::UNIX_EPOCH;

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::{BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image as PdfImage, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page as PdfPage;
use hayro::kurbo::{Affine, BezPath, Point, Rect};
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use rune::{Cursor, Drag, El, Image, Phase, ScrollPos, ScrollSource, ScrollSpec, SurfaceFit, Tx, col, el, row, text};

use crate::lang::{tr, trf};
use crate::app::App;
use crate::block::{icon_btn, is_image};
use crate::theme::{SMALL, SMALL_M};
use crate::ui::button;

pub const TALL: f32 = 520.0;
const GAP: f32 = 8.0;
const KEPT: usize = 6;

#[derive(Default, Clone)]
pub struct Text {
    pub s: String,
    boxes: Vec<(usize, [f32; 4])>,
}

impl Text {
    fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        let far = |r: &[f32; 4]| (r[1] - y).max(y - r[3]).max(0.0) * 8.0 + (r[0] - x).max(x - r[2]).max(0.0);
        (0..self.boxes.len()).min_by(|a, b| far(&self.boxes[*a].1).total_cmp(&far(&self.boxes[*b].1)))
    }

    pub fn lines(&self, a: usize, b: usize) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        for (_, r) in &self.boxes[a.min(b)..=a.max(b).min(self.boxes.len().saturating_sub(1))] {
            match out.last_mut().filter(|l| (l[1] - r[1]).abs() < (r[3] - r[1]) / 2.0) {
                Some(l) => *l = [l[0].min(r[0]), l[1].min(r[1]), l[2].max(r[2]), l[3].max(r[3])],
                None => out.push(*r),
            }
        }
        out
    }
}

#[derive(Default)]
struct Letters {
    text: Text,
    last: Option<[f32; 4]>,
}

impl Letters {
    fn push(&mut self, s: &str, r: [f32; 4]) {
        if let Some(l) = self.last {
            let size = r[3] - r[1];
            if (l[1] - r[1]).abs() > size / 2.0 {
                self.text.s.push('\n');
            } else if r[0] - l[2] > size * 0.18 && !self.text.s.ends_with(' ') && !s.starts_with(' ') {
                self.text.s.push(' ');
            } else if let Some((_, b)) = self.text.boxes.last_mut().filter(|_| r[0] > l[0]) {
                b[2] = b[2].max(r[0]).min(b[0] + size);
            }
        }
        self.text.boxes.push((self.text.s.len(), r));
        self.text.s.push_str(s);
        self.last = Some(r);
    }
}

impl<'a> Device<'a> for Letters {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: PdfImage<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let Some(s) = g.as_unicode() else { continue };
            let s = match s {
                hayro::hayro_interpret::hayro_cmap::BfString::Char(c) => c.to_string(),
                hayro::hayro_interpret::hayro_cmap::BfString::String(s) => s,
            };
            let m = props.transform * g.transform();
            let wide = f64::from(match &**g {
                Glyph::Type3(t) => t.advance_width(),
                Glyph::Outline(o) => o.advance_width(),
            }.unwrap_or(500.0));
            let r = Rect::from_points(m * Point::new(0.0, -220.0), m * Point::new(wide, 780.0));
            self.push(&s, [r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32]);
        }
    }
}

pub fn letters<'a>(page: &PdfPage<'a>, cache: &InterpreterCache<'a>) -> Text {
    let (w, h) = page.render_dimensions();
    let mut context = Context::new(page.initial_transform(true).to_kurbo(), Rect::new(0.0, 0.0, w.into(), h.into()), cache, page.xref(), InterpreterSettings::default());
    let mut out = Letters::default();
    interpret_page(page, &mut context, &mut out);
    out.text
}

pub fn load(path: &Path) -> Result<Pdf, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Pdf::new(bytes).map_err(|_| tr("This PDF cannot be read. It may be damaged or locked").to_string())
}

pub type PdfText = Vec<(Arc<str>, Arc<Vec<String>>)>;
type Stamp = (u64, u64);

pub fn page_texts(path: &Path) -> Vec<String> {
    let Ok(pdf) = load(path) else { return Vec::new() };
    let cache = InterpreterCache::new();
    pdf.pages().iter().map(|p| letters(p, &cache).s).collect()
}

fn has_text(f: &str) -> bool {
    f.to_ascii_lowercase().ends_with(".pdf") || (is_image(f) && !f.to_ascii_lowercase().ends_with(".svg"))
}

fn image_text(path: &Path) -> Option<Vec<String>> {
    let out = std::process::Command::new("tesseract").arg(path).arg("stdout").env("OMP_THREAD_LIMIT", "1").output().ok()?;
    out.status.success().then(|| vec![String::from_utf8_lossy(&out.stdout).trim().to_string()])
}

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64, m.len()))
}

fn texts(path: &Path, cache: &Path, stamp: Stamp) -> Arc<Vec<String>> {
    let file = cache.join(format!("{:x}.json", crate::vault::hash(&path.to_string_lossy())));
    if let Some(old) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<(Stamp, Vec<String>)>(&b).ok()).filter(|o| o.0 == stamp) {
        return Arc::new(old.1);
    }
    let pages = if is_image(&path.to_string_lossy()) { image_text(path) } else { Some(page_texts(path)) };
    let Some(pages) = pages else { return Arc::default() };
    if std::fs::create_dir_all(cache).is_ok()
        && let Ok(b) = serde_json::to_vec(&(stamp, &pages))
        && let Err(e) = crate::vault::write_atomic(&file, &b, true)
    {
        eprintln!("mike: PDF text not cached: {e}");
    }
    Arc::new(pages)
}

pub fn hits(all: &PdfText, q: &str, max: usize) -> Vec<(Arc<str>, usize, String)> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let Some(first) = words.first() else { return Vec::new() };
    all.iter()
        .flat_map(|(f, pages)| pages.iter().enumerate().map(move |(i, t)| (f, i, t)))
        .filter_map(|(f, i, t)| {
            let low = t.to_lowercase();
            if !words.iter().all(|w| low.contains(w)) {
                return None;
            }
            let line = low.lines().position(|l| l.contains(first)).and_then(|n| t.lines().nth(n)).unwrap_or("");
            Some((f.clone(), i + 1, line.trim().to_string()))
        })
        .take(max)
        .collect()
}

enum Req {
    Open(String, PathBuf),
    Page(String, PathBuf, usize, f32),
}

struct Sheet {
    size: (f32, f32),
    map: Affine,
}

struct Shown {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    text: Text,
}

struct Page {
    size: (f32, f32),
    map: Affine,
    img: Option<Image>,
    text: Text,
    asked: bool,
}

#[derive(Default)]
struct Doc {
    pages: Vec<Page>,
    error: Option<String>,
    at: usize,
    recent: Vec<usize>,
    marks: Vec<(usize, [f64; 4])>,
}

#[derive(Default)]
pub struct Reader {
    docs: RefCell<HashMap<String, Doc>>,
    worker: RefCell<Option<Sender<Req>>>,
    sel: Option<(String, usize, usize, usize)>,
    jumps: RefCell<Vec<(String, String, usize)>>,
    indexer: Option<Sender<(PathBuf, Vec<Arc<str>>)>>,
    pub text: Arc<PdfText>,
}

impl Reader {
    pub fn clear(&mut self) {
        self.docs.borrow_mut().clear();
        self.jumps.borrow_mut().clear();
        self.sel = None;
    }

    pub fn jump(&self, file: &str, page: usize) {
        if is_image(file) {
            return;
        }
        self.jumps.borrow_mut().push((view_key(0, file), file.to_string(), page));
    }

    fn send(&self, a: &App, req: Req) {
        let mut w = self.worker.borrow_mut();
        if w.is_none() {
            *w = a.me.clone().map(|me| {
                let (tx, rx) = channel::<Req>();
                std::thread::spawn(move || {
                    let mut open: Vec<(PathBuf, Pdf)> = Vec::new();
                    for req in rx {
                        let (file, path, page) = match req {
                            Req::Open(f, p) => (f, p, None),
                            Req::Page(f, p, i, s) => (f, p, Some((i, s))),
                        };
                        if page.is_none() {
                            open.retain(|o| o.0 != path);
                        }
                        if !open.iter().any(|o| o.0 == path) {
                            match load(&path) {
                                Ok(pdf) => open.insert(0, (path.clone(), pdf)),
                                Err(why) => {
                                    me.update(move |a, _| a.reader.failed(&file, why));
                                    continue;
                                }
                            }
                            open.truncate(2);
                        }
                        let Some((_, pdf)) = open.iter().find(|o| o.0 == path) else { continue };
                        match page {
                            None => {
                                let sheets: Vec<Sheet> = pdf.pages().iter().map(|p| Sheet { size: p.render_dimensions(), map: p.initial_transform(true).to_kurbo() }).collect();
                                me.update(move |a, tx| a.pdf_opened(&file, sheets, tx));
                            }
                            Some((i, scale)) => {
                                let Some(p) = pdf.pages().get(i) else { continue };
                                let settings = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
                                let map = hayro::render(p, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &settings);
                                let shown = Shown { w: map.width().into(), h: map.height().into(), rgba: map.data_as_u8_slice().to_vec(), text: letters(p, &InterpreterCache::new()) };
                                me.update(move |a, _| a.pdf_page(&file, i, shown));
                            }
                        }
                    }
                });
                tx
            });
        }
        if let Some(w) = w.as_ref() {
            let _ = w.send(req);
        }
    }

    fn failed(&self, file: &str, why: String) {
        if let Some(d) = self.docs.borrow_mut().get_mut(file) {
            d.error = Some(why);
        }
    }
}

fn view_key(id: u64, file: &str) -> String {
    format!("pdf:{id}:{file}")
}

fn offset(pages: &[Page], n: usize, wide: f32) -> f32 {
    pages.iter().take(n).map(|p| height(p.size, wide) + GAP).sum()
}

fn height(size: (f32, f32), wide: f32) -> f32 {
    (wide * size.1 / size.0.max(1.0)).round()
}

pub fn marks_in(text: &str, name: &str) -> Vec<(usize, [f64; 4])> {
    text.match_indices("&rect=")
        .filter_map(|(i, m)| {
            let link = &text[text[..i].rfind("[[")? + 2..i];
            let (file, rest) = link.split_once("#page=")?;
            if file.rsplit('/').next() != Some(name) {
                return None;
            }
            let v: Vec<f64> = text[i + m.len()..].split([']', '|', '&']).next()?.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            Some((rest.parse::<usize>().ok()?.checked_sub(1)?, v.try_into().ok()?))
        })
        .collect()
}

pub fn link(file: &str, page: usize, map: Affine, lines: &[[f32; 4]]) -> String {
    let all = lines.iter().map(|l| Rect::new(l[0].into(), l[1].into(), l[2].into(), l[3].into())).reduce(|a, b| a.union(b)).unwrap_or_default();
    let r = map.inverse().transform_rect_bbox(all);
    let name = file.rsplit('/').next().unwrap_or(file);
    let n = page + 1;
    format!("[[{name}#page={n}&rect={:.0},{:.0},{:.0},{:.0}|{name}, page {n}]]", r.x0, r.y0, r.x1, r.y1)
}

impl App {
    pub fn pdf_index(&mut self) {
        let Some(root) = self.root.clone() else { return };
        let mut files: Vec<Arc<str>> = self.ix.files.iter().filter(|f| has_text(f)).cloned().collect();
        files.sort_by_key(|f| is_image(f));
        if self.reader.indexer.is_none() {
            self.reader.indexer = self.me.clone().map(|me| {
                let (tx, rx) = channel::<(PathBuf, Vec<Arc<str>>)>();
                std::thread::spawn(move || {
                    let cache = crate::vault::data_dir().join("pdftext");
                    let mut known: HashMap<PathBuf, (Stamp, Arc<Vec<String>>)> = HashMap::new();
                    for mut job in rx.iter() {
                        while let Ok(newer) = rx.try_recv() {
                            job = newer;
                        }
                        let (root, files) = job;
                        let mut all = PdfText::new();
                        for f in files {
                            if is_image(&f) && !all.is_empty() && all.last().is_some_and(|x| !is_image(&x.0)) {
                                let ready = all.clone();
                                me.update(move |a, _| a.reader.text = Arc::new(ready));
                            }
                            let path = root.join(&*f);
                            let Some(now) = stamp(&path) else { continue };
                            let t = known.get(&path).filter(|k| k.0 == now).map_or_else(|| texts(&path, &cache, now), |k| k.1.clone());
                            all.push((f, t.clone()));
                            known.insert(path, (now, t));
                        }
                        me.update(move |a, _| a.reader.text = Arc::new(all));
                    }
                });
                tx
            });
        }
        if let Some(i) = &self.reader.indexer {
            let _ = i.send((root, files));
        }
    }

    fn pdf_marks(&self, file: &str) -> Vec<(usize, [f64; 4])> {
        let name = file.rsplit('/').next().unwrap_or(file);
        self.ix.notes.iter().filter(|n| n.text.contains("&rect=")).flat_map(|n| marks_in(&n.text, name)).collect()
    }

    pub fn pdf_reindexed(&mut self) {
        let files: Vec<String> = self.reader.docs.borrow().keys().cloned().collect();
        for f in files {
            let marks = self.pdf_marks(&f);
            if let Some(d) = self.reader.docs.borrow_mut().get_mut(&f) {
                d.marks = marks;
            }
        }
    }

    fn pdf_opened(&mut self, file: &str, sheets: Vec<Sheet>, tx: &mut Tx) {
        let wide = self.pdf_width();
        let marks = self.pdf_marks(file);
        let mut docs = self.reader.docs.borrow_mut();
        let Some(d) = docs.get_mut(file) else { return };
        d.pages = sheets.into_iter().map(|s| Page { size: s.size, map: s.map, img: None, text: Text::default(), asked: false }).collect();
        d.marks = marks;
        let mut first = 0;
        for (key, _, page) in self.reader.jumps.borrow().iter().filter(|j| j.1 == file) {
            first = page.saturating_sub(1).min(d.pages.len().saturating_sub(1));
            tx.scroll_to_instant(key.clone(), 0.0, offset(&d.pages, first, wide));
        }
        d.at = first;
        drop(docs);
        self.pdf_want(file, first);
    }

    fn pdf_page(&mut self, file: &str, i: usize, shown: Shown) {
        let Some(images) = &self.images else { return };
        let mut docs = self.reader.docs.borrow_mut();
        let Some(d) = docs.get_mut(file) else { return };
        let Some(p) = d.pages.get_mut(i) else { return };
        p.img = Some(images.rgba(shown.w, shown.h, shown.rgba));
        p.text = shown.text;
        d.recent.retain(|x| *x != i);
        d.recent.insert(0, i);
        for old in d.recent.split_off(d.recent.len().min(KEPT)) {
            d.pages[old].img = None;
            d.pages[old].asked = false;
        }
    }

    fn pdf_want(&self, file: &str, first: usize) {
        let Some(root) = &self.root else { return };
        let wide = self.pdf_width();
        let mut docs = self.reader.docs.borrow_mut();
        let Some(d) = docs.get_mut(file) else { return };
        let mut seen = 0.0;
        for i in first..d.pages.len().min(first + KEPT - 1) {
            let p = &mut d.pages[i];
            if !p.asked {
                p.asked = true;
                self.reader.send(self, Req::Page(file.to_string(), root.join(file), i, wide * 1.6 / p.size.0.max(1.0)));
            }
            seen += height(p.size, wide);
            if seen > self.tall.get() {
                break;
            }
        }
    }

    fn pdf_width(&self) -> f32 {
        if self.narrow.get() { 320.0 } else { (self.set.width - 34.0).min(666.0) }
    }

    fn pdf_scrolled(&mut self, file: &str, y: f32) {
        let wide = self.pdf_width();
        let first = {
            let mut docs = self.reader.docs.borrow_mut();
            let Some(d) = docs.get_mut(file) else { return };
            let mut top = 0.0;
            let first = d.pages.iter().position(|p| {
                top += height(p.size, wide) + GAP;
                top > y + 1.0
            });
            d.at = first.unwrap_or(0);
            d.at
        };
        self.pdf_want(file, first);
    }

    fn pdf_drag(&mut self, file: &str, page: usize, d: &Drag) {
        let wide = self.pdf_width();
        let docs = self.reader.docs.borrow();
        let Some(p) = docs.get(file).and_then(|x| x.pages.get(page)) else { return };
        let k = p.size.0 / wide;
        let Some(at) = p.text.nearest(d.x * k, d.y * k) else { return };
        let from = match &self.reader.sel {
            Some(s) if d.phase != Phase::Down && s.0 == file && s.1 == page => s.2,
            _ => at,
        };
        let click = d.phase == Phase::Up && from == at;
        drop(docs);
        self.reader.sel = (!click).then(|| (file.to_string(), page, from, at));
    }

    fn pdf_copy(&mut self, tx: &mut Tx) {
        let Some((file, page, a, b)) = self.reader.sel.clone() else { return };
        let docs = self.reader.docs.borrow();
        let Some(p) = docs.get(&file).and_then(|d| d.pages.get(page)) else { return };
        let out = link(&file, page, p.map, &p.text.lines(a, b));
        drop(docs);
        tx.copy(out);
        self.say(tr("Link to the highlight copied. Paste it into a note"), tx);
    }
}

pub fn view(a: &App, file: &str, id: u64, page: Option<usize>, tall: Option<f32>) -> El {
    let th = &a.th;
    let Some(root) = &a.root else { return el() };
    let key = view_key(id, file);
    let fresh = !a.reader.docs.borrow().contains_key(file);
    if fresh {
        a.reader.docs.borrow_mut().insert(file.to_string(), Doc::default());
        a.reader.send(a, Req::Open(file.to_string(), root.join(file)));
    }
    if let Some(n) = page
        && !a.reader.jumps.borrow().iter().any(|j| j.0 == key)
    {
        a.reader.jumps.borrow_mut().push((key.clone(), file.to_string(), n));
    }
    let docs = a.reader.docs.borrow();
    let Some(d) = docs.get(file) else { return el() };
    let wide = a.pdf_width();
    let name = file.rsplit('/').next().unwrap_or(file).to_string();
    let count = if d.pages.is_empty() { String::new() } else { trf("Page {} of {}", &[&(d.at + 1), &d.pages.len()]) };
    let mut head = row().w_full().h(44.0).px(12.0).gap(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(th.ic("file", 16.0)).child(text(name).font(SMALL_M).color(th.mut_).truncate().grow(1.0)).child(text(count).font(SMALL).color(th.faint));
    if a.reader.sel.as_ref().is_some_and(|s| s.0 == file) {
        head = head.child(button(a, &format!("hl:{key}"), tr("Copy link to highlight"), true).h(28.0).px(10.0).on_press(|s: &mut App, tx: &mut Tx| s.pdf_copy(tx)));
    }
    let f = file.to_string();
    head = head.child(icon_btn(a, "expand", tr("Open in its app"), &format!("pdfx:{key}")).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("open-file:{f}"), tx)));
    let mut pages = col().w_full().items_center().gap(GAP);
    for (i, p) in d.pages.iter().enumerate() {
        let k = wide / p.size.0.max(1.0);
        let h = height(p.size, wide);
        let mut sheet = el().key(format!("pg:{key}:{i}")).w(wide).h(h).shrink().fill(rune::Color::WHITE).cursor(Cursor::Text);
        if let Some(img) = &p.img {
            sheet = sheet.child(el().absolute(0.0, 0.0).w(wide).h(h).pixels_fit(img.pixels(), SurfaceFit::Fit));
        }
        let mark = |r: [f32; 4], c| el().absolute(r[0] * k, r[1] * k).w((r[2] - r[0]) * k).h((r[3] - r[1]) * k).fill(c);
        for (_, r) in d.marks.iter().filter(|m| m.0 == i) {
            let r = p.map.transform_rect_bbox(Rect::new(r[0], r[1], r[2], r[3]));
            sheet = sheet.child(mark([r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32], th.label("amber").1.alpha(0.3)));
        }
        if let Some(s) = a.reader.sel.as_ref().filter(|s| s.0 == file && s.1 == i) {
            for r in p.text.lines(s.2, s.3) {
                sheet = sheet.child(mark(r, th.label("blue").1.alpha(0.3)));
            }
        }
        let f = file.to_string();
        pages = pages.child(sheet.on_drag(move |s: &mut App, d: &mut Drag, _| s.pdf_drag(&f, i, d)));
    }
    if let Some(why) = &d.error {
        pages = pages.child(text(why.clone()).font(SMALL).color(th.mut_).pt(20.0));
    }
    let f = file.to_string();
    let body = col().key(key).w_full().padding(GAP).fill(th.sunk).scroll(ScrollSpec::default()).on_scroll_offset_state(move |s: &mut App, p: ScrollPos, _| {
        if p.source != ScrollSource::None {
            s.pdf_scrolled(&f, p.offset[1]);
        }
    }).child(pages);
    let body = match tall {
        Some(h) => body.h(h),
        None => body.grow(1.0).flex_basis(0.0).min_h(0.0),
    };
    let card = col().w_full().radius(12.0).border(1.0, th.line).clip_rounded(12.0).child(head).child(body);
    if tall.is_some() { card } else { card.grow(1.0).flex_basis(0.0).min_h(0.0) }
}

pub fn page_of(sub: &str) -> Option<usize> {
    sub.split('&').find_map(|p| p.strip_prefix("page=")).and_then(|p| p.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_on_the_page_that_holds_them_all() {
        let all: PdfText = vec![("a.pdf".into(), Arc::new(vec!["Old harbour\nThe Quartz lamp".into(), "quartz only".into()]))];
        assert_eq!(hits(&all, "quartz harbour", 9), [("a.pdf".into(), 1, "The Quartz lamp".into())]);
        assert_eq!(hits(&all, "QUARTZ", 9).iter().map(|h| (h.1, h.2.clone())).collect::<Vec<_>>(), [(1, "The Quartz lamp".into()), (2, "quartz only".into())]);
        assert!(hits(&all, "lantern", 9).is_empty());
    }

    #[test]
    fn a_highlight_link_is_read_back_as_the_same_place() {
        let map = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 800.0]);
        let out = link("Docs/a b.pdf", 2, map, &[[10.0, 100.0, 90.0, 112.0], [10.0, 114.0, 50.0, 126.0]]);
        assert_eq!(out, "[[a b.pdf#page=3&rect=10,674,90,700|a b.pdf, page 3]]");
        assert_eq!(marks_in(&format!("see {out} and [[c.pdf#page=1&rect=1,2,3,4]]"), "a b.pdf"), [(2, [10.0, 674.0, 90.0, 700.0])]);
    }
}
