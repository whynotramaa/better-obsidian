use rune::tok::{Family, TextStyle};
use rune::{Color, El, icon};

use crate::icons;

#[derive(Clone, Copy, Hash, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub frame: Color,
    pub panel: Color,
    pub sunk: Color,
    pub hover: Color,
    pub sel: Color,
    pub raise: Color,
    pub float: Color,
    pub line: Color,
    pub strong: Color,
    pub glyph: Color,
    pub text: Color,
    pub mut_: Color,
    pub faint: Color,
    pub icon: Color,
    pub acc: Color,
    pub onacc: Color,
    pub tick: Color,
    pub mark: Color,
}

fn c(v: u32) -> Color {
    Color::srgb(v)
}

pub fn light() -> Theme {
    Theme {
    dark: false,
    frame: c(0xeeedeb),
    panel: c(0xfbfaf9),
    sunk: c(0xf4f3f1),
    hover: c(0xe4e2df),
    sel: c(0xf1f0ed),
    raise: c(0xffffff),
    float: c(0xffffff),
    line: c(0xe5e4e1),
    strong: c(0xcccac6),
    glyph: c(0x45433f),
    text: c(0x232221),
    mut_: c(0x5a5956),
    faint: c(0x666460),
    icon: c(0x7a7874),
    acc: c(0x232221),
    onacc: c(0xffffff),
    tick: c(0xe0601c),
    mark: c(0xf7e6ae),
    }
}

pub fn dark() -> Theme {
    Theme {
    dark: true,
    frame: c(0x222326),
    panel: c(0x2b2c30),
    sunk: c(0x36383d),
    hover: c(0x3a3c42),
    sel: c(0x3d3f46),
    raise: c(0x43454c),
    float: c(0x323338),
    line: c(0x45474e),
    strong: c(0x5b5d63),
    glyph: c(0xd3d4da),
    text: c(0xececef),
    mut_: c(0xb7b9bf),
    faint: c(0xafb1b8),
    icon: c(0xb0b2b9),
    acc: c(0xececef),
    onacc: c(0x1b1c1f),
    tick: c(0xff9460),
    mark: c(0x66581f),
    }
}

pub const LABELS: [&str; 8] = ["grey", "amber", "orange", "red", "pink", "violet", "blue", "green"];

const LAB: [[u32; 4]; 8] = [
    [0xeae9e6, 0x55554f, 0x454542, 0xc4c4bd],
    [0xf8efe0, 0x8a5300, 0x53401f, 0xf0bd68],
    [0xfee9e0, 0xa83a0b, 0x5a3224, 0xff9e75],
    [0xfde8e8, 0xb32424, 0x5b3030, 0xff9292],
    [0xfce7f2, 0xa81e67, 0x582f45, 0xff93c8],
    [0xefeafd, 0x5f3dc4, 0x3f365f, 0xb8a2ff],
    [0xe6eefd, 0x1d54c4, 0x2c3d5e, 0x8db4ff],
    [0xe2f5e8, 0x1a6b3a, 0x274a31, 0x7ed69a],
];

const VIVID: [[u32; 2]; 9] = [
    [0x3a7bdb, 0x7ab0ff],
    [0x7a59e0, 0xad97ff],
    [0xd9478d, 0xff8ac0],
    [0xdc4a4a, 0xff8c8c],
    [0xe06a2c, 0xffa273],
    [0xc4830c, 0xf3c05a],
    [0x2a9a61, 0x6ad39c],
    [0x148f93, 0x58d0cc],
    [0x6f6d68, 0xb9bbc2],
];

pub const ACCENTS: [(&str, u32); 6] = [
    ("Ink", 0),
    ("Violet", 0x6d43d9),
    ("Pink", 0xd02878),
    ("Orange", 0xcf4a12),
    ("Green", 0x1c7a43),
    ("Blue", 0x2459d6),
];

pub fn hex(s: &str) -> Option<Color> {
    rune::color::hex(s)
}

impl Theme {
    pub fn label(&self, name: &str) -> (Color, Color) {
        let i = LABELS.iter().position(|x| x.eq_ignore_ascii_case(name)).unwrap_or(0);
        let l = LAB[i];
        if self.dark { (c(l[2]), c(l[3])) } else { (c(l[0]), c(l[1])) }
    }

    pub fn vivid(&self, i: u8) -> Color {
        VIVID.get(i as usize).map_or(self.glyph, |v| c(v[self.dark as usize]))
    }

    pub fn auto_label(&self, s: &str) -> &'static str {
        let l = s.to_lowercase();
        if l == "read" {
            return "green";
        }
        for (keys, col) in [
            (&["want", "to read", "wish", "to do", "todo", "not ", "incomplete", "unfinished", "backlog", "later", "none"][..], "grey"),
            (&["done", "complete", "finished", "yes", "shipped"][..], "green"),
            (&["progress", "doing", "started", "active", "reading", "waiting"][..], "amber"),
            (&["blocked", "late", "overdue", "cancel", "urgent", "high"][..], "red"),
        ] {
            if keys.iter().any(|k| l.contains(k)) {
                return col;
            }
        }
        LABELS[1 + (l.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 7) as usize]
    }

    pub fn with_accent(mut self, i: usize) -> Self {
        let v = ACCENTS.get(i).map_or(0, |a| a.1);
        if v != 0 {
            self.acc = if self.dark { c(v).mix(c(0xffffff), 0.42) } else { c(v) };
            self.onacc = if self.dark { c(0x1b1c1f) } else { c(0xffffff) };
        }
        self
    }

    pub fn ic(&self, name: &str, size: f32) -> El {
        let e = icons::find(name);
        icon(&e.2, size).color(self.vivid(e.1))
    }

    pub fn icm(&self, name: &str, size: f32, color: Color) -> El {
        icon(&icons::find(name).2, size).color(color)
    }
}

pub const fn ts(size: f32, lh: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(lh)
}

pub const UI: TextStyle = ts(14.0, 20.0, 500.0);
pub const UI_R: TextStyle = ts(14.0, 20.0, 400.0);
pub const NAV: TextStyle = ts(15.0, 20.0, 500.0);
pub const SMALL: TextStyle = ts(13.0, 18.0, 400.0);
pub const SMALL_M: TextStyle = ts(13.0, 18.0, 500.0);

pub fn mono(size: f32, lh: f32) -> TextStyle {
    TextStyle { family: Family::Mono, ..ts(size, lh, 400.0) }
}

pub fn vivid_id(n: &str) -> u8 {
    ["blue", "violet", "pink", "red", "orange", "amber", "green", "teal", "grey"].iter().position(|x| *x == n).map_or(255, |i| i as u8)
}

pub trait Wt {
    fn wt(self, w: f32) -> Self;
}

impl Wt for TextStyle {
    fn wt(mut self, w: f32) -> Self {
        self.weight = w;
        self
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn statuses_get_the_right_colour() {
        let t = super::light();
        for (s, c) in [("Not started", "grey"), ("Later", "grey"), ("Not done", "grey"), ("Late", "red"), ("In progress", "amber"), ("Started", "amber"), ("Done", "green"), ("Read", "green"), ("To read", "grey")] {
            assert_eq!(t.auto_label(s), c, "{s}");
        }
    }
}
