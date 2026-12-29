use std::fmt::Write;
use std::rc::Rc;

use rune::{Color, Cursor, El, Key, KeyEvent, LineCap, Shape, SurfaceFit, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::{Value, json};

use crate::lang::{tr, trf};
use crate::app::{App, Menu, View, chord, mi};
use crate::block::{self, Src, blocks, note_icon};
use crate::note::{Hit, join, stem};
use crate::theme::{SMALL, SMALL_M, Theme, UI, Wt, ts, vivid_id};
use crate::vault::{Cmd, hash, now};

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Pick,
    Rect,
    Oval,
    Diamond,
    Arrow,
    Line,
    Pen,
    Text,
}

#[derive(Clone, Copy, PartialEq)]
enum Hold {
    None,
    Pan,
    Move,
    Size(usize),
    New(usize),
    Link(usize, usize),
}

pub struct Pad {
    pub path: String,
    art: bool,
    locked: bool,
    doc: Value,
    pan: [f32; 2],
    zoom: f32,
    size: [f32; 2],
    fit: bool,
    sel: Vec<usize>,
    hold: Hold,
    last: [f32; 2],
    tool: Tool,
    pub edit: Option<(usize, TextEdit)>,
    past: Vec<Value>,
    next: Vec<Value>,
    mine: Vec<u64>,
    moved: bool,
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
pub const TINTS: [(&str, &str, &str, &str); 6] = [("Red", "1", "#e03131", "#ffc9c9"), ("Orange", "2", "#f08c00", "#ffec99"), ("Yellow", "3", "#e8b004", "#fff3bf"), ("Green", "4", "#2f9e44", "#b2f2bb"), ("Teal", "5", "#0c8599", "#99e9f2"), ("Violet", "6", "#6741d9", "#d0bfff")];

pub fn is_pad(p: &str) -> bool {
    p.ends_with(".canvas") || p.ends_with(".excalidraw") || p.ends_with(".excalidraw.md")
}

pub fn title(p: &str) -> &str {
    stem(p).trim_end_matches(".base").trim_end_matches(".canvas").trim_end_matches(".excalidraw")
}

fn f(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(0.0) as f32
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn unzip(t: &str) -> Option<String> {
    let v: Vec<u8> = t
        .bytes()
        .filter_map(|b| {
            Some(match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            })
        })
        .collect();
    let mut at = 0usize;
    let mut bits = |n: u32| -> Option<usize> {
        let mut o = 0;
        for i in 0..n {
            let b = *v.get(at / 6)? >> (5 - at % 6) & 1;
            o |= (b as usize) << i;
            at += 1;
        }
        Some(o)
    };
    let mut dict: Vec<Vec<u16>> = vec![Vec::new(); 3];
    let one = match bits(2)? {
        0 => bits(8)?,
        1 => bits(16)?,
        _ => return Some(String::new()),
    };
    let mut w = vec![one as u16];
    dict.push(w.clone());
    let mut out = w.clone();
    let (mut n, mut left) = (3u32, 4usize);
    loop {
        let mut c = bits(n)?;
        if c == 2 {
            return String::from_utf16(&out).ok();
        }
        if c < 2 {
            let x = bits(if c == 0 { 8 } else { 16 })?;
            dict.push(vec![x as u16]);
            c = dict.len() - 1;
            left -= 1;
            if left == 0 {
                left = 1 << n;
                n += 1;
            }
        }
        let e = if c < dict.len() {
            dict[c].clone()
        } else if c == dict.len() {
            let mut e = w.clone();
            e.push(w[0]);
            e
        } else {
            return None;
        };
        out.extend(&e);
        w.push(e[0]);
        dict.push(w);
        left -= 1;
        w = e;
        if left == 0 {
            left = 1 << n;
            n += 1;
        }
        if out.len() > 40_000_000 {
            return None;
        }
    }
}

fn read(p: &str, t: &str) -> Option<Value> {
    let key = if p.ends_with(".canvas") { "nodes" } else { "elements" };
    let mut v: Value = if p.ends_with(".md") {
        if let Some((_, b)) = t.split_once("```compressed-json") {
            serde_json::from_str(&unzip(b.split("```").next()?)?).ok()?
        } else {
            serde_json::from_str(t.split_once("```json")?.1.split("```").next()?).ok()?
        }
    } else if t.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(t).ok()?
    };
    let o = v.as_object_mut()?;
    if !o.entry(key).or_insert_with(|| json!([])).is_array() {
        return None;
    }
    if key == "nodes" && !o.entry("edges").or_insert_with(|| json!([])).is_array() {
        return None;
    }
    Some(v)
}

fn load(a: &App, p: &str) -> Option<String> {
    if p.ends_with(".md") {
        return a.ix.get(p).map(|n| n.text.to_string());
    }
    std::fs::read_to_string(a.root.as_ref()?.join(p)).ok()
}

pub fn show(a: &mut App, p: &str) {
    if a.pad.as_ref().is_some_and(|x| x.path == p) {
        return;
    }
    done(a);
    let Some(t) = load(a, p) else {
        a.pad = None;
        return;
    };
    a.pad = read(p, &t).map(|doc| Pad { path: p.into(), art: !p.ends_with(".canvas"), locked: p.ends_with(".md"), doc, pan: [0.0; 2], zoom: 1.0, size: [0.0; 2], fit: true, sel: vec![], hold: Hold::None, last: [0.0; 2], tool: Tool::Pick, edit: None, past: vec![], next: vec![], mine: vec![hash(&t)], moved: false });
}

pub fn refresh(a: &mut App) {
    let Some(p) = a.pad.as_ref().filter(|p| p.edit.is_none() && p.hold == Hold::None).map(|p| p.path.clone()) else { return };
    let Some(t) = load(a, &p) else { return };
    if a.pad.as_ref().is_some_and(|x| !x.mine.contains(&hash(&t))) {
        renew(a, &p, &t);
    }
}

pub fn renew(a: &mut App, p: &str, t: &str) {
    let h = hash(t);
    let Some(x) = a.pad.as_mut().filter(|x| x.path == p && x.edit.is_none() && x.hold == Hold::None) else { return };
    if x.mine.last() != Some(&h)
        && let Some(d) = read(p, t)
    {
        x.doc = d;
        x.sel.clear();
        x.past.clear();
        x.next.clear();
        x.mine = vec![h];
    }
}

fn save(a: &mut App) {
    let Some(x) = a.pad.as_mut().filter(|x| !x.locked) else { return };
    let mut doc = x.doc.clone();
    if let Some(v) = doc["nodes"].as_array_mut().filter(|_| !x.art) {
        for n in v {
            for k in ["x", "y", "width", "height"] {
                if n[k].is_f64() {
                    n[k] = json!(n[k].as_f64().unwrap_or(0.0).round() as i64);
                }
            }
        }
    }
    let t = serde_json::to_string_pretty(&doc).unwrap_or_default();
    x.mine.push(hash(&t));
    let c = Cmd::Bytes { path: x.path.clone(), bytes: t.into_bytes() };
    a.send(c);
}

pub fn done(a: &mut App) {
    let Some(x) = &mut a.pad else { return };
    let Some((i, e)) = x.edit.take() else { return };
    let t = e.text.to_string();
    if x.art && t.trim().is_empty() {
        if i < x.items().len() {
            x.list().remove(i);
        }
        x.sel.clear();
    } else if x.art {
        let v = &mut x.list()[i];
        let fs = f(v, "fontSize").max(1.0);
        let w = t.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f32 * fs * 0.56;
        let h = t.lines().count().max(1) as f32 * fs * 1.25;
        let host = s(v, "containerId").to_string();
        v["text"] = json!(t);
        v["originalText"] = json!(t);
        v["width"] = json!(w);
        v["height"] = json!(h);
        if let Some(b) = x.items().iter().find(|b| !host.is_empty() && s(b, "id") == host).map(bounds) {
            let v = &mut x.list()[i];
            v["x"] = json!(b[0] + (b[2] - w) / 2.0);
            v["y"] = json!(b[1] + (b[3] - h) / 2.0);
        }
    } else {
        let v = &mut x.list()[i];
        let k = if s(v, "type") == "group" { "label" } else { "text" };
        v[k] = json!(t);
    }
    save(a);
}

fn id() -> String {
    thread_local!(static N: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    let n = N.with(|n| n.replace(n.get() + 1));
    format!("{:016x}", hash(&format!("{}{n}", now())))
}

impl Pad {
    fn key(&self) -> &'static str {
        if self.art { "elements" } else { "nodes" }
    }

    fn items(&self) -> &[Value] {
        self.doc[self.key()].as_array().map_or(&[], Vec::as_slice)
    }

    fn list(&mut self) -> &mut Vec<Value> {
        let k = self.key();
        if !self.doc[k].is_array() {
            self.doc[k] = json!([]);
        }
        self.doc[k].as_array_mut().unwrap()
    }

    fn mark(&mut self) {
        self.past.push(self.doc.clone());
        if self.past.len() > 60 {
            self.past.remove(0);
        }
        self.next.clear();
    }

    fn world(&self, x: f32, y: f32) -> [f32; 2] {
        [(x - self.pan[0]) / self.zoom, (y - self.pan[1]) / self.zoom]
    }

    fn mid(&self) -> [f32; 2] {
        self.world(self.size[0] / 2.0, self.size[1] / 2.0)
    }

    fn hit(&self, p: [f32; 2]) -> Option<usize> {
        let v = self.items();
        let slack = 6.0 / self.zoom;
        let inside = |i: &usize| {
            let e = &v[*i];
            if e["isDeleted"].as_bool() == Some(true) {
                return false;
            }
            if let Some(q) = points(e) {
                return q.windows(2).any(|w| near(p, w[0], w[1]) < slack + f(e, "strokeWidth"));
            }
            let b = bounds(e);
            p[0] >= b[0] - slack && p[1] >= b[1] - slack && p[0] <= b[0] + b[2] + slack && p[1] <= b[1] + b[3] + slack
        };
        let group = |i: &usize| matches!(s(&v[*i], "type"), "group" | "frame");
        (0..v.len()).rev().find(|i| !group(i) && inside(i)).or_else(|| (0..v.len()).rev().find(|i| group(i) && inside(i)))
    }

    fn zoom_at(&mut self, x: f32, y: f32, by: f32) {
        let z = (self.zoom * by).clamp(0.08, 6.0);
        let k = z / self.zoom;
        self.pan = [x - (x - self.pan[0]) * k, y - (y - self.pan[1]) * k];
        self.zoom = z;
    }

    fn fit_all(&mut self) {
        let Some(b) = extent(self.items()) else {
            self.zoom = 1.0;
            self.pan = [self.size[0] / 2.0, self.size[1] / 2.0];
            return;
        };
        let z = ((self.size[0] - 96.0) / b[2].max(1.0)).min((self.size[1] - 150.0) / b[3].max(1.0)).clamp(0.08, 1.2);
        self.zoom = z;
        self.pan = [(self.size[0] - b[2] * z) / 2.0 - b[0] * z, (self.size[1] - 40.0 - b[3] * z) / 2.0 - b[1] * z];
    }

    fn shift(&mut self, dx: f32, dy: f32) {
        let mut all = self.sel.clone();
        let v = self.items();
        for i in &self.sel {
            let e = &v[*i];
            let my = s(e, "id");
            if s(e, "type") == "group" {
                let b = bounds(e);
                all.extend((0..v.len()).filter(|j| {
                    let c = bounds(&v[*j]);
                    c[0] >= b[0] && c[1] >= b[1] && c[0] + c[2] <= b[0] + b[2] && c[1] + c[3] <= b[1] + b[3]
                }));
            }
            all.extend((0..v.len()).filter(|j| !my.is_empty() && s(&v[*j], "containerId") == my));
        }
        all.sort_unstable();
        all.dedup();
        let ids: Vec<String> = all.iter().map(|i| s(&v[*i], "id").to_string()).collect();
        let art = self.art;
        for (i, e) in self.list().iter_mut().enumerate() {
            if all.contains(&i) {
                e["x"] = json!(f(e, "x") + dx);
                e["y"] = json!(f(e, "y") + dy);
                continue;
            }
            if !art {
                continue;
            }
            let on = |k: &str| ids.iter().any(|x| x == s(&e[k], "elementId"));
            let (a, z) = (on("startBinding"), on("endBinding"));
            if !a && !z {
                continue;
            }
            if a {
                e["x"] = json!(f(e, "x") + dx);
                e["y"] = json!(f(e, "y") + dy);
            }
            if let Some(p) = e["points"].as_array_mut().filter(|p| p.len() > 1) {
                let n = p.len() - 1;
                for (j, q) in p.iter_mut().enumerate().skip(1) {
                    let k = (if j == n && z { 1.0 } else { 0.0 }) - (if a { 1.0 } else { 0.0 });
                    *q = json!([q[0].as_f64().unwrap_or(0.0) as f32 + dx * k, q[1].as_f64().unwrap_or(0.0) as f32 + dy * k]);
                }
            }
        }
    }

    fn remove(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        self.mark();
        let gone: Vec<String> = self.sel.iter().map(|i| s(&self.items()[*i], "id").to_string()).collect();
        let is = |v: &Value, k: &str| gone.iter().any(|g| !g.is_empty() && g == s(v, k));
        self.list().retain(|v| !is(v, "id") && !is(v, "containerId"));
        if let Some(e) = self.doc["edges"].as_array_mut() {
            e.retain(|v| !is(v, "fromNode") && !is(v, "toNode"));
        }
        self.sel.clear();
    }

    fn add(&mut self, mut v: Value) -> usize {
        v["id"] = json!(id());
        self.list().push(v);
        self.items().len() - 1
    }
}

fn near(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (a[0] + dx * t - p[0]).hypot(a[1] + dy * t - p[1])
}

fn points(v: &Value) -> Option<Vec<[f32; 2]>> {
    let (x, y) = (f(v, "x"), f(v, "y"));
    Some(v["points"].as_array()?.iter().map(|p| [x + p[0].as_f64().unwrap_or(0.0) as f32, y + p[1].as_f64().unwrap_or(0.0) as f32]).collect())
}

fn bounds(v: &Value) -> [f32; 4] {
    if let Some(p) = points(v).filter(|p| !p.is_empty()) {
        let (mut a, mut b) = (p[0], p[0]);
        for q in p {
            a = [a[0].min(q[0]), a[1].min(q[1])];
            b = [b[0].max(q[0]), b[1].max(q[1])];
        }
        return [a[0], a[1], b[0] - a[0], b[1] - a[1]];
    }
    [f(v, "x"), f(v, "y"), f(v, "width"), f(v, "height")]
}

fn extent(v: &[Value]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    for e in v.iter().filter(|e| e["isDeleted"].as_bool() != Some(true)) {
        let r = bounds(e);
        b = Some(b.map_or([r[0], r[1], r[0] + r[2], r[1] + r[3]], |b| [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[0] + r[2]), b[3].max(r[1] + r[3])]));
    }
    b.map(|b| [b[0], b[1], b[2] - b[0], b[3] - b[1]])
}

fn hex(t: &str) -> Option<u32> {
    let h = t.strip_prefix('#')?;
    match h.len() {
        3 => u32::from_str_radix(&h.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
        6 | 8 => u32::from_str_radix(h.get(..6)?, 16).ok(),
        _ => None,
    }
}

fn ink(th: &Theme, t: &str, back: bool) -> Option<Color> {
    let v = hex(t)?;
    let light = ((v >> 16) * 3 + (v >> 8 & 255) * 6 + (v & 255)) / 10;
    let c = Color::srgb(v);
    Some(if back {
        if th.dark { c.mix(th.panel, 0.66) } else { c }
    } else if light < 60 {
        th.text
    } else if th.dark && light < 130 {
        c.mix(th.text, 0.35)
    } else {
        c
    })
}

fn tint(th: &Theme, v: &Value) -> Option<(Color, Color)> {
    let t = s(v, "color");
    let n = match t {
        "1" => "red",
        "2" => "orange",
        "3" => "amber",
        "4" => "green",
        "5" => "teal",
        "6" => "violet",
        _ => return hex(t).map(|h| (Color::srgb(h), Color::srgb(h).mix(th.panel, 0.86))),
    };
    Some((th.vivid(vivid_id(n)), th.label(n).0))
}

fn outline(v: &Value, to: &dyn Fn([f32; 2]) -> [f32; 2]) -> (String, Vec<[f32; 2]>) {
    let b = [f(v, "x"), f(v, "y"), f(v, "width"), f(v, "height")];
    let (cx, cy) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    let (si, co) = f(v, "angle").sin_cos();
    let at = |x: f32, y: f32| to([cx + (x - cx) * co - (y - cy) * si, cy + (x - cx) * si + (y - cy) * co]);
    let (l, t, r, d) = (b[0], b[1], b[0] + b[2], b[1] + b[3]);
    let mut o = String::new();
    let p = |x: f32, y: f32| {
        let q = at(x, y);
        format!("{:.2} {:.2}", q[0], q[1])
    };
    let round = !v["roundness"].is_null();
    match s(v, "type") {
        "ellipse" => {
            let (rx, ry) = (b[2] / 2.0, b[3] / 2.0);
            let (kx, ky) = (rx * 0.5523, ry * 0.5523);
            let _ = write!(o, "M{}C{} {} {}C{} {} {}C{} {} {}C{} {} {}Z", p(cx, t), p(cx + kx, t), p(r, cy - ky), p(r, cy), p(r, cy + ky), p(cx + kx, d), p(cx, d), p(cx - kx, d), p(l, cy + ky), p(l, cy), p(l, cy - ky), p(cx - kx, t), p(cx, t));
            (o, vec![])
        }
        "line" | "arrow" | "freedraw" | "draw" => {
            let q: Vec<[f32; 2]> = points(v).unwrap_or_default().into_iter().map(|q| at(q[0], q[1])).collect();
            for (i, x) in q.iter().enumerate() {
                if i == 0 {
                    let _ = write!(o, "M{:.2} {:.2}", x[0], x[1]);
                } else if round && q.len() > 2 {
                    let g = |j: isize| q[(i as isize + j).clamp(0, q.len() as isize - 1) as usize];
                    let (a, b, c, d) = (g(-2), g(-1), g(0), g(1));
                    let _ = write!(o, "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", b[0] + (c[0] - a[0]) / 6.0, b[1] + (c[1] - a[1]) / 6.0, c[0] - (d[0] - b[0]) / 6.0, c[1] - (d[1] - b[1]) / 6.0, c[0], c[1]);
                } else {
                    let _ = write!(o, "L{:.2} {:.2}", x[0], x[1]);
                }
            }
            (o, q)
        }
        "diamond" => {
            let _ = write!(o, "M{}L{}L{}L{}Z", p(cx, t), p(r, cy), p(cx, d), p(l, cy));
            (o, vec![])
        }
        _ => {
            let k = if round { (b[2].abs().min(b[3].abs()) * 0.25).min(32.0) } else { 0.0 };
            let _ = write!(o, "M{}L{}Q{} {}L{}Q{} {}L{}Q{} {}L{}Q{} {}Z", p(l + k, t), p(r - k, t), p(r, t), p(r, t + k), p(r, d - k), p(r, d), p(r - k, d), p(l + k, d), p(l, d), p(l, d - k), p(l, t + k), p(l, t), p(l + k, t));
            (o, vec![])
        }
    }
}

fn head(sh: Shape, a: [f32; 2], b: [f32; 2], size: f32, w: f32, c: Color) -> Shape {
    let n = (b[0] - a[0]).atan2(b[1] - a[1]);
    let p = |d: f32| [b[0] - (n + d).sin() * size, b[1] - (n + d).cos() * size];
    sh.stroke(vec![p(0.45), b, p(-0.45)], w, c)
}

fn port(b: [f32; 4], side: &str) -> ([f32; 2], [f32; 2]) {
    let (cx, cy) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    match side {
        "top" => ([cx, b[1]], [0.0, -1.0]),
        "bottom" => ([cx, b[1] + b[3]], [0.0, 1.0]),
        "left" => ([b[0], cy], [-1.0, 0.0]),
        _ => ([b[0] + b[2], cy], [1.0, 0.0]),
    }
}

fn facing(a: [f32; 4], b: [f32; 4]) -> &'static str {
    let (dx, dy) = (b[0] + b[2] / 2.0 - a[0] - a[2] / 2.0, b[1] + b[3] / 2.0 - a[1] - a[3] / 2.0);
    if dx.abs() * a[3] > dy.abs() * a[2] {
        if dx > 0.0 { "right" } else { "left" }
    } else if dy > 0.0 {
        "bottom"
    } else {
        "top"
    }
}

fn wire(mut sh: Shape, a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2]), z: f32, c: Color, tip: bool) -> Shape {
    let d = ((a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) * 0.4).clamp(20.0 * z, 160.0 * z);
    let (p, q) = ([a.0[0] + a.1[0] * d, a.0[1] + a.1[1] * d], [b.0[0] + b.1[0] * d, b.0[1] + b.1[1] * d]);
    let w = (2.0 * z).clamp(1.0, 3.0);
    sh = sh.stroke_svg(&format!("M{} {}C{} {} {} {} {} {}", a.0[0], a.0[1], p[0], p[1], q[0], q[1], b.0[0], b.0[1]), w, LineCap::Round, c);
    if tip { head(sh, [b.0[0] + b.1[0] * 10.0, b.0[1] + b.1[1] * 10.0], b.0, 11.0 * z.clamp(0.5, 1.4), w, c) } else { sh }
}

fn layer(a: &App, path: &str, doc: &Value, art: bool, pan: [f32; 2], z: f32, size: [f32; 2], live: Option<&Pad>) -> Vec<El> {
    let th = &a.th;
    let to = |p: [f32; 2]| [p[0] * z + pan[0], p[1] * z + pan[1]];
    let seen = |r: [f32; 4]| r[0] < size[0] && r[1] < size[1] && r[0] + r[2] > 0.0 && r[1] + r[3] > 0.0;
    let place = |b: [f32; 4]| {
        let p = to([b[0], b[1]]);
        [p[0], p[1], b[2] * z, b[3] * z]
    };
    let editing = |i: usize| live.and_then(|l| l.edit.as_ref()).filter(|e| e.0 == i).map(|e| &e.1);
    let mut out: Vec<El> = Vec::new();
    let mut tops: Vec<El> = Vec::new();
    let none = Vec::new();
    let v = doc[if art { "elements" } else { "nodes" }].as_array().unwrap_or(&none);
    let mut sh = Shape::new();
    if art {
        for (i, e) in v.iter().enumerate().filter(|e| e.1["isDeleted"].as_bool() != Some(true)) {
            let b = place(bounds(e));
            if !seen([b[0] - 20.0, b[1] - 20.0, b[2] + 40.0, b[3] + 40.0]) {
                continue;
            }
            let op = e["opacity"].as_f64().unwrap_or(100.0) as f32 / 100.0;
            let line = ink(th, s(e, "strokeColor"), false).unwrap_or(th.text).alpha(op);
            if s(e, "type") == "text" {
                let fs = f(e, "fontSize").max(4.0) * z;
                let st = ts(fs, fs * e["lineHeight"].as_f64().unwrap_or(1.25) as f32, 400.0).family(a.note_family());
                let c = match editing(i) {
                    Some(x) => text_input(x, st).key("padedit").on_input_key(|s: &mut App, ev, _| { let go = ev.key == Key::Escape; if go { done(s) } go }).label(tr("Text")).return_inserts_newline(true).color(line).absolute(b[0], b[1]).w(b[2].max(220.0)).on_edit_opt(|s: &mut App| s.pad.as_mut().and_then(|p| p.edit.as_mut()).map(|e| &mut e.1)),
                    None => {
                        let t = text(s(e, "text").to_string()).font(st).color(line);
                        let t = if s(e, "textAlign") == "center" { t.align(rune::Align::Center).w(b[2] + fs) } else { t.w(b[2] + fs * 4.0) };
                        let t = t.absolute(b[0] - if s(e, "textAlign") == "center" { fs / 2.0 } else { 0.0 }, b[1]).inert();
                        if f(e, "angle") == 0.0 { t } else { t.rotate(f(e, "angle")) }
                    }
                };
                tops.push(c);
                continue;
            }
            let w = (f(e, "strokeWidth").max(0.5) * z).max(0.6);
            let (d, q) = outline(e, &to);
            if s(e, "type") == "image" {
                sh = sh.fill_svg(&d, th.sunk);
                tops.push(el().absolute(b[0], b[1]).size(b[2], b[3]).center().inert().child(th.ic("image", 24.0)));
                continue;
            }
            let shut = q.is_empty() || (q.len() > 2 && (q[0][0] - q[q.len() - 1][0]).hypot(q[0][1] - q[q.len() - 1][1]) < 8.0 * z);
            if let Some(c) = ink(th, s(e, "backgroundColor"), true).filter(|_| shut) {
                sh = sh.fill_svg(&d, c.alpha(op));
            }
            sh = sh.stroke_svg(&d, if s(e, "type") == "freedraw" { w * 1.6 } else { w }, LineCap::Round, line);
            if let [.., x, y] = q[..] {
                if !e["endArrowhead"].is_null() {
                    sh = head(sh, x, y, (14.0 * z).max(5.0), w, line);
                }
                if !e["startArrowhead"].is_null() {
                    sh = head(sh, q[1], q[0], (14.0 * z).max(5.0), w, line);
                }
            }
        }
        out.push(rune::canvas(sh).absolute(0.0, 0.0).w_full().h_full().inert());
        out.extend(tops);
    } else {
        let find = |id: &str| v.iter().find(|n| s(n, "id") == id).map(|n| place(bounds(n)));
        for e in doc["edges"].as_array().unwrap_or(&none) {
            let (Some(p), Some(q)) = (find(s(e, "fromNode")), find(s(e, "toNode"))) else { continue };
            let side = |k: &str, a, b| if s(e, k).is_empty() { facing(a, b).to_string() } else { s(e, k).to_string() };
            let (m, n) = (port(p, &side("fromSide", p, q)), port(q, &side("toSide", q, p)));
            sh = wire(sh, m, n, z, tint(th, e).map_or(th.icon, |t| t.0), s(e, "toEnd") != "none");
            if !s(e, "label").is_empty() {
                let c = [(m.0[0] + n.0[0]) / 2.0, (m.0[1] + n.0[1]) / 2.0];
                tops.push(row().absolute(c[0] - 80.0, c[1] - 11.0).w(160.0).justify_center().inert().child(row().px(7.0).h(22.0).radius(7.0).center_y().fill(th.panel).child(text(s(e, "label").to_string()).font(SMALL).color(th.mut_).truncate())));
            }
        }
        let mut cards: Vec<El> = Vec::new();
        a.big.set(z.max(0.2));
        for (i, n) in v.iter().enumerate() {
            let b = place(bounds(n));
            if !seen([b[0], b[1] - 30.0, b[2], b[3] + 30.0]) {
                continue;
            }
            let c = tint(th, n);
            let base = col().absolute(b[0], b[1]).size(b[2], b[3]).radius(14.0 * z.clamp(0.4, 1.0)).border(if c.is_some() { 1.5 } else { 1.0 }, c.map_or(th.strong, |c| c.0)).fill(c.map_or(th.panel, |c| c.1));
            if s(n, "type") == "group" {
                out.push(base.fill(c.map_or(th.sunk, |c| c.1).alpha(0.4)).inert());
                let l = match editing(i) {
                    Some(x) => text_input(x, UI).key("padedit").on_input_key(|s: &mut App, ev, _| { let go = ev.key == Key::Escape; if go { done(s) } go }).label(tr("Group name")).single_line().color(th.text).w(220.0).h(24.0).on_edit_opt(|s: &mut App| s.pad.as_mut().and_then(|p| p.edit.as_mut()).map(|e| &mut e.1)),
                    None => text(s(n, "label").to_string()).font(UI).color(c.map_or(th.mut_, |c| c.0)).truncate().inert(),
                };
                out.push(l.absolute(b[0] + 4.0, b[1] - 26.0));
                continue;
            }
            let p = (18.0 * z).max(3.0);
            let base = base.clip_rounded(14.0 * z.clamp(0.4, 1.0));
            let st = block::style(a);
            let inner = |t: &str, q: &str, at: usize| blocks(a, t, &Src { depth: 2, ..Src::at(q.into(), at) }, &[]);
            let small = SMALL_M.wt(500.0);
            cards.push(match s(n, "type") {
                "text" => match editing(i) {
                    Some(x) => base.px(p).py(p * 0.7).child(text_input(x, st).key("padedit").on_input_key(|s: &mut App, ev, _| { let go = ev.key == Key::Escape; if go { done(s) } go }).label(tr("Card text")).return_inserts_newline(true).color(th.text).w_full().grow(1.0).on_edit_opt(|s: &mut App| s.pad.as_mut().and_then(|p| p.edit.as_mut()).map(|e| &mut e.1))),
                    None => base.px(p).py(p * 0.7).child(inner(s(n, "text"), path, 0)).inert(),
                },
                "file" => {
                    let id = s(n, "file");
                    let (icon, name, body) = match a.ix.find(path, id, false) {
                        Some(Hit::Note(k)) => {
                            let m = &a.ix.notes[k as usize];
                            let t = m.body();
                            let cut = t.char_indices().nth(1800).map_or(t.len(), |x| x.0);
                            (a.icon_of(m), a.name_of(m), inner(&t[..cut], &m.path, m.body))
                        }
                        Some(Hit::File(k)) => {
                            let p = &a.ix.files[k as usize];
                            if let Some(i) = Some(p).filter(|p| block::is_image(p)).and_then(|p| a.image(p)).filter(|i| i.is_ready()) {
                                cards.push(base.child(el().w_full().h_full().pixels_fit(i.pixels(), SurfaceFit::Fill)).inert());
                                continue;
                            }
                            (block::file_icon(p).to_string(), title(p).to_string(), el())
                        }
                        None => ("warning".into(), trf("{} is missing", &[&stem(id)]), el()),
                    };
                    base.px(p).py(p * 0.6).gap(p * 0.4).child(row().w_full().gap(8.0 * z).center_y().child(note_icon(a, &icon, (17.0 * z).max(8.0))).child(text(name).font(ts((15.0 * z).max(7.0), (22.0 * z).max(9.0), 600.0)).color(th.text).truncate())).child(body).inert()
                }
                "link" => base.px(p).center_y().justify_center().child(row().w_full().gap(8.0).center_y().child(th.ic("globe", 16.0)).child(text(s(n, "url").to_string()).font(small).color(th.text).truncate())).inert(),
                _ => base.inert(),
            });
        }
        a.big.set(1.0);
        out.push(rune::canvas(sh).absolute(0.0, 0.0).w_full().h_full().inert());
        out.extend(cards);
        out.extend(tops);
    }
    let Some(l) = live else { return out };
    for i in &l.sel {
        let Some(e) = v.get(*i) else { continue };
        let b = place(bounds(e));
        let m = if art { 5.0 } else { 0.0 };
        out.push(el().absolute(b[0] - m, b[1] - m).size(b[2] + m * 2.0, b[3] + m * 2.0).radius(if art { 6.0 } else { 14.0 * z.clamp(0.4, 1.0) }).border(1.5, th.text).inert());
        if l.sel.len() == 1 && !l.locked {
            let dot = |x: f32, y: f32| el().absolute(x - 5.0, y - 5.0).size(10.0, 10.0).radius(5.0).fill(th.panel).border(1.5, th.text).inert();
            if points(e).is_none() && s(e, "type") != "text" || !art {
                out.push(el().absolute(b[0] + b[2] + m - 5.0, b[1] + b[3] + m - 5.0).size(10.0, 10.0).radius(3.0).fill(th.text).inert());
            }
            if !art {
                out.extend(SIDES.iter().map(|x| {
                    let p = port(b, x).0;
                    dot(p[0], p[1])
                }));
            }
        }
    }
    if let Hold::Link(i, side) = l.hold {
        let p = port(place(bounds(&v[i])), SIDES[side]);
        out.push(rune::canvas(wire(Shape::new(), p, (l.last, [-p.1[0], -p.1[1]]), z, th.text, true)).absolute(0.0, 0.0).w_full().h_full().inert());
    }
    out
}

pub fn page(a: &App, p: &str) -> El {
    let th = &a.th;
    let Some(x) = a.pad.as_ref().filter(|x| x.path == p) else {
        return el().w_full().grow(1.0).center().child(col().center().gap(10.0).child(th.ic("warning", 32.0)).child(text(trf("Mike can't read {}. Nothing in it was changed.", &[&title(p)])).font(UI).color(th.mut_)));
    };
    let mut b = el().key(format!("pad:{p}")).absolute(0.0, 0.0).w_full().h_full().clip_rounded(0.0).cursor(if x.tool == Tool::Pick { Cursor::Default } else { Cursor::Crosshair }).children(layer(a, p, &x.doc, x.art, x.pan, x.zoom, x.size, Some(x)));
    if x.items().is_empty() {
        b = b.child(el().absolute(0.0, 0.0).w_full().h_full().center().inert().child(text(if x.art { tr("Pick a shape below and drag to draw it") } else { tr("Double-click to add a card, or drag notes in from the sidebar") }).font(UI).color(th.faint)));
    }
    let b = b
        .on_layout(|s: &mut App, r| {
            if let Some(x) = &mut s.pad {
                x.size = [r[2], r[3]];
                if std::mem::take(&mut x.fit) {
                    x.fit_all();
                }
            }
        })
        .on_wheel(|s: &mut App, w, _| {
            if let Some(x) = &mut s.pad {
                if w.mods.ctrl || w.mods.cmd {
                    x.zoom_at(w.x, w.y, (w.dy * 0.0025).exp());
                } else {
                    x.pan = [x.pan[0] + w.dx, x.pan[1] + w.dy];
                }
            }
            true
        })
        .on_drag(drag)
        .on_payload_drop_as(|s: &mut App, f: &String, at, tx: &mut Tx| {
            let Some(x) = s.pad.as_ref().filter(|x| !x.art) else { return };
            let p = x.world(at.x, at.y);
            file(s, f.clone(), Some(p), tx);
        });
    col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).child(el().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).child(b).child(row().absolute(0.0, (x.size[1] - 62.0).max(0.0)).w_full().justify_center().child(bar(a, x))))
}

fn bar(a: &App, x: &Pad) -> El {
    let th = &a.th;
    let b = |icon: &str, label: &str, op: &'static str| row().key(format!("pad-{op}")).role("button").label(label).help(label).size(34.0, 34.0).radius(10.0).center().cursor(Cursor::Pointer).hover_fill(th.hover).child(th.icm(&format!("tool-{icon}"), 20.0, th.text)).on_press(move |s: &mut App, tx: &mut Tx| act(s, op, tx));
    let line = || el().w(13.0).h(20.0).center().child(el().w(1.0).h(20.0).fill(th.line));
    let mut r = row().h(46.0).px(6.0).gap(2.0).radius(14.0).fill(th.float).border(1.0, th.strong).center_y();
    if !x.locked {
        if x.art {
            for (icon, label, op, t) in [("select", tr("Select"), "pick", Tool::Pick), ("rect", tr("Rectangle"), "rect", Tool::Rect), ("oval", tr("Ellipse"), "oval", Tool::Oval), ("diamond", tr("Diamond"), "diamond", Tool::Diamond), ("arrow", tr("Arrow"), "arrow", Tool::Arrow), ("line", tr("Line"), "line", Tool::Line), ("pen", tr("Pen"), "pen", Tool::Pen), ("text", tr("Text"), "text", Tool::Text)] {
                let e = b(icon, label, op);
                r = r.child(if x.tool == t { e.fill(th.sel) } else { e });
            }
        } else {
            r = r.child(b("card", tr("Add a card"), "card")).child(b("note", tr("Add a note"), "note")).child(b("link", tr("Add a web link"), "link")).child(b("group", tr("Add a group"), "group"));
        }
        if !x.sel.is_empty() {
            r = r.child(line()).child(b("color", tr("Color"), "colors")).child(b("delete", tr("Delete"), "delete"));
        }
        r = r.child(line());
    }
    r.child(b("minus", tr("Zoom out"), "out")).child(row().key("pad-pct").role("button").label(tr("Actual size")).w(48.0).h(32.0).radius(9.0).center().cursor(Cursor::Pointer).hover_fill(th.hover).child(text(format!("{}%", (x.zoom * 100.0).round())).font(SMALL_M).color(th.mut_)).on_press(|s: &mut App, tx: &mut Tx| act(s, "one", tx))).child(b("plus", tr("Zoom in"), "in")).child(b("fit", tr("Fit everything"), "fit"))
}

fn drag(a: &mut App, d: &mut rune::Drag, tx: &mut Tx) {
    use rune::Phase::*;
    if d.phase == Down {
        done(a);
    }
    let Some(x) = &mut a.pad else { return };
    let last = std::mem::replace(&mut x.last, [d.x, d.y]);
    let (dx, dy) = ((d.x - last[0]) / x.zoom, (d.y - last[1]) / x.zoom);
    let p = x.world(d.x, d.y);
    match d.phase {
        Down => {
            x.moved = false;
            x.hold = Hold::Pan;
            if x.locked {
                return;
            }
            if x.tool != Tool::Pick {
                x.mark();
                let i = x.add(shape(x.tool, p));
                x.sel = vec![i];
                x.hold = Hold::New(i);
                return;
            }
            if let [i] = x.sel[..]
                && let Some(e) = x.items().get(i)
            {
                let b = bounds(e);
                let m = if x.art { 5.0 } else { 0.0 };
                let at = |q: [f32; 2], r: f32| (q[0] * x.zoom + x.pan[0] - d.x).hypot(q[1] * x.zoom + x.pan[1] - d.y) < r;
                if at([b[0] + b[2] + m / x.zoom, b[1] + b[3] + m / x.zoom], 11.0) && points(e).is_none() && !(x.art && s(e, "type") == "text") {
                    x.mark();
                    x.hold = Hold::Size(i);
                    return;
                }
                if !x.art
                    && let Some(k) = (0..4).find(|k| at(port(b, SIDES[*k]).0, 11.0))
                {
                    x.hold = Hold::Link(i, k);
                    return;
                }
            }
            let hit = x.hit(p);
            if d.clicks == 2 {
                x.hold = Hold::None;
                return open(a, hit, p, tx);
            }
            match hit {
                Some(i) => {
                    if d.press_mods.shift {
                        match x.sel.iter().position(|j| *j == i) {
                            Some(k) => {
                                x.sel.remove(k);
                            }
                            None => x.sel.push(i),
                        }
                    } else if !x.sel.contains(&i) {
                        x.sel = vec![i];
                    }
                    x.hold = Hold::Move;
                }
                None => x.sel.clear(),
            }
        }
        Move => match x.hold {
            Hold::Pan => x.pan = [x.pan[0] + d.x - last[0], x.pan[1] + d.y - last[1]],
            Hold::Move => {
                if !x.moved {
                    if (d.x - d.start_x).hypot(d.y - d.start_y) < 3.0 {
                        x.last = last;
                        return;
                    }
                    x.moved = true;
                    x.mark();
                }
                x.shift(dx, dy);
            }
            Hold::Size(i) => {
                let least = if x.art { 4.0 } else { 60.0 };
                let e = &mut x.list()[i];
                e["width"] = json!((p[0] - f(e, "x")).max(least).round());
                e["height"] = json!((p[1] - f(e, "y")).max(least * 0.7).round());
            }
            Hold::New(i) => {
                let pen = x.tool == Tool::Pen;
                let e = &mut x.list()[i];
                let (w, h) = (p[0] - f(e, "x"), p[1] - f(e, "y"));
                if let Some(q) = e["points"].as_array_mut() {
                    if !pen {
                        q.truncate(1);
                    }
                    q.push(json!([w, h]));
                }
                e["width"] = json!(w);
                e["height"] = json!(h);
            }
            _ => {}
        },
        _ => {
            let hold = std::mem::replace(&mut x.hold, Hold::None);
            match hold {
                Hold::New(i) => {
                    let t = x.tool;
                    if t != Tool::Pen {
                        x.tool = Tool::Pick;
                    }
                    if t == Tool::Text {
                        return write(a, i, tx);
                    }
                    let e = &mut x.list()[i];
                    let b = bounds(e);
                    if points(e).is_none() {
                        let (w, h) = (b[2], b[3]);
                        e["x"] = json!(b[0].min(b[0] + w));
                        e["y"] = json!(b[1].min(b[1] + h));
                        e["width"] = json!(w.abs());
                        e["height"] = json!(h.abs());
                    } else {
                        e["width"] = json!(b[2]);
                        e["height"] = json!(b[3]);
                    }
                    if b[2].abs() < 4.0 && b[3].abs() < 4.0 {
                        x.list().remove(i);
                        x.sel.clear();
                        x.past.pop();
                        return;
                    }
                    if t == Tool::Pen {
                        x.sel.clear();
                    }
                    if matches!(t, Tool::Arrow | Tool::Line) {
                        tie(x, i);
                    }
                    save(a);
                }
                Hold::Move if x.moved => save(a),
                Hold::Size(_) => save(a),
                Hold::Link(i, k) => {
                    let to = x.hit(p).filter(|j| *j != i);
                    x.mark();
                    let j = match to {
                        Some(j) => j,
                        None if (d.x - d.start_x).hypot(d.y - d.start_y) > 40.0 => x.add(json!({"type": "text", "text": "", "x": p[0].round(), "y": (p[1] - 40.0).round(), "width": 250, "height": 80})),
                        None => {
                            x.past.pop();
                            return;
                        }
                    };
                    let (p, q) = (bounds(&x.items()[i]), bounds(&x.items()[j]));
                    let e = json!({"id": id(), "fromNode": s(&x.items()[i], "id"), "fromSide": SIDES[k], "toNode": s(&x.items()[j], "id"), "toSide": facing(q, p)});
                    if let Some(v) = x.doc["edges"].as_array_mut() {
                        v.push(e);
                    }
                    x.sel = vec![j];
                    save(a);
                    if to.is_none() {
                        write(a, j, tx);
                    }
                }
                _ => {}
            }
        }
    }
}

fn tie(x: &mut Pad, i: usize) {
    let Some(q) = points(&x.items()[i]) else { return };
    let me = s(&x.items()[i], "id").to_string();
    for (k, p) in [("startBinding", q[0]), ("endBinding", q[q.len() - 1])] {
        let hit = x.items().iter().enumerate().rev().find(|(j, e)| {
            let b = bounds(e);
            *j != i && points(e).is_none() && e["isDeleted"].as_bool() != Some(true) && s(e, "type") != "text" && p[0] >= b[0] - 8.0 && p[1] >= b[1] - 8.0 && p[0] <= b[0] + b[2] + 8.0 && p[1] <= b[1] + b[3] + 8.0
        });
        let Some((j, _)) = hit else { continue };
        let to = s(&x.items()[j], "id").to_string();
        let v = x.list();
        v[i][k] = json!({"elementId": to, "focus": 0, "gap": 4});
        if !v[j]["boundElements"].is_array() {
            v[j]["boundElements"] = json!([]);
        }
        if let Some(b) = v[j]["boundElements"].as_array_mut() {
            b.push(json!({"id": me, "type": "arrow"}));
        }
    }
}

fn shape(t: Tool, p: [f32; 2]) -> Value {
    let kind = match t {
        Tool::Oval => "ellipse",
        Tool::Diamond => "diamond",
        Tool::Arrow => "arrow",
        Tool::Line => "line",
        Tool::Pen => "freedraw",
        Tool::Text => "text",
        _ => "rectangle",
    };
    let seed = hash(&id()) as u32 >> 1;
    let mut v = json!({
        "type": kind, "x": p[0], "y": p[1], "width": 0, "height": 0, "angle": 0, "strokeColor": "#1e1e1e", "backgroundColor": "transparent", "fillStyle": "solid", "strokeWidth": 2, "strokeStyle": "solid", "roughness": 1, "opacity": 100,
        "groupIds": [], "frameId": null, "roundness": null, "seed": seed, "version": 1, "versionNonce": seed, "isDeleted": false, "boundElements": [], "updated": now(), "link": null, "locked": false
    });
    match t {
        Tool::Rect => v["roundness"] = json!({"type": 3}),
        Tool::Arrow | Tool::Line => {
            v["points"] = json!([[0, 0]]);
            v["startBinding"] = Value::Null;
            v["endBinding"] = Value::Null;
            v["startArrowhead"] = Value::Null;
            v["endArrowhead"] = if t == Tool::Arrow { json!("arrow") } else { Value::Null };
        }
        Tool::Pen => {
            v["points"] = json!([[0, 0]]);
            v["pressures"] = json!([]);
            v["simulatePressure"] = json!(true);
        }
        Tool::Text => {
            for (k, x) in [("text", json!("")), ("originalText", json!("")), ("fontSize", json!(20)), ("fontFamily", json!(5)), ("textAlign", json!("left")), ("verticalAlign", json!("top")), ("containerId", Value::Null), ("lineHeight", json!(1.25)), ("autoResize", json!(true)), ("height", json!(25))] {
                v[k] = x;
            }
        }
        _ => {}
    }
    v
}

fn write(a: &mut App, i: usize, tx: &mut Tx) {
    let Some(x) = &mut a.pad else { return };
    let v = &x.items()[i];
    let k = if s(v, "type") == "group" { "label" } else { "text" };
    let mut e = TextEdit::new(s(v, k));
    e.set_selection(e.text.len(), e.text.len());
    x.edit = Some((i, e));
    x.sel = vec![i];
    tx.focus_when_shown("padedit", false);
}

fn open(a: &mut App, hit: Option<usize>, p: [f32; 2], tx: &mut Tx) {
    let Some(x) = &mut a.pad else { return };
    let Some(i) = hit else {
        x.mark();
        let i = if x.art { x.add(shape(Tool::Text, p)) } else { x.add(json!({"type": "text", "text": "", "x": (p[0] - 125.0).round(), "y": (p[1] - 40.0).round(), "width": 250, "height": 80})) };
        return write(a, i, tx);
    };
    let v = x.items()[i].clone();
    match s(&v, "type") {
        "text" | "group" => {
            x.mark();
            write(a, i, tx);
        }
        "file" => {
            let from = x.path.clone();
            a.follow(&from, &format!("n:{}", s(&v, "file")), false, tx);
        }
        "link" => a.web(&s(&v, "url").to_string(), tx),
        "rectangle" | "ellipse" | "diamond" => {
            x.mark();
            let me = s(&v, "id").to_string();
            let i = match x.items().iter().position(|t| s(t, "containerId") == me && t["isDeleted"].as_bool() != Some(true)) {
                Some(i) => i,
                None => {
                    let b = bounds(&v);
                    let mut t = shape(Tool::Text, [b[0] + b[2] / 2.0 - 60.0, b[1] + b[3] / 2.0 - 12.5]);
                    t["containerId"] = json!(me);
                    t["textAlign"] = json!("center");
                    t["verticalAlign"] = json!("middle");
                    let j = x.add(t);
                    let tid = s(&x.items()[j], "id").to_string();
                    let h = &mut x.list()[i];
                    if !h["boundElements"].is_array() {
                        h["boundElements"] = json!([]);
                    }
                    if let Some(b) = h["boundElements"].as_array_mut() {
                        b.push(json!({"id": tid, "type": "text"}));
                    }
                    j
                }
            };
            write(a, i, tx);
        }
        _ => {}
    }
}

fn file(a: &mut App, path: String, at: Option<[f32; 2]>, _tx: &mut Tx) {
    let Some(x) = &mut a.pad else { return };
    let p = at.unwrap_or_else(|| x.mid());
    x.mark();
    let pic = block::is_image(&path);
    let i = x.add(json!({"type": "file", "file": path, "x": (p[0] - 180.0).round(), "y": (p[1] - 120.0).round(), "width": 360, "height": if pic { 240 } else { 280 }}));
    x.sel = vec![i];
    save(a);
}

pub fn act(a: &mut App, op: &str, tx: &mut Tx) {
    done(a);
    let Some(x) = &mut a.pad else { return };
    let mid = x.mid();
    let c = [x.size[0] / 2.0, x.size[1] / 2.0];
    let (op, arg) = op.split_once(':').unwrap_or((op, ""));
    let tool = match op {
        "pick" => Some(Tool::Pick),
        "rect" => Some(Tool::Rect),
        "oval" => Some(Tool::Oval),
        "diamond" => Some(Tool::Diamond),
        "arrow" => Some(Tool::Arrow),
        "line" => Some(Tool::Line),
        "pen" => Some(Tool::Pen),
        "text" => Some(Tool::Text),
        _ => None,
    };
    if let Some(t) = tool {
        x.tool = t;
        x.sel.clear();
        return;
    }
    match op {
        "in" => x.zoom_at(c[0], c[1], 1.25),
        "out" => x.zoom_at(c[0], c[1], 0.8),
        "one" => x.zoom_at(c[0], c[1], 1.0 / x.zoom),
        "fit" => x.fit_all(),
        "card" => open(a, None, mid, tx),
        "note" => a.input(tr("Add a note"), tr("Name of the note"), "", "pad:note", tx),
        "link" => a.input(tr("Add a web link"), tr("Address"), "https://", "pad:link", tx),
        "group" => {
            x.mark();
            let b = x.sel.iter().map(|i| bounds(&x.items()[*i])).reduce(|a, b| {
                let (l, t) = (a[0].min(b[0]), a[1].min(b[1]));
                [l, t, (a[0] + a[2]).max(b[0] + b[2]) - l, (a[1] + a[3]).max(b[1] + b[3]) - t]
            });
            let b = b.map_or([mid[0] - 220.0, mid[1] - 150.0, 440.0, 300.0], |b| [b[0] - 24.0, b[1] - 24.0, b[2] + 48.0, b[3] + 48.0]);
            x.list().insert(0, json!({"id": id(), "type": "group", "label": tr("Group"), "x": b[0].round(), "y": b[1].round(), "width": b[2].round(), "height": b[3].round()}));
            x.sel = vec![0];
            save(a);
        }
        "delete" => {
            x.remove();
            save(a);
        }
        "colors" => {
            let art = x.art;
            let mut v = vec![mi("", tr("Default"), "pad:color:")];
            v.extend(TINTS.iter().map(|t| mi("", tr(t.0), format!("pad:color:{}", t.1))));
            if art {
                v.push(mi("", tr("Fill or no fill"), "pad:fill"));
            }
            a.menu = Some(Menu { key: Some("pad-colors".into()), at: [0.0; 4], items: v, sel: 0 });
        }
        "color" | "fill" => {
            x.mark();
            let t = TINTS.iter().find(|t| t.1 == arg);
            let art = x.art;
            for i in x.sel.clone() {
                let e = &mut x.list()[i];
                if op == "fill" {
                    let bg = TINTS.iter().find(|t| t.2 == s(e, "strokeColor")).map_or("#e9ecef", |t| t.3);
                    e["backgroundColor"] = json!(if s(e, "backgroundColor") == "transparent" { bg } else { "transparent" });
                } else if art {
                    e["strokeColor"] = json!(t.map_or("#1e1e1e", |t| t.2));
                    if s(e, "backgroundColor") != "transparent" {
                        e["backgroundColor"] = json!(t.map_or("#e9ecef", |t| t.3));
                    }
                } else if let Some(o) = e.as_object_mut() {
                    match t {
                        Some(t) => o.insert("color".into(), json!(t.1)),
                        None => o.remove("color"),
                    };
                }
            }
            save(a);
        }
        "undo" | "redo" => {
            let (from, to) = if op == "undo" { (&mut x.past, &mut x.next) } else { (&mut x.next, &mut x.past) };
            if let Some(d) = from.pop() {
                to.push(std::mem::replace(&mut x.doc, d));
                x.sel.clear();
                save(a);
            }
        }
        _ => {}
    }
}

pub fn answer(a: &mut App, op: &str, v: &str, tx: &mut Tx) {
    match op {
        "note" => {
            let p = match a.ix.find("", v, false) {
                Some(Hit::Note(i)) => a.ix.notes[i as usize].path.to_string(),
                Some(Hit::File(i)) => a.ix.files[i as usize].to_string(),
                None => return a.say(trf("There is no note called {}", &[&v]), tx),
            };
            file(a, p, None, tx);
        }
        "link" if v.starts_with("http") => {
            let Some(x) = &mut a.pad else { return };
            let p = x.mid();
            x.mark();
            x.add(json!({"type": "link", "url": v, "x": (p[0] - 180.0).round(), "y": (p[1] - 30.0).round(), "width": 360, "height": 60}));
            save(a);
        }
        _ => a.say(tr("That is not a web address"), tx),
    }
}

pub fn key(a: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(x) = &mut a.pad else { return false };
    if x.edit.is_some() {
        if ev.key == Key::Escape {
            done(a);
            return true;
        }
        return false;
    }
    let step = if ev.mods.shift { 10.0 } else { 1.0 };
    let nudge = match ev.key {
        Key::Left => [-step, 0.0],
        Key::Right => [step, 0.0],
        Key::Up => [0.0, -step],
        Key::Down => [0.0, step],
        _ => [0.0; 2],
    };
    if nudge != [0.0; 2] && !x.sel.is_empty() && !x.locked && !ev.mods.alt && !ev.mods.ctrl {
        x.mark();
        x.shift(nudge[0], nudge[1]);
        save(a);
        return true;
    }
    match ev.key {
        Key::Escape if x.tool != Tool::Pick || !x.sel.is_empty() => {
            x.tool = Tool::Pick;
            x.sel.clear();
            return true;
        }
        Key::Delete | Key::Backspace if !x.sel.is_empty() && !x.locked => {
            act(a, "delete", tx);
            return true;
        }
        _ => {}
    }
    match chord(ev).as_deref() {
        Some("ctrl+z") => act(a, "undo", tx),
        Some("ctrl+shift+z" | "ctrl+y") => act(a, "redo", tx),
        Some("ctrl+a") => x.sel = (0..x.items().len()).collect(),
        _ => return false,
    }
    true
}

pub fn embed(a: &App, p: &str) -> El {
    let th = &a.th;
    let k = p.to_string();
    let hit = a.pads.borrow().get(p).filter(|x| x.0 == a.ix.rev).map(|x| x.1.clone());
    let doc = hit.unwrap_or_else(|| {
        let d = load(a, p).and_then(|t| read(p, &t)).map(Rc::new);
        a.pads.borrow_mut().insert(k.clone(), (a.ix.rev, d.clone()));
        d
    });
    let art = !p.ends_with(".canvas");
    let q = p.to_string();
    let go = move |s: &mut App, tx: &mut Tx| s.open(if q.ends_with(".md") { View::Note(q.clone()) } else { View::File(q.clone()) }, false, tx);
    let head = row().gap(8.0).h(30.0).px(12.0).center_y().child(th.ic(if art { "drawing" } else { "canvas" }, 16.0)).child(text(title(p).to_string()).font(SMALL_M).color(th.mut_));
    let mut c = col().key(format!("pe{:x}", hash(p))).role("link").label(trf("Open {}", &[&title(p)])).w_full().radius(14.0).border(1.0, th.line).clip_rounded(14.0).cursor(Cursor::Pointer).on_press(go).child(head);
    let Some(doc) = doc else { return c.child(text(tr("This drawing could not be read.")).font(SMALL).color(th.faint).px(12.0).pb(12.0)) };
    let w = a.set.width - 2.0;
    if let Some(b) = extent(doc[if art { "elements" } else { "nodes" }].as_array().map_or(&[], Vec::as_slice)) {
        let z = ((w - 48.0) / b[2].max(1.0)).min(400.0 / b[3].max(1.0)).min(1.0);
        let top = if !art && doc["nodes"].as_array().is_some_and(|v| v.iter().any(|n| s(n, "type") == "group" && !s(n, "label").is_empty())) { 34.0 } else { 12.0 };
        let h = b[3] * z + top + 28.0;
        let big = a.big.get();
        c = c.child(el().w_full().h(h).clip_rounded(0.0).children(layer(a, p, &doc, art, [(w - b[2] * z) / 2.0 - b[0] * z, top - b[1] * z], z, [w, h], None)));
        a.big.set(big);
    }
    c
}

pub fn fresh(a: &mut App, d: &str, art: bool, tx: &mut Tx) {
    let p = a.free_name(&join(d, if art { "Drawing.excalidraw" } else { "Canvas.canvas" }));
    let t = if art { json!({"type": "excalidraw", "version": 2, "source": "mike", "elements": [], "appState": {"viewBackgroundColor": "#ffffff"}, "files": {}}) } else { json!({"nodes": [], "edges": []}) };
    let t = serde_json::to_string_pretty(&t).unwrap_or_default();
    done(a);
    let mine = vec![hash(&t)];
    a.send(Cmd::Bytes { path: p.clone(), bytes: t.clone().into_bytes() });
    a.pad = read(&p, &t).map(|doc| Pad { path: p.clone(), art, locked: false, doc, pan: [0.0; 2], zoom: 1.0, size: [0.0; 2], fit: true, sel: vec![], hold: Hold::None, last: [0.0; 2], tool: Tool::Pick, edit: None, past: vec![], next: vec![], mine, moved: false });
    a.open(View::File(p), false, tx);
}
