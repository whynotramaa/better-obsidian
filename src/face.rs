use rune::tok::Family;

use crate::note::{Note, Val};

pub const SIZES: [(&str, Option<f32>); 4] = [("Small", Some(15.0)), ("Default", None), ("Large", Some(20.0)), ("Larger", Some(23.0))];
pub const WIDTHS: [(&str, Option<f32>); 3] = [("Narrow", Some(560.0)), ("Default", None), ("Wide", Some(960.0))];
pub const KEYS: [&str; 3] = ["font", "size", "width"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Face {
    pub family: Option<Family>,
    pub size: Option<f32>,
    pub width: Option<f32>,
}

fn number(v: Option<&Val>, low: f32, high: f32) -> Option<f32> {
    v?.show().parse::<f32>().ok().map(|x| x.clamp(low, high))
}

pub fn of(n: &Note) -> Face {
    Face { family: n.prop("font").map(Val::show).filter(|f| !f.is_empty()).map(|f| Family::intern(&f)), size: number(n.prop("size"), 10.0, 40.0), width: number(n.prop("width"), 320.0, 1600.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_keeps_its_own_size_and_width_within_limits() {
        let n = crate::note::parse("a.md".into(), "---\nsize: 99\nwidth: 700\n---\nx".into(), 0, 0);
        assert_eq!(of(&n), Face { family: None, size: Some(40.0), width: Some(700.0) });
        assert_eq!(of(&crate::note::parse("b.md".into(), "x".into(), 0, 0)), Face::default());
    }
}
