use std::path::PathBuf;

use rune::{El, FileDialogOptions, SurfaceFit, Tx, col, el, row};

use crate::lang::tr;
use crate::app::{App, Menu, PALETTE, PICS, is_pic, mi};
use crate::block::icon_btn;
use crate::note::{Note, Val, stem};

const HEIGHT: f32 = 200.0;
pub const KEYS: [&str; 3] = ["cover", "banner", "cover_y"];

fn file(a: &App, n: &Note) -> Option<String> {
    let raw = n.prop("cover").or_else(|| n.prop("banner"))?.show();
    let name = raw.trim().trim_start_matches('!').trim_start_matches('[').trim_end_matches(']').split('|').next()?;
    if name.starts_with("http") {
        return Some(name.into());
    }
    match a.ix.find(&n.path, name, false)? {
        crate::note::Hit::File(i) => Some(a.ix.files[i as usize].to_string()),
        crate::note::Hit::Note(_) => None,
    }
}

fn height_of(n: &Note) -> f32 {
    n.prop("cover_y").and_then(|v| v.show().parse::<f32>().ok()).unwrap_or(50.0).clamp(0.0, 100.0)
}

pub fn view(a: &App, n: &Note) -> Option<El> {
    let img = a.image(&file(a, n)?)?;
    let [w, h] = img.size().map_or([3.0, 1.0], |s| [s[0] as f32, s[1] as f32]);
    let wide = a.cover_width.get();
    let full = (wide * h / w.max(1.0)).max(HEIGHT);
    let pic = el().absolute(0.0, -(full - HEIGHT) * height_of(n) / 100.0).size(wide, full).pixels_fit(img.pixels(), SurfaceFit::Fill);
    let p = n.path.clone();
    let step = |icon: &str, label: &str, act: String| icon_btn(a, icon, label, &format!("cover-{label}")).on_press(move |s: &mut App, tx: &mut Tx| s.act(&act, tx));
    let bar = row().radius(10.0).fill(a.th.float).border(1.0, a.th.line).child(step("image", tr("Change cover"), format!("cover:{p}"))).child(step("line-up", tr("Show more of the top"), format!("cover-move:-20|{p}"))).child(step("line-down", tr("Show more of the bottom"), format!("cover-move:20|{p}"))).child(step("remove", tr("Remove cover"), format!("cover-off:{p}")));
    let bar = row().absolute(0.0, 8.0).w_full().px(8.0).justify_end().group_opacity(0.0, 1.0).child(bar);
    let seen = a.cover_width.clone();
    Some(col().key("cover").hover_group().w_full().h(HEIGHT).radius(14.0).clip_rounded(14.0).fill(a.th.sunk).on_layout(move |_: &mut App, r| seen.set(r[2])).child(pic).child(bar))
}

pub fn choose(a: &mut App, path: &str) {
    let mut items = vec![mi("folder-open", tr("Choose a file"), format!("cover-pick:{path}"))];
    items.extend(a.ix.files.iter().filter(|f| is_pic(f)).take(16).map(|f| mi("image", stem(f), format!("cover-is:{f}|{path}"))));
    a.menu = Some(Menu { key: Some(PALETTE.into()), at: [0.0; 4], items, sel: 0 });
}

pub fn set(a: &mut App, path: &str, file: Option<&str>, tx: &mut Tx) {
    let value = file.map(|f| Val::Text(format!("[[{f}]]").into()));
    if value.is_none() {
        a.set_prop(path, "banner", None, tx);
        a.set_prop(path, "cover_y", None, tx);
    }
    a.set_prop(path, "cover", value, tx);
}

pub fn shift(a: &mut App, path: &str, by: f32, tx: &mut Tx) {
    let Some(n) = a.ix.get(path) else { return };
    let y = (height_of(n) + by).clamp(0.0, 100.0);
    a.set_prop(path, "cover_y", Some(Val::parse(&format!("{y}"))), tx);
}

pub fn pick(path: String, tx: &mut Tx) {
    let filters = vec![(tr("Pictures").to_string(), PICS.iter().map(|x| x.to_string()).collect())];
    tx.open_file(FileDialogOptions { title: tr("Choose a picture").into(), filters, ..Default::default() }, move |s: &mut App, r, tx| {
        let Some(f) = s.picked(r, tx) else { return };
        if let Some(to) = s.take_picture(&f, tx) {
            set(s, &path, Some(&to), tx);
        }
    });
}

impl App {
    pub fn take_picture(&mut self, f: &PathBuf, tx: &mut Tx) -> Option<String> {
        let name = f.file_name().and_then(|x| x.to_str()).unwrap_or("").to_string();
        if !is_pic(&name) {
            self.say(tr("Pick a PNG, JPG, WebP, GIF or SVG picture"), tx);
            return None;
        }
        let inside = self.root.as_ref().and_then(|r| f.strip_prefix(r).ok()).and_then(|x| x.to_str()).map(str::to_string);
        Some(inside.unwrap_or_else(|| {
            let to = self.free_name(&self.attach_to(&name));
            self.send(crate::vault::Cmd::Import { from: f.clone(), to: to.clone() });
            to
        }))
    }
}
