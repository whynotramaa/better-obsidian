use rune::Tx;

use crate::app::App;
use crate::base::{self, Def, Y, s as ys};
use crate::grid::{amend, def_of};
use crate::note::{Val, set_prop};

fn id_cols(d: &Def) -> Vec<(String, u64)> {
    let Some(Y::M(m)) = d.mike("columns") else { return Vec::new() };
    m.iter().filter(|c| c.1.str("type") == "id").map(|c| (c.0.clone(), c.1.str("next").parse().unwrap_or(1))).collect()
}

fn next_id<'a>(values: impl Iterator<Item = Option<&'a Val>>, next: u64) -> u64 {
    values.flatten().filter_map(base::num).map(|n| n as u64 + 1).fold(next.max(1), u64::max)
}

fn remember(s: &mut App, k: &str, next: u64, tx: &mut Tx) {
    amend(s, tx, |y, _| y.at("mike", Y::M(Vec::new())).at("columns", Y::M(Vec::new())).at(k, Y::M(Vec::new())).put("next", Some(ys(next.to_string()))));
}

pub fn number(s: &mut App, tx: &mut Tx) {
    let Some(m) = def_of(s) else { return };
    for (k, next) in id_cols(&m.def) {
        let ix = s.ix.clone();
        let mut ids = base::members(s, &m.def, m.def.looks[m.i].filt.as_ref());
        let next_free = next_id(ids.iter().map(|i| ix.notes[*i as usize].prop(&k)), next);
        ids.retain(|i| ix.notes[*i as usize].prop(&k).is_none());
        ids.sort_by_key(|i| (ix.notes[*i as usize].ctime, ix.notes[*i as usize].path.clone()));
        let mut n = next_free;
        for i in ids {
            s.set_prop(&ix.notes[i as usize].path, &k, Some(Val::Num(n as f64)), tx);
            n += 1;
        }
        if n != next {
            remember(s, &k, n, tx);
        }
    }
}

pub fn stamp_ids(s: &mut App, tx: &mut Tx, d: &Def, mut text: String) -> String {
    for (k, next) in id_cols(d) {
        let n = next_id(base::members(s, d, None).iter().map(|i| s.ix.notes[*i as usize].prop(&k)), next);
        text = set_prop(&text, &k, Some(&Val::Num(n as f64)));
        remember(s, &k, n + 1, tx);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_never_reused() {
        let (a, b) = (Val::Num(4.0), Val::Num(2.0));
        assert_eq!(next_id([Some(&a), None, Some(&b)].into_iter(), 1), 5);
        assert_eq!(next_id([Some(&b)].into_iter(), 9), 9);
        assert_eq!(next_id(std::iter::empty(), 0), 1);
    }
}
