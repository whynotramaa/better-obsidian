use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rune::{Cursor, El, TextEdit, Tx, row, text};

use crate::lang::{tr, trf};
use crate::app::{App, Ask};
use crate::base::{self, Def, Y, map, s as ys};
use crate::block::note_icon;
use crate::grid::{Me, amend, cols, def_of, file_text, load, store};
use crate::note::{Hit, Note, Val, dir, set_prop, stem};
use crate::theme::SMALL_M;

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

pub fn candidates(a: &App, d: &Def, from: &str) -> Vec<u32> {
    let base = from.ends_with(".base").then(|| file_text(a, from).and_then(|t| load(a, &format!("f:{from}"), &t))).flatten();
    match (&base, from) {
        (Some(b), _) => base::members(a, b, None),
        (None, "self") => base::members(a, d, None),
        _ => (0..a.ix.notes.len() as u32)
            .filter(|i| {
                let p = &a.ix.notes[*i as usize].path;
                !a.is_tmpl(p) && (from.is_empty() || dir(p) == from || p.strip_prefix(from).is_some_and(|r| r.starts_with('/')))
            })
            .collect(),
    }
}

pub fn found(a: &App, path: &str, key: &str, from: &str, q: &str) -> Vec<(Arc<str>, bool)> {
    let Some(m) = def_of(a) else { return Vec::new() };
    let Some(n) = a.ix.get(path) else { return Vec::new() };
    let on = links(a, path, key);
    let mut v: Vec<(Arc<str>, bool)> = candidates(a, &m.def, from)
        .into_iter()
        .map(|i| &a.ix.notes[i as usize])
        .filter(|x| x.path != n.path && crate::find::has(&a.name_of(x), q))
        .map(|x| (x.path.clone(), on.iter().any(|l| l.1.as_deref() == Some(&*x.path))))
        .collect();
    v.sort_by_cached_key(|x| (!x.1, stem(&x.0).to_lowercase()));
    v.truncate(100);
    v
}

fn links(a: &App, path: &str, key: &str) -> Vec<(String, Option<Arc<str>>)> {
    let items = a.ix.get(path).and_then(|n| n.prop(key)).map(Val::items).unwrap_or_default();
    items.into_iter().filter(|x| !x.is_empty()).map(|x| {
        let to = target(a, path, &x);
        (x, to)
    }).collect()
}

pub fn target(a: &App, from: &str, link: &str) -> Option<Arc<str>> {
    let t = link.trim_start_matches("[[").trim_end_matches("]]").split(['|', '#']).next().unwrap_or("");
    match a.ix.find(from, t, false)? {
        Hit::Note(i) => Some(a.ix.notes[i as usize].path.clone()),
        Hit::File(_) => None,
    }
}

pub fn toggle(s: &mut App, path: &str, key: &str, to: &str, tx: &mut Tx) {
    let old = links(s, path, key);
    let had = old.iter().any(|l| l.1.as_deref() == Some(to));
    let one = def_of(s).is_some_and(|m| m.def.named("parent") == key);
    let mut v: Vec<String> = old.into_iter().filter(|l| !one && l.1.as_deref() != Some(to)).map(|l| l.0).collect();
    if !had {
        v.push(format!("[[{}]]", s.ix.link_name(to)));
    }
    s.set_prop(path, key, (!v.is_empty()).then_some(Val::List(v)), tx);
}

pub fn pick(s: &mut App, path: &str, key: &str, from: &str, tx: &mut Tx) {
    s.ask = Some(Ask::Relate { path: path.into(), key: key.into(), from: from.into(), edit: TextEdit::new("") });
    tx.focus_when_shown("ask", false);
}

pub fn pills(a: &App, path: &str, p: &str, items: Vec<String>) -> El {
    let th = &a.th;
    row().gap(5.0).min_w(0.0).center_y().children(items.iter().enumerate().take(4).map(|(i, x)| {
        let to = target(a, path, x);
        let name = to.as_ref().and_then(|p| a.ix.get(p)).map_or_else(|| x.trim_matches(['[', ']']).to_string(), |n| a.name_of(n));
        let mut e = row().key(format!("l{path}|{p}|{i}")).role("link").label(name.clone()).h(26.0).min_w(0.0).pl(7.0).pr(9.0).gap(5.0).radius(8.0).center_y().fill(th.sunk).hover_fill(th.hover);
        if let Some(n) = to.as_ref().and_then(|p| a.ix.get(p)) {
            e = e.child(note_icon(a, &a.icon_of(n), 14.0));
        }
        e = e.child(text(name).font(SMALL_M).color(if to.is_some() { th.text } else { th.faint }).truncate());
        match to {
            Some(q) => e.cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.open(crate::app::View::Note(q.to_string()), false, tx)),
            None => e,
        }
    }))
}

pub fn other_side(s: &mut App, key: &str, tx: &mut Tx) {
    let Some(m) = def_of(s) else { return };
    let Some(to) = m.def.col(key).map(|c| c.str("from").to_string()) else { return };
    let tkey = format!("f:{to}");
    let Some(def) = file_text(s, &to).and_then(|t| load(s, &tkey, &t)) else { return s.say(tr("That database could not be opened"), tx) };
    let name = m.key.strip_prefix("f:").map_or(tr("Linked from"), |p| stem(p).trim_end_matches(".base")).to_string();
    if def.col(&name).is_some() {
        return s.say(trf("{} already shows \"{}\"", &[&stem(&to), &name]), tx);
    }
    let there = Me { key: tkey.clone(), def, i: 0, page: false };
    let mut order = cols(s, &there);
    order.push(format!("note.{name}"));
    let mut y = there.def.y.clone();
    y.at("mike", Y::M(Vec::new())).at("columns", Y::M(Vec::new())).put(&name, Some(map(&[("type", "back"), ("prop", key)])));
    let views = y.at("views", Y::L(Vec::new())).vec();
    if views.is_empty() {
        views.push(map(&[("type", "table"), ("name", tr("Table"))]));
    }
    views[0].put("order", Some(Y::L(order.into_iter().map(ys).collect())));
    let here = std::mem::replace(&mut s.db_on, tkey);
    store(s, &y, 0, tx);
    s.db_on = here;
    s.say(trf("{} now shows these links in \"{}\"", &[&stem(&to).trim_end_matches(".base"), &name]), tx);
}

pub fn tree(ids: &[u32], parent: impl Fn(u32) -> Option<u32>, folded: impl Fn(u32) -> bool) -> Vec<(u32, u16, bool)> {
    let here: HashSet<u32> = ids.iter().copied().collect();
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut roots = Vec::new();
    for id in ids {
        match parent(*id).filter(|p| p != id && here.contains(p)) {
            Some(p) => kids.entry(p).or_default().push(*id),
            None => roots.push(*id),
        }
    }
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for root in roots.iter().chain(ids) {
        let mut stack = vec![(*root, 0u16, true)];
        while let Some((id, depth, open)) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let under = kids.get(&id).map(Vec::as_slice).unwrap_or_default();
            if open {
                out.push((id, depth, !under.is_empty()));
            }
            let show = open && !folded(id);
            stack.extend(under.iter().rev().map(|k| (*k, depth + 1, show)));
        }
    }
    out
}

fn finished(n: &Note) -> bool {
    ["status", "done"].iter().any(|k| n.prop(k).is_some_and(base::done))
}

pub fn blockers(a: &App, d: &Def, id: u32) -> Vec<u32> {
    let k = d.named("blocked");
    if k.is_empty() {
        return Vec::new();
    }
    let mut v = base::At { ix: &a.ix, n: &a.ix.notes[id as usize], id, def: d, deep: 0 }.related(k);
    v.retain(|i| *i != id);
    v
}

pub fn waiting_on(a: &App, d: &Def, id: u32) -> Vec<u32> {
    let mut v = blockers(a, d, id);
    v.retain(|i| !finished(&a.ix.notes[*i as usize]));
    v
}

pub fn link_to(a: &App, path: &str) -> Val {
    Val::List(vec![format!("[[{}]]", a.ix.link_name(path))])
}

pub fn switch_link(s: &mut App, tx: &mut Tx, what: &str, key: &str) {
    amend(s, tx, |y, _| {
        let m = y.at("mike", Y::M(Vec::new()));
        if m.get(what).is_some() {
            return m.put(what, None);
        }
        m.put(what, Some(ys(key)));
        let c = m.at("columns", Y::M(Vec::new()));
        if c.get(key).is_none() {
            c.put(key, Some(map(&[("type", "relation"), ("from", "self")])));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_items_nest_fold_and_survive_loops() {
        let up = |i: u32| match i {
            2 => Some(1),
            3 => Some(2),
            4 => Some(9),
            5 => Some(6),
            6 => Some(5),
            _ => None,
        };
        let ids = [1, 2, 3, 4, 5, 6];
        assert_eq!(tree(&ids, up, |_| false), [(1, 0, true), (2, 1, true), (3, 2, false), (4, 0, false), (5, 0, true), (6, 1, true)]);
        assert_eq!(tree(&ids, up, |i| i == 1), [(1, 0, true), (4, 0, false), (5, 0, true), (6, 1, true)]);
    }

    #[test]
    fn ids_are_never_reused() {
        let (a, b) = (Val::Num(4.0), Val::Num(2.0));
        assert_eq!(next_id([Some(&a), None, Some(&b)].into_iter(), 1), 5);
        assert_eq!(next_id([Some(&b)].into_iter(), 9), 9);
        assert_eq!(next_id(std::iter::empty(), 0), 1);
    }
}
