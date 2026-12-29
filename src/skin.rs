use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rune::{Color, El, FileDialogOptions, TextEdit, Tx, row};
use serde::{Deserialize, Serialize};

use crate::lang::{tr, trf};
use crate::app::{Ask, App, mi};
use crate::theme::{self, Theme};
use crate::ui::{button, setting};
use crate::vault::{data_dir, write_atomic};

type Colors = BTreeMap<String, String>;

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Skin {
    pub light: Colors,
    pub dark: Colors,
    pub fonts: [String; 4],
}

#[derive(Default)]
pub struct State {
    pub snippets: Skin,
    pub chosen: Skin,
    pub themes: Vec<String>,
}

type Slot = fn(&mut Theme) -> Vec<&mut Color>;

const SLOTS: [(&str, &[&str], Slot); 11] = [
    ("paper", &["background-primary"], |t| vec![&mut t.panel]),
    ("frame", &["background-secondary"], |t| vec![&mut t.frame]),
    ("sunk", &["background-primary-alt", "code-background"], |t| vec![&mut t.sunk]),
    ("raised", &["background-modifier-form-field"], |t| vec![&mut t.float, &mut t.raise]),
    ("hover", &["background-modifier-hover"], |t| vec![&mut t.hover, &mut t.sel]),
    ("line", &["background-modifier-border"], |t| vec![&mut t.line]),
    ("text", &["text-normal"], |t| vec![&mut t.text, &mut t.glyph]),
    ("muted", &["text-muted"], |t| vec![&mut t.mut_]),
    ("faint", &["text-faint"], |t| vec![&mut t.faint, &mut t.icon]),
    ("accent", &["interactive-accent", "text-accent", "color-accent"], |t| vec![&mut t.acc]),
    ("highlight", &["text-highlight-bg"], |t| vec![&mut t.mark]),
];

const FONTS: [&[&str]; 4] = [&["font-interface-theme", "font-interface"], &["font-heading-theme", "font-heading", "h1-font"], &["font-text-theme", "font-text"], &["font-monospace-theme", "font-monospace"]];

pub fn color(v: &str) -> Option<Color> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(c) = theme::hex(&v) {
        return Some(c);
    }
    let (kind, rest) = v.split_once('(')?;
    let n: Vec<f32> = rest.strip_suffix(')')?.split([',', ' ', '/']).filter(|x| !x.is_empty()).map(|x| x.trim_end_matches('%').trim_end_matches("deg").parse().ok()).collect::<Option<_>>()?;
    let alpha = n.get(3).map_or(1.0, |a| if *a > 1.0 { a / 100.0 } else { *a });
    let byte = |x: f32| x.round().clamp(0.0, 255.0) as u32;
    let rgb = match (kind, n.as_slice()) {
        ("rgb" | "rgba", [r, g, b, ..]) => [*r, *g, *b],
        ("hsl" | "hsla", [h, s, l, ..]) => {
            let (s, l) = (s / 100.0, l / 100.0);
            [0.0, 8.0, 4.0].map(|k: f32| {
                let k = (k + h / 30.0).rem_euclid(12.0);
                255.0 * (l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
            })
        }
        _ => return None,
    };
    Some(Color::srgb(byte(rgb[0]) << 16 | byte(rgb[1]) << 8 | byte(rgb[2])).alpha(alpha))
}

fn uncomment(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |x| x.1);
    }
    out + rest
}

fn resolve<'a>(vars: &BTreeMap<&str, &'a str>, mut v: &'a str) -> &'a str {
    for _ in 0..4 {
        let Some(inner) = v.strip_prefix("var(--").and_then(|x| x.strip_suffix(')')) else { break };
        let Some(next) = vars.get(inner.split(',').next().unwrap_or(inner).trim()) else { break };
        v = next;
    }
    v
}

pub fn read_css(css: &str, skin: &mut Skin) {
    let css = uncomment(css);
    for block in css.split('}') {
        let Some((selector, body)) = block.rsplit_once('{') else { continue };
        let selector = selector.rsplit('{').next().unwrap_or(selector);
        let vars: BTreeMap<&str, &str> = body.split(';').filter_map(|d| d.split_once(':')).filter_map(|(k, v)| Some((k.trim().strip_prefix("--")?, v.trim().trim_end_matches("!important").trim()))).collect();
        let (dark, light) = (selector.contains(".theme-dark"), selector.contains(".theme-light"));
        for (slot, names, _) in SLOTS {
            let Some(v) = names.iter().find_map(|n| vars.get(*n)).map(|v| resolve(&vars, v)).filter(|v| color(v).is_some()) else { continue };
            if !light {
                skin.dark.insert(slot.into(), v.into());
            }
            if !dark {
                skin.light.insert(slot.into(), v.into());
            }
        }
        for (i, names) in FONTS.iter().enumerate() {
            if let Some(v) = names.iter().find_map(|n| vars.get(*n)).map(|v| resolve(&vars, v)) {
                let first = v.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_string();
                if !first.is_empty() && !first.starts_with("var(") && first != "??" {
                    skin.fonts[i] = first;
                }
            }
        }
    }
}

pub fn paint(mut th: Theme, skin: &Skin) -> Theme {
    let set = if th.dark { &skin.dark } else { &skin.light };
    for (slot, _, at) in SLOTS {
        if let Some(c) = set.get(slot).and_then(|v| color(v)) {
            for f in at(&mut th) {
                *f = c;
            }
            if slot == "accent" {
                th.onacc = if c.contrast(Color::srgb(0xffffff)) >= 3.0 { Color::srgb(0xffffff) } else { Color::srgb(0x1b1c1f) };
            }
        }
    }
    th
}

fn capture(mut th: Theme) -> Colors {
    SLOTS.iter().filter_map(|(slot, _, at)| Some((slot.to_string(), at(&mut th).first()?.hex()))).collect()
}

fn folder() -> PathBuf {
    data_dir().join("themes")
}

fn file(name: &str) -> PathBuf {
    folder().join(format!("{name}.json"))
}

fn names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string)).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn load(name: &str) -> Option<Skin> {
    serde_json::from_slice(&std::fs::read(file(name)).ok()?).ok()
}

fn keep(name: &str, skin: &Skin) -> std::io::Result<()> {
    std::fs::create_dir_all(folder())?;
    write_atomic(&file(name), &serde_json::to_vec_pretty(skin)?, false)
}

fn safe_name(n: &str) -> String {
    n.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '\0')).collect::<String>().trim().trim_start_matches('.').to_string()
}

pub fn snippets(root: &Path) -> Skin {
    let dot = root.join(".obsidian");
    let appearance: serde_json::Value = std::fs::read(dot.join("appearance.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut skin = Skin::default();
    for name in appearance["enabledCssSnippets"].as_array().into_iter().flatten().filter_map(|n| n.as_str()) {
        if safe_name(name) == name
            && let Ok(css) = std::fs::read_to_string(dot.join("snippets").join(format!("{name}.css")))
        {
            read_css(&css, &mut skin);
        }
    }
    skin
}

impl App {
    pub fn skin_load(&mut self) {
        let (Some(me), root, chosen) = (self.me.clone(), self.root.clone(), self.set.theme.clone()) else { return };
        std::thread::spawn(move || {
            let state = State { snippets: root.map(|r| snippets(&r)).unwrap_or_default(), chosen: load(&chosen).unwrap_or_default(), themes: names() };
            me.update(move |a, tx| {
                a.skin = state;
                a.fonts_changed(tx);
            });
        });
    }

    pub fn paint(&self, mut th: Theme) -> Theme {
        if self.set.snippets {
            th = paint(th, &self.skin.snippets);
        }
        paint(th, &self.skin.chosen)
    }

    pub fn font(&self, i: usize) -> &str {
        let set = [&self.set.ui_font, &self.set.head_font, &self.set.note_font, &self.set.code_font][i];
        let snippet = self.skin.snippets.fonts[i].as_str();
        [self.skin.chosen.fonts[i].as_str(), if self.set.snippets { snippet } else { "" }, set].into_iter().find(|f| !f.is_empty()).unwrap_or_default()
    }

    fn pick_theme(&mut self, name: &str, tx: &mut Tx) {
        self.set.theme = name.into();
        self.skin.chosen = Skin::default();
        self.fonts_changed(tx);
        self.skin_load();
    }

    fn save_theme(&mut self, name: &str, tx: &mut Tx) {
        let name = safe_name(name);
        if name.is_empty() {
            return self.say(tr("That name cannot be used"), tx);
        }
        let skin = Skin { light: capture(self.paint(theme::light().with_accent(self.set.accent))), dark: capture(self.paint(theme::dark().with_accent(self.set.accent))), fonts: std::array::from_fn(|i| self.font(i).to_string()) };
        match keep(&name, &skin) {
            Ok(()) => {
                self.say(trf("Theme \"{}\" saved", &[&name]), tx);
                self.pick_theme(&name, tx);
            }
            Err(e) => self.say(trf("The theme could not be saved. {}", &[&e]), tx),
        }
    }
}

pub fn act(a: &mut App, id: &str, arg: &str, tx: &mut Tx) {
    match id {
        "theme-menu" => {
            let mut items = vec![mi("", tr("Built in"), "theme-use:")];
            items.extend(a.skin.themes.iter().map(|n| mi("", n, format!("theme-use:{n}"))));
            let at = [a.mouse[0], a.mouse[1], 1.0, 1.0];
            a.menu = Some(crate::app::Menu { key: None, at, items, sel: 0 });
        }
        "theme-use" => a.pick_theme(arg, tx),
        "theme-save" if arg.is_empty() => {
            a.ask = Some(Ask::Text { title: tr("Save this look as a theme").into(), label: tr("Theme name").into(), edit: TextEdit::new(""), act: "theme-name:".into() });
            tx.focus_when_shown("ask", false);
        }
        "theme-save" => a.save_theme(arg, tx),
        "theme-import" => tx.open_file(FileDialogOptions { title: tr("Choose a theme file").into(), ..Default::default() }, |a: &mut App, r, tx| {
            let Some(p) = a.picked(r, tx) else { return };
            let name = safe_name(p.file_stem().and_then(|n| n.to_str()).unwrap_or(""));
            let read = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Skin>(&b).ok()).filter(|s| *s != Skin::default());
            match read {
                Some(skin) if !name.is_empty() => match keep(&name, &skin) {
                    Ok(()) => a.pick_theme(&name, tx),
                    Err(e) => a.say(trf("The theme could not be saved. {}", &[&e]), tx),
                },
                _ => a.say(tr("That is not a theme file"), tx),
            }
        }),
        "theme-export" => {
            let name = a.set.theme.clone();
            tx.save_file(FileDialogOptions { title: tr("Share theme").into(), ..Default::default() }, move |a: &mut App, r, tx| {
                let Some(p) = a.picked(r, tx) else { return };
                let p = if p.extension().is_none() { p.with_extension("json") } else { p };
                match std::fs::copy(file(&name), p) {
                    Ok(_) => a.say(tr("Theme copied"), tx),
                    Err(e) => a.say(trf("The theme could not be copied. {}", &[&e]), tx),
                }
            });
        }
        _ => {}
    }
}

pub fn rows(a: &App) -> [El; 2] {
    let chosen = a.set.theme.as_str();
    let act = |key: &str, label: &str, id: &'static str| button(a, key, label, false).on_press(move |s: &mut App, tx: &mut Tx| s.act(id, tx));
    let mut end = row().gap(8.0).center_y().child(act("theme-pick", if chosen.is_empty() { tr("Built in") } else { chosen }, "theme-menu")).child(act("theme-save", tr("Save"), "theme-save")).child(act("theme-import", tr("Import"), "theme-import"));
    if !chosen.is_empty() {
        end = end.child(act("theme-export", tr("Share"), "theme-export"));
    }
    let snippets = crate::ui::switch(a, tr("Obsidian CSS snippets"), a.set.snippets, |s| {
        s.set.snippets = !s.set.snippets;
    });
    [setting(a, tr("Saved themes"), tr("A theme holds colours and fonts in one file you can send to someone."), end), setting(a, tr("Obsidian CSS snippets"), tr("Uses the colours and fonts from the snippets you turned on in Obsidian."), snippets)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_snippets_set_colours_and_fonts_for_the_right_mode() {
        let mut s = Skin::default();
        read_css("/* .theme-dark { --text-normal: red; } */\nbody { --font-text-theme: \"Georgia\", serif; }\n.theme-dark { --background-primary: #101010; --accent: rgb(10, 20, 30); --interactive-accent: var(--accent); }\n@media print { .theme-light { --text-normal: hsl(0, 100%, 50%) !important; } }", &mut s);
        assert_eq!(s.fonts[2], "Georgia");
        assert_eq!(s.dark.get("paper").map(String::as_str), Some("#101010"));
        assert_eq!(s.dark.get("accent").map(String::as_str), Some("rgb(10, 20, 30)"));
        assert!(!s.light.contains_key("paper") && !s.dark.contains_key("text"));
        assert_eq!(color(&s.light["text"]).map(Color::hex), Some("#ff0000ff".into()));
        let th = paint(theme::dark(), &s);
        assert_eq!((th.panel.hex(), th.acc.hex(), th.onacc.hex()), ("#101010ff".into(), "#0a141eff".into(), "#ffffffff".into()));
        assert_eq!(paint(theme::light(), &s).panel.hex(), theme::light().panel.hex());
    }

    #[test]
    fn a_saved_look_reads_back_the_same() {
        let mut th = theme::dark();
        th = paint(th, &Skin { dark: capture(theme::light()), ..Default::default() });
        assert_eq!(capture(th), capture(theme::light()));
    }
}
