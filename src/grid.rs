use std::rc::Rc;
use std::sync::Arc;

use jiff::ToSpan;
use rune::{Cursor, DragPayload, El, Key, KeyEvent, ScrollSpec, SurfaceFit, TextEdit, Tx, col, el, row, spacer, text, text_input};

use crate::lang::{date, tr, trf, trn};
use crate::app::{App, Ask, Menu, MenuItem, View, cap, clean, mi, prop_icon, today};
use crate::base::{self, At, Def, Y, map, num, rows, s as ys, total};
use crate::block::{check, icon_btn, note_icon, seg};
use crate::note::{Val, date_in, dir, join, stem};
use crate::theme::{SMALL, SMALL_M, UI, UI_R, Wt, ts};
use crate::vault::{Cmd, hash};

pub const KINDS: [(&str, &str, &str); 8] = [("form", "Form", "edit-value"), ("table", "Table", "table"), ("board", "Board", "board"), ("cards", "Gallery", "gallery"), ("list", "List", "bullets"), ("calendar", "Calendar", "date"), ("timeline", "Timeline", "line-down"), ("chart", "Chart", "chart")];
pub const CALCS: [(&str, &str); 7] = [("count", "Count"), ("sum", "Sum"), ("average", "Average"), ("min", "Smallest"), ("max", "Largest"), ("list", "List"), ("done", "Percent done")];
pub const ADD: [(&str, &str, &str, &str); 6] = [("relation", "Relation", "link", ""), ("rollup", "Rollup", "math", ""), ("text", "Text", "text", ""), ("created", "Created time", "sort-created", "Created"), ("edited", "Edited time", "sort-edited", "Edited"), ("id", "ID", "props", "ID")];
pub const SUMS: [&str; 9] = ["Sum", "Average", "Median", "Min", "Max", "Filled", "Empty", "Unique", "Checked"];

#[derive(Clone)]
pub struct Me {
    pub key: String,
    pub def: Rc<Def>,
    pub i: usize,
    pub page: bool,
}

pub fn load(a: &App, key: &str, t: &str) -> Option<Rc<Def>> {
    a.db_text.borrow_mut().insert(key.into(), t.into());
    let h = hash(t);
    if let Some(d) = a.db_defs.borrow().get(&h) {
        return d.clone();
    }
    let d = Def::new(t).map(Rc::new);
    a.db_defs.borrow_mut().insert(h, d.clone());
    d
}

pub fn file_text(a: &App, p: &str) -> Option<String> {
    if let Some(t) = a.db_text.borrow().get(&format!("f:{p}")) {
        return Some(t.clone());
    }
    std::fs::read_to_string(a.root.as_ref()?.join(p)).ok()
}

pub fn page(a: &App, p: &str) -> El {
    let key = format!("f:{p}");
    let Some(t) = file_text(a, p) else { return broken(a, tr("This database could not be opened.")) };
    let Some(d) = load(a, &key, &t) else { return broken(a, tr("Mike can't read this database file. Nothing in it was changed.")) };
    let i = a.db_cur.get(&key).copied().unwrap_or(0).min(d.looks.len() - 1);
    let me = Me { key, def: d, i, page: true };
    let name = stem(p).trim_end_matches(".base").to_string();
    let head = row().w_full().gap(12.0).center_y().child(el().size(44.0, 44.0).radius(13.0).center().fill(a.th.label("violet").0).child(a.th.ic("database", 24.0))).child(text(name).font(ts(26.0, 34.0, 600.0).tracking(-0.5)).color(a.th.text).truncate());
    col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).px(24.0).pt(6.0).gap(16.0).child(head).child(tools(a, &me)).child(body(a, &me))
}

fn broken(a: &App, t: &str) -> El {
    row().w_full().px(14.0).py(12.0).gap(10.0).radius(12.0).fill(a.th.label("amber").0).center_y().child(a.th.ic("warning", 18.0)).child(text(t.to_string()).font(UI).color(a.th.label("amber").1).wrap())
}

pub fn inline(a: &App, t: &str, note: &str) -> El {
    let key = format!("b:{note}|{:x}", hash(t));
    let Some(d) = load(a, &key, t) else { return broken(a, tr("Mike can't read this database block.")) };
    let i = a.db_cur.get(&key).copied().unwrap_or(0).min(d.looks.len() - 1);
    let me = Me { key, def: d, i, page: false };
    col().w_full().gap(12.0).child(tools(a, &me)).child(body(a, &me))
}

pub fn embed(a: &App, p: &str) -> El {
    let key = format!("f:{p}");
    let Some(d) = file_text(a, p).and_then(|t| load(a, &key, &t)) else { return broken(a, tr("This database could not be opened.")) };
    let i = a.db_cur.get(&key).copied().unwrap_or(0).min(d.looks.len() - 1);
    let q = p.to_string();
    let me = Me { key, def: d, i, page: false };
    let name = row().key(format!("dbo{}", hash(p))).role("link").label(stem(p).to_string()).gap(8.0).h(28.0).center_y().cursor(Cursor::Pointer).child(a.th.ic("database", 18.0)).child(text(stem(p).trim_end_matches(".base").to_string()).font(UI).color(a.th.text)).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::File(q.clone()), false, tx));
    col().w_full().gap(10.0).child(name).child(tools(a, &me)).child(body(a, &me))
}

fn tools(a: &App, m: &Me) -> El {
    let th = &a.th;
    let k = hash(&m.key);
    let items: Vec<(&str, bool)> = m.def.looks.iter().enumerate().map(|(i, l)| (l.name.as_str(), i == m.i)).collect();
    let key = m.key.clone();
    let mut r = row().w_full().gap(8.0).center_y().flex_wrap().child(seg(
        a,
        &items,
        move |s, i, _| {
            s.db_cur.insert(key.clone(), i);
        },
        &format!("dbv{k:x}"),
    ));
    r = r.child(press(m, icon_btn(a, "add", tr("Add a view"), &format!("dbadd{k:x}")), "views"));
    r = r.child(spacer());
    if !a.db_sel.is_empty() && m.page {
        let n = a.db_sel.len();
        r = r.child(text(trn(n, "{} selected", "{} selected in all")).font(SMALL_M).color(th.mut_));
        r = r.child(press(m, tool(a, "props", tr("Set"), &format!("dbset{k:x}")), "bulk")).child(press(m, tool(a, "to-trash", tr("Trash"), &format!("dbdel{k:x}")), "trash")).child(icon_btn(a, "close", tr("Clear selection"), "dbclr").on_press(|s: &mut App| s.db_sel.clear()));
        return r;
    }
    let l = &m.def.looks[m.i];
    let f = m.def.y.get("views").and_then(|v| if let Y::L(v) = v { v.get(m.i) } else { None }).map_or(0, |v| flat(v).len());
    r = r.child(press(m, tool(a, "filter", &if f > 0 { trf("Filter {}", &[&f]) } else { tr("Filter").into() }, &format!("dbf{k:x}")), "filter"));
    r = r.child(press(m, tool(a, "sort", &if l.sort.is_empty() { tr("Sort").into() } else { trf("Sort {}", &[&l.sort.len()]) }, &format!("dbs{k:x}")), "sorts"));
    r = r.child(press(m, icon_btn(a, "more", tr("View options"), &format!("dbm{k:x}")), "more"));
    let part = |key: String, label: &str| row().key(key).role("button").label(label.to_string()).h(34.0).gap(8.0).center().cursor(Cursor::Pointer).fill(th.acc).hover_fill(th.acc.mix(th.panel, 0.12));
    let main = part(format!("dbn{k:x}"), tr("New")).px(14.0).corners([10.0, 0.0, 0.0, 10.0]).child(th.icm("add", 14.0, th.onacc)).child(text(tr("New")).font(UI).color(th.onacc));
    let more = part(format!("dbt{k:x}"), tr("Templates")).w(30.0).corners([0.0, 10.0, 10.0, 0.0]).child(th.icm("down", 12.0, th.onacc));
    r.child(row().gap(1.0).child(press(m, main, "new")).child(press(m, more, "tmenu")))
}

fn tool(a: &App, icon: &str, t: &str, key: &str) -> El {
    let th = &a.th;
    row().key(key.to_string()).role("button").label(t.to_string()).h(34.0).px(13.0).gap(8.0).radius(10.0).center_y().cursor(Cursor::Pointer).fill(th.sunk).hover_fill(th.hover).child(th.ic(icon, 16.0)).child(text(t.to_string()).font(UI).color(th.text))
}

fn press(m: &Me, e: El, op: &str) -> El {
    let (k, op) = (m.key.clone(), op.to_string());
    e.on_press(move |s: &mut App, tx: &mut Tx| {
        s.db_on = k.clone();
        act(s, &op, tx);
    })
}

fn body(a: &App, m: &Me) -> El {
    let g = rows(a, &m.def, m.i);
    let mut c = col().w_full();
    if m.page {
        c = c.grow(1.0).flex_basis(0.0).min_h(0.0);
    }
    for b in &m.def.bad {
        c = c.child(row().w_full().pb(10.0).child(broken(a, &trf("Not understood, so it was left out: {}", &[&b]))));
    }
    let kind = m.def.looks[m.i].kind.as_str();
    c.child(match kind {
        "board" => board(a, m, &g),
        "cards" => deck(a, m, &g),
        "list" => list(a, m, &g),
        "calendar" => month(a, m, &g),
        "timeline" => line(a, m, &g),
        "chart" => chart(a, m, &g),
        "form" => scroll(m, crate::form::view(a, m)),
        _ => table(a, m, &g),
    })
}

pub fn cols(a: &App, m: &Me) -> Vec<String> {
    let l = &m.def.looks[m.i];
    if !l.cols.is_empty() {
        return l.cols.clone();
    }
    let mut v = vec!["file.name".to_string()];
    v.extend(known(a, m).into_iter().take(5));
    v
}

fn known(a: &App, m: &Me) -> Vec<String> {
    let mut n: Vec<(String, usize)> = Vec::new();
    for id in rows(a, &m.def, m.i).iter().flat_map(|g| &g.1).take(400) {
        for (k, _) in &a.ix.notes[*id as usize].props {
            if matches!(k.as_str(), "icon" | "cover" | "locked" | "title" | "order" | "position" | "cssclasses" | "aliases") {
                continue;
            }
            match n.iter_mut().find(|x| x.0 == *k) {
                Some(x) => x.1 += 1,
                None => n.push((k.clone(), 1)),
            }
        }
    }
    n.sort_by_key(|x| std::cmp::Reverse(x.1));
    n.into_iter().map(|x| format!("note.{}", x.0)).collect()
}

fn at<'a>(a: &'a App, m: &'a Me, id: u32) -> At<'a> {
    At { ix: &a.ix, n: &a.ix.notes[id as usize], id, def: &m.def, deep: 0 }
}

fn pretty(v: &Val) -> String {
    let t = v.show();
    if let Val::Text(s) = v
        && s.len() <= 19
        && let Some(d) = date_in(s).and_then(|d| d.parse::<jiff::civil::Date>().ok())
    {
        return date(&d.strftime("%-d %b %Y").to_string());
    }
    let t = t.replace("[[", "").replace("]]", "");
    t.rsplit_once('|').map_or(t.clone(), |x| if t.contains(", ") { t.clone() } else { x.1.into() })
}

pub fn pill(a: &App, s: &str) -> El {
    let (icon, mut bg, mut ic, mut fg) = a.th.status(s);
    if let Some((b, f)) = a.colour_of(s) {
        (bg, ic, fg) = (b, f, f);
    }
    row().h(28.0).shrink().min_w(0.0).radius(9.0).pl(8.0).pr(10.0).gap(6.0).center_y().fill(bg).child(a.th.icm(icon, 16.0, ic)).child(text(s.to_string()).font(SMALL_M.wt(600.0)).color(fg).truncate())
}

fn bars(a: &App, v: f64) -> El {
    let on = (v / 100.0 * 14.0).round().clamp(0.0, 14.0) as usize;
    let c = if v >= 100.0 { a.th.vivid(6) } else { a.th.vivid(4) };
    row().gap(3.0).children((0..14).map(|i| el().size(4.0, 14.0).radius(1.5).fill(if i < on { c } else { a.th.line })))
}

fn percent(p: &str, v: &Val) -> Option<f64> {
    let l = p.rsplit('.').next().unwrap_or(p).to_lowercase();
    if !l.contains("progress") && !v.show().ends_with('%') {
        return None;
    }
    num(v).map(|n| if n > 0.0 && n <= 1.0 && n.fract() != 0.0 { n * 100.0 } else { n })
}

fn value(a: &App, p: &str, v: &Val) -> El {
    let th = &a.th;
    if p == "note.status" && *v != Val::Null {
        return pill(a, &v.show());
    }
    if let Some(n) = percent(p, v) {
        return row().gap(9.0).center_y().child(bars(a, n)).child(text(format!("{}%", n.round())).font(SMALL).color(th.mut_));
    }
    match v {
        Val::Bool(b) => check(th, if *b { b'x' } else { b' ' }),
        Val::List(l) => row().gap(5.0).min_w(0.0).children(l.iter().take(4).map(|x| {
            let (bg, fg) = a.colour_of(x).unwrap_or((th.sunk, th.mut_));
            row().h(24.0).px(8.0).radius(7.0).center_y().fill(bg).child(text(pretty(&Val::Text(x.clone()))).font(SMALL_M).color(fg).truncate())
        })),
        _ => text(pretty(v)).font(UI_R).color(th.mut_).truncate(),
    }
}

fn cell(a: &App, m: &Me, id: u32, p: &str, w: f32) -> El {
    let n = &a.ix.notes[id as usize];
    let v = at(a, m, id).prop(p);
    let base = row().key(format!("c{}|{p}", n.path)).flex_basis(w).grow(w).min_w(0.0).h(43.0).pr(14.0).center_y();
    if let Some(k) = p.strip_prefix("note.").filter(|_| matches!(m.def.kind(p), "relation" | "back")) {
        let pills = crate::rel::pills(a, &n.path, p, v.items());
        if m.def.kind(p) == "back" {
            return base.child(pills);
        }
        let from = m.def.col(p).map_or("", |c| c.str("from")).to_string();
        let (q, k, me) = (n.path.clone(), k.to_string(), m.key.clone());
        return base.role("button").label(trf("Choose {}", &[&cap(&k)])).cursor(Cursor::Pointer).child(pills).on_press(move |s: &mut App, tx: &mut Tx| {
            s.db_on = me.clone();
            crate::rel::pick(s, &q, &k, &from, tx);
        });
    }
    let Some(k) = p.strip_prefix("note.").map(str::to_string).filter(|_| !m.def.fixed(p)) else { return base.child(value(a, p, &m.def.dress(p, v))) };
    if let Some((_, _, e)) = a.prop_edit.as_ref().filter(|e| *e.0 == *n.path && e.1 == k) {
        let (q, k2) = (n.path.clone(), k.clone());
        return base.child(text_input(e, UI_R).key("cell").label(cap(&k)).single_line().color(a.th.text).w_full().h(30.0).px(8.0).radius(8.0).fill(a.th.raise).border(1.0, a.th.strong).on_edit_opt(|s: &mut App| s.prop_edit.as_mut().map(|e| &mut e.2)).on_input_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.prop_edit = None;
                true
            }
            Key::Enter | Key::Tab => {
                if let Some((_, _, e)) = s.prop_edit.take() {
                    put(s, &q, &k2, typed(&e.text), tx);
                }
                true
            }
            _ => false,
        }));
    }
    let q = n.path.clone();
    let me = m.key.clone();
    let id = format!("c{}|{p}", n.path);
    base.role("button").label(format!("{}: {}", cap(&k), v.show())).cursor(Cursor::Pointer).child(value(a, p, &v)).on_press(move |s: &mut App, tx: &mut Tx| {
        s.db_on = me.clone();
        if let Some((p, k, e)) = s.prop_edit.take() {
            put(s, &p, &k, typed(&e.text), tx);
        }
        if let Val::Bool(b) = v {
            return put(s, &q, &k, Some(Val::Bool(!b)), tx);
        }
        if k == "status" {
            let mut items: Vec<MenuItem> = seen(s, "status").into_iter().map(|x| mi("", &x, format!("db:cell|{q}|{k}|{x}"))).collect();
            items.push(mi("edit-value", tr("Type another"), format!("db:type|{q}|{k}")));
            items.push(mi("remove", tr("Clear"), format!("db:cell|{q}|{k}|")));
            s.menu = Some(Menu { key: Some(id.clone()), at: [0.0; 4], items, sel: 0 });
            return;
        }
        edit_cell(s, &q, &k, &v, tx);
    })
}

fn edit_cell(s: &mut App, p: &str, k: &str, v: &Val, tx: &mut Tx) {
    let mut e = TextEdit::new(v.items().join(", "));
    e.set_selection(0, e.text.len());
    s.prop_edit = Some((p.into(), k.into(), e));
    tx.focus_when_shown("cell", false);
}

pub fn typed(t: &str) -> Option<Val> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    if t.contains(", ") && !t.starts_with('[') {
        return Some(Val::List(t.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()));
    }
    Some(Val::parse(t))
}

pub fn seen(a: &App, k: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for x in a.ix.notes.iter().filter_map(|n| n.prop(k)).flat_map(Val::items) {
        if !x.is_empty() && !v.contains(&x) {
            v.push(x);
        }
    }
    v.truncate(12);
    v
}

fn put(s: &mut App, p: &str, k: &str, v: Option<Val>, tx: &mut Tx) {
    let v = match (v, s.ix.get(p).and_then(|n| n.prop(k))) {
        (Some(v @ (Val::Text(_) | Val::Num(_))), Some(Val::List(_))) => Some(Val::List(v.items())),
        (v, _) => v,
    };
    s.set_prop(p, k, v, tx);
    s.save(p);
}

fn open_on(e: El, p: Arc<str>) -> El {
    let q = p.clone();
    e.cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p.to_string()), false, tx)).on_middle_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(q.to_string()), true, tx))
}

fn mark(a: &App, d: &Def, id: u32) -> Option<El> {
    let on = crate::rel::waiting_on(a, d, id);
    let names: Vec<String> = on.iter().map(|i| a.name_of(&a.ix.notes[*i as usize])).collect();
    (!on.is_empty()).then(|| el().key(format!("wait{id}")).role("img").label(tr("Blocked")).help(trf("Blocked by {}", &[&names.join(", ")])).child(a.th.icm("blocked", 14.0, a.th.label("red").1)))
}

fn name(a: &App, d: &Def, id: u32, w: f32) -> El {
    let n = &a.ix.notes[id as usize];
    let mut b = row().key(format!("n{}", n.path)).role("link").label(a.name_of(n)).flex_basis(w).grow(w).min_w(0.0).h(43.0).gap(10.0).pr(14.0).center_y().child(note_icon(a, &a.icon_of(n), 18.0)).child(text(a.name_of(n)).font(UI).color(a.th.text).truncate());
    if let Some(x) = mark(a, d, id) {
        b = b.child(x);
    }
    open_on(b, n.path.clone())
}

fn nest(a: &App, m: &Me, id: u32, depth: u16, kids: bool, w: f32) -> El {
    let th = &a.th;
    let p = a.ix.notes[id as usize].path.clone();
    let mut r = row().flex_basis(w).grow(w).min_w(0.0).h(43.0).pr(8.0).gap(4.0).center_y().child(el().w(depth as f32 * 22.0));
    r = r.child(if kids {
        let open = !a.db_fold.contains(&p);
        let q = p.clone();
        el().key(format!("fold{p}")).role("button").label(if open { tr("Fold") } else { tr("Unfold") }).size(18.0, 18.0).radius(5.0).center().hover_fill(th.hover).cursor(Cursor::Pointer).child(th.icm(if open { "down" } else { "right" }, 11.0, th.mut_)).on_press(move |s: &mut App| {
            if !s.db_fold.remove(&q) {
                s.db_fold.insert(q.clone());
            }
        })
    } else {
        el().w(18.0)
    });
    let add = icon_btn(a, "add", tr("Add sub-item"), &format!("sub{p}")).group_opacity(0.0, 1.0);
    r.child(name(a, &m.def, id, w).flex_basis(0.0).grow(1.0).pr(4.0)).child(press(m, add, &format!("sub|{p}")))
}

fn parent_of(a: &App, d: &Def, id: u32) -> Option<u32> {
    let x = At { ix: &a.ix, n: &a.ix.notes[id as usize], id, def: d, deep: 0 };
    x.related(d.named("parent")).first().copied()
}

fn wide(d: &Def, p: &str) -> f32 {
    match p {
        _ if matches!(d.kind(p), "relation" | "back") => 240.0,
        "file.name" | "file.basename" => 260.0,
        "note.progress" => 180.0,
        _ => 140.0,
    }
}

fn add_row(a: &App, m: &Me, g: &str) -> El {
    let k = format!("nr{}{g}", hash(&m.key));
    press(m, row().key(k).role("button").label(tr("New row")).h(44.0).px(4.0).gap(12.0).center_y().cursor(Cursor::Pointer).child(a.th.icm("add", 14.0, a.th.mut_)).child(text(tr("New row")).font(UI_R).color(a.th.mut_)), &format!("new|{g}"))
}

fn table(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    let cs = cols(a, m);
    let l = &m.def.looks[m.i];
    let wide_ = 44.0 + 40.0 + cs.iter().map(|c| wide(&m.def, c)).sum::<f32>();
    let mut head = row().w_full().h(40.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(el().w(40.0));
    for c in &cs {
        let up = l.sort.iter().find(|s| s.0 == *c).map(|s| if s.1 { "down" } else { "up" });
        let mut e = row().key(format!("h{}{c}", hash(&m.key))).role("button").label(m.def.label(c)).flex_basis(wide(&m.def, c)).grow(wide(&m.def, c)).min_w(0.0).h(40.0).pr(14.0).gap(6.0).center_y().cursor(Cursor::Pointer).child(text(m.def.label(c)).font(SMALL_M).color(th.mut_).truncate());
        if let Some(d) = up {
            e = e.child(th.icm(if d == "up" { "line-up" } else { "line-down" }, 13.0, th.mut_));
        }
        head = head.child(press(m, e, &format!("col|{c}")));
    }
    head = head.child(row().w(40.0).child(press(m, icon_btn(a, "add", tr("Add a column"), &format!("hc{:x}", hash(&m.key))), "cols|hc")));
    let nested = !m.def.named("parent").is_empty();
    let mut flat: Vec<Option<(u32, u16, bool)>> = Vec::new();
    let mut tags: Vec<(usize, String, usize)> = Vec::new();
    for (k, v) in g.iter() {
        if l.group.is_some() {
            tags.push((flat.len(), k.clone(), v.len()));
            flat.push(None);
        }
        if nested {
            flat.extend(crate::rel::tree(v, |i| parent_of(a, &m.def, i), |i| a.db_fold.contains(&a.ix.notes[i as usize].path)).into_iter().map(Some));
        } else {
            flat.extend(v.iter().map(|x| Some((*x, 0, false))));
        }
    }
    let total_n = flat.len();
    let (me, cs2) = (m.clone(), cs.clone());
    let draw = move |a: &App, i: usize| -> El {
        let th = &a.th;
        let Some(Some((id, depth, kids))) = flat.get(i).copied() else {
            let Some(t) = tags.iter().find(|t| t.0 == i) else { return el() };
            let lab = if t.1.is_empty() { text(tr("Empty")).font(SMALL_M).color(th.mut_) } else { pill(a, &pretty(&Val::Text(t.1.clone()))) };
            return row().w_full().h(44.0).gap(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(lab).child(text(t.2.to_string()).font(SMALL).color(th.faint));
        };
        let Some(n) = a.ix.notes.get(id as usize) else { return el() };
        let on = a.db_sel.contains(&n.path);
        let p = n.path.clone();
        let mut r = row().w_full().h(44.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line);
        r = if on { r.fill(th.sunk) } else { r.hover_fill(th.sunk.alpha(0.5)) };
        if nested {
            let (path, key) = (n.path.clone(), me.key.clone());
            r = r.hover_group().on_secondary_press(move |s: &mut App, at, _| {
                s.db_on = key.clone();
                let items = vec![mi("open-tab", tr("Open"), format!("open:{path}")), mi("add", tr("Add sub-item"), format!("db:sub|{path}")), mi("moveto", tr("Choose parent"), format!("db:parent|{path}"))];
                s.menu = Some(Menu { key: None, at: [at.x, at.y, 1.0, 1.0], items, sel: 0 });
            });
        }
        r = r.child(row().w(40.0).pl(10.0).child(check(th, if on { b'x' } else { b' ' }).key(format!("s{p}")).role("checkbox").checked(on).label(trf("Select {}", &[&a.name_of(n)])).cursor(Cursor::Pointer).on_press(move |s: &mut App| {
            if !s.db_sel.remove(&p) {
                s.db_sel.insert(p.clone());
            }
        })));
        for c in &cs2 {
            let w = wide(&me.def, c);
            r = r.child(match c.as_str() {
                "file.name" | "file.basename" if nested => nest(a, &me, id, depth, kids, w),
                "file.name" | "file.basename" => name(a, &me.def, id, w),
                _ => cell(a, &me, id, c, w),
            });
        }
        r.child(el().w(40.0))
    };
    let mut foot = col().w_full();
    if !l.sums.is_empty() {
        let ids: Vec<u32> = g.iter().flat_map(|x| x.1.iter().copied()).collect();
        let mut r = row().w_full().h(40.0).center_y().child(el().w(40.0));
        for c in &cs {
            let e = row().flex_basis(wide(&m.def, c)).grow(wide(&m.def, c)).min_w(0.0).pr(14.0).gap(6.0).center_y();
            r = r.child(match l.sums.iter().find(|s| s.0 == *c) {
                Some((_, k)) => {
                    let v: Vec<Val> = ids.iter().map(|i| at(a, m, *i).prop(c)).collect();
                    e.child(text(tr(&cap(k)).to_string()).font(SMALL).color(th.faint)).child(text(pretty(&Val::Text(total(k, &v)))).font(SMALL_M).color(th.text))
                }
                None => e,
            });
        }
        foot = foot.child(r.child(el().w(40.0)));
    }
    if m.page {
        let last = m.clone();
        let list = col().w_full().virtual_rows::<App>(total_n + 1, 44.0, |_, i| std::borrow::Cow::Owned(format!("r{i}")), move |s, i| if i < total_n { draw(s, i) } else { add_row(s, &last, "") });
        let inner = col().w_full().min_w(wide_).grow(1.0).min_h(0.0).child(head).child(col().key(format!("db{}", hash(&m.key))).w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(list)).child(foot.pb(10.0));
        return row().key("dbx").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll_x().child(inner);
    }
    let mut c = col().w_full().min_w(wide_).child(head).children((0..total_n.min(100)).map(|i| draw(a, i)));
    if total_n > 100 {
        c = c.child(text(trf("{} more rows. Open the database to see them all.", &[&(total_n - 100)])).font(SMALL).color(th.faint).py(8.0));
    }
    row().key(format!("dbx{}", hash(&m.key))).w_full().scroll_x().child(c.child(add_row(a, m, "")).child(foot))
}

fn picture(a: &App, m: &Me, id: u32) -> Option<El> {
    let v = m.def.y.list("views").get(m.i).map(|v| v.str("image").to_string()).filter(|x| !x.is_empty());
    let t = at(a, m, id).prop(&base::full(v.as_deref().unwrap_or("cover"))).show();
    let t = t.trim().trim_start_matches('!').trim_start_matches("[[").trim_end_matches("]]").split('|').next()?.to_string();
    if t.is_empty() {
        return None;
    }
    let src = if t.starts_with("http") {
        t
    } else {
        let crate::note::Hit::File(f) = a.ix.find(&a.ix.notes[id as usize].path, &t, false)? else { return None };
        a.ix.files[f as usize].to_string()
    };
    let i = a.image(&src).filter(|i| i.is_ready())?;
    Some(el().w_full().h(130.0).radius(10.0).clip_rounded(10.0).pixels_fit(i.pixels(), SurfaceFit::Fill))
}

fn card(a: &App, m: &Me, id: u32, cs: &[String], group: &str) -> El {
    let th = &a.th;
    let n = &a.ix.notes[id as usize];
    let x = at(a, m, id);
    let ic = a.icon_of(n);
    let mut c = col().key(format!("k{}{group}", n.path)).role("button").label(a.name_of(n)).w_full().padding(14.0).gap(10.0).radius(14.0).border(1.0, th.line).fill(th.panel).hover_fill(th.raise.alpha(0.6));
    c = match picture(a, m, id) {
        Some(p) => c.child(p),
        None => c.child(el().size(34.0, 34.0).radius(10.0).center().fill(th.sunk).child(note_icon(a, &ic, 20.0))),
    };
    let title = text(a.name_of(n)).font(ts(15.0, 22.0, 500.0)).color(th.text).max_lines(2);
    c = c.child(match mark(a, &m.def, id) {
        Some(x) => row().w_full().gap(8.0).center_y().child(title.grow(1.0).min_w(0.0)).child(x),
        None => title,
    });
    let mut b = col().w_full().px(12.0).py(8.0).gap(8.0).radius(9.0).fill(th.sunk.alpha(0.7));
    let mut some = false;
    let mut pc = None;
    for p in cs {
        let v = m.def.dress(p, x.prop(p));
        if v == Val::Null || p == "file.name" || m.def.looks[m.i].group.as_ref().is_some_and(|g| g.0 == *p) {
            continue;
        }
        if let Some(v) = percent(p, &v) {
            pc = Some(v);
            continue;
        }
        some = true;
        let k = p.rsplit('.').next().unwrap_or(p);
        b = b.child(row().w_full().gap(8.0).center_y().child(th.icm(prop_icon(k, Some(&v)), 15.0, th.icon)).child(text(m.def.label(p)).font(SMALL).color(th.mut_).truncate().w(76.0)).child(row().grow(1.0).min_w(0.0).child(match &v {
            Val::Bool(_) => value(a, p, &v),
            _ if p == "note.status" => value(a, p, &v),
            _ => text(pretty(&v)).font(SMALL_M).color(th.text).truncate(),
        })));
    }
    if some {
        c = c.child(b);
    }
    if let Some(v) = pc {
        c = c.child(row().gap(8.0).center_y().child(bars(a, v)).child(text(format!("{}%", v.round())).font(SMALL).color(th.mut_)));
    }
    let from: (String, String) = (n.path.to_string(), group.into());
    open_on(c, n.path.clone()).draggable(move |_: &App| Some(DragPayload::new(from.clone())))
}

fn scroll(m: &Me, c: El) -> El {
    if m.page { col().key(format!("db{}", hash(&m.key))).w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(c.pb(40.0)) } else { c }
}

fn need(a: &App, m: &Me, t: &str, op: &str, b: &str) -> El {
    col().w_full().py(48.0).gap(12.0).center().child(text(t.to_string()).font(UI_R).color(a.th.mut_)).child(press(m, tool(a, "props", b, &format!("dbneed{}", hash(&m.key))), op))
}

fn board(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    let Some((p, _)) = &m.def.looks[m.i].group else { return need(a, m, tr("A board needs a property to make its columns from."), "groups", tr("Choose a property")) };
    let cs = cols(a, m);
    let mut r = row().gap(20.0).min_w(g.len() as f32 * 280.0 + 44.0).w_full();
    for (k, ids) in g.iter() {
        let lab = if k.is_empty() { row().h(26.0).center_y().child(text(trf("No {}", &[&m.def.label(p).to_lowercase()])).font(SMALL_M).color(th.mut_)) } else { pill(a, &pretty(&Val::Text(k.clone()))) };
        let head = row().w_full().h(32.0).gap(8.0).center_y().child(lab).child(text(ids.len().to_string()).font(UI_R).color(th.mut_)).child(spacer()).child(press(m, icon_btn(a, "add", &format!("New in {}", if k.is_empty() { tr("this column") } else { k }), &format!("bn{}{k}", hash(&m.key))), &format!("new|{k}")));
        let (to, pk) = (k.clone(), p.strip_prefix("note.").filter(|_| !m.def.fixed(p)).map(str::to_string));
        let c = col().key(format!("bc{}{k}", hash(&m.key))).flex_basis(260.0).grow(1.0).min_w(240.0).min_h(220.0).gap(12.0).child(head).children(ids.iter().take(200).map(|i| card(a, m, *i, &cs, k)));
        r = r.child(c.on_payload_drop_as(move |s: &mut App, f: &(String, String), _, tx: &mut Tx| {
            let Some(pk) = &pk else { return s.say(tr("This column is worked out by a formula, so cards can't be moved"), tx) };
            if f.1 == to {
                return;
            }
            let v = match s.ix.get(&f.0).and_then(|n| n.prop(pk)) {
                Some(Val::List(l)) => {
                    let mut l: Vec<String> = l.iter().filter(|x| **x != f.1 && **x != to).cloned().collect();
                    if !to.is_empty() {
                        l.push(to.clone());
                    }
                    (!l.is_empty()).then_some(Val::List(l))
                }
                _ => (!to.is_empty()).then(|| Val::parse(&to)),
            };
            put(s, &f.0, pk, v, tx);
        }));
    }
    r = r.child(press(m, icon_btn(a, "add", tr("Add a column"), &format!("bcol{}", hash(&m.key))), "column"));
    let x = row().key(format!("bx{}", hash(&m.key))).w_full().scroll_x().child(r);
    scroll(m, x)
}

fn deck(a: &App, m: &Me, g: &base::Groups) -> El {
    let cs = cols(a, m);
    let mut c = col().w_full().gap(16.0);
    for (k, ids) in g.iter() {
        if m.def.looks[m.i].group.is_some() {
            c = c.child(row().child(if k.is_empty() { text(tr("Empty")).font(SMALL_M).color(a.th.mut_) } else { pill(a, k) }));
        }
        c = c.child(row().w_full().gap(14.0).flex_wrap().children(ids.iter().take(300).map(|i| el().flex_basis(230.0).grow(1.0).min_w(210.0).max_w(340.0).child(card(a, m, *i, &cs, k)))).children((0..6).map(|_| el().flex_basis(230.0).grow(1.0).min_w(210.0).max_w(340.0))));
    }
    scroll(m, c)
}

fn list(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    let mut cs = cols(a, m);
    cs.retain(|p| p != "file.name" && g.iter().flat_map(|x| &x.1).any(|i| at(a, m, *i).prop(p) != Val::Null));
    cs.truncate(4);
    let mut c = col().w_full();
    if !m.page {
        let label = |p: &str| text(m.def.label(p)).font(SMALL_M).color(th.mut_).truncate();
        let mut head = row().w_full().h(32.0).px(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(row().w(300.0).shrink().min_w(120.0).child(label("file.name")));
        for p in &cs {
            head = head.child(row().w(wide(&m.def, p) + 20.0).shrink().min_w(0.0).pr(14.0).child(label(p)));
        }
        c = c.child(head);
    }
    for (k, ids) in g.iter() {
        if m.def.looks[m.i].group.is_some() {
            c = c.child(row().pt(12.0).pb(4.0).child(if k.is_empty() { text(tr("Empty")).font(SMALL_M).color(th.mut_) } else { pill(a, k) }));
        }
        for i in ids.iter().take(500) {
            let mut r = row().w_full().h(44.0).px(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).hover_fill(th.sunk.alpha(0.5)).child(row().w(300.0).shrink().min_w(120.0).child(name(a, &m.def, *i, 280.0)));
            for p in &cs {
                r = r.child(row().w(wide(&m.def, p) + 20.0).shrink().min_w(0.0).pr(14.0).center_y().child(value(a, p, &m.def.dress(p, at(a, m, *i).prop(p)))));
            }
            c = c.child(r);
        }
    }
    scroll(m, c.child(row().px(8.0).child(add_row(a, m, ""))))
}

fn date_prop(a: &App, m: &Me, k: &str, not: Option<&str>) -> Option<String> {
    let set = m.def.y.list("views").get(m.i).map(|v| v.str(k).to_string()).unwrap_or_default();
    if !set.is_empty() {
        return Some(base::full(&set));
    }
    let r = rows(a, &m.def, m.i);
    let ids: Vec<u32> = r.iter().flat_map(|g| g.1.iter().copied()).take(200).collect();
    known(a, m).into_iter().filter(|p| Some(p.as_str()) != not).find(|p| ids.iter().any(|i| at(a, m, *i).prop(p).show().get(..10).is_some_and(|t| date_in(t).is_some())))
}

fn day(v: &Val) -> Option<jiff::civil::Date> {
    v.show().get(..10)?.parse().ok()
}

pub fn nav(a: &App, t: String) -> El {
    let go = |n: i32| move |s: &mut App| s.db_month += n;
    row().w_full().h(40.0).gap(4.0).center_y().child(text(t).font(ts(16.0, 24.0, 600.0)).color(a.th.text)).child(spacer()).child(icon_btn(a, "back", tr("Earlier"), "mprev").on_press(go(-1))).child(row().key("mnow").role("button").label(tr("Today")).h(32.0).px(10.0).radius(9.0).center_y().cursor(Cursor::Pointer).hover_fill(a.th.hover).child(text(tr("Today")).font(UI).color(a.th.text)).on_press(|s: &mut App| s.db_month = 0)).child(icon_btn(a, "forward", tr("Later"), "mnext").on_press(go(1)))
}

pub fn first(a: &App) -> jiff::civil::Date {
    let t = today().first_of_month();
    t.checked_add(a.db_month.clamp(-12000, 12000).months()).unwrap_or(t)
}

fn month(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    let p = date_prop(a, m, "date", None).unwrap_or_else(|| "note.date".into());
    let f = first(a);
    let start = f.checked_sub((f.weekday().to_monday_zero_offset() as i32).days()).unwrap_or(f);
    let mut by: std::collections::HashMap<jiff::civil::Date, Vec<u32>> = std::collections::HashMap::new();
    for id in g.iter().flat_map(|x| &x.1) {
        if let Some(d) = day(&at(a, m, *id).prop(&p)) {
            let v = by.entry(d).or_default();
            if !v.contains(id) {
                v.push(*id);
            }
        }
    }
    let mut c = col().w_full().radius(12.0).border(1.0, th.line).clip_rounded(12.0);
    c = c.child(row().w_full().h(32.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line).children([tr("Mon"), tr("Tue"), tr("Wed"), tr("Thu"), tr("Fri"), tr("Sat"), tr("Sun")].map(|d| row().flex_basis(0.0).grow(1.0).h(32.0).px(10.0).center_y().child(text(d).font(SMALL_M).color(th.mut_)))));
    let weeks = if start.checked_add(35.days()).is_ok_and(|d| d.first_of_month() == f) { 6 } else { 5 };
    for w in 0..weeks {
        let mut r = row().w_full().min_h(if m.page { 104.0 } else { 84.0 }).border_sides([0.0, 0.0, if w + 1 < weeks { 1.0 } else { 0.0 }, 0.0], th.line);
        for i in 0..7 {
            let d = start.checked_add((w * 7 + i).days()).unwrap_or(start);
            let mine = d.month() == f.month();
            let num_ = text(d.day().to_string()).font(SMALL_M).color(if d == today() { th.onacc } else if mine { th.text } else { th.faint });
            let mut num_ = row().size(24.0, 24.0).radius(12.0).center().child(num_);
            if d == today() {
                num_ = num_.fill(th.acc);
            }
            let mut b = col().key(format!("d{}{d}", hash(&m.key))).flex_basis(0.0).grow(1.0).min_w(0.0).padding(5.0).gap(3.0).border_sides([0.0, if i < 6 { 1.0 } else { 0.0 }, 0.0, 0.0], th.line).role("button").label(trf("New on {}", &[&d])).hover_fill(th.sunk.alpha(0.5)).child(num_);
            let v = by.get(&d).map(Vec::as_slice).unwrap_or_default();
            for id in v.iter().take(3) {
                let n = &a.ix.notes[*id as usize];
                let from: (String, String) = (n.path.to_string(), String::new());
                let (bg, fg) = n.prop("status").map_or(th.label("grey"), |s| { let (_, bg, _, fg) = th.status(&s.show()); (bg, fg) });
                b = b.child(open_on(row().key(format!("e{}{d}", n.path)).role("link").label(a.name_of(n)).w_full().h(24.0).px(6.0).gap(5.0).radius(7.0).center_y().fill(bg).child(note_icon(a, &a.icon_of(n), 14.0)).child(text(a.name_of(n)).font(SMALL).color(fg).truncate()), n.path.clone()).draggable(move |_: &App| Some(DragPayload::new(from.clone()))));
            }
            if v.len() > 3 {
                b = b.child(text(trn(v.len() - 3, "{} more", "{} more in all")).font(SMALL).color(th.faint).px(6.0));
            }
            let k = p.strip_prefix("note.").filter(|_| !m.def.fixed(&p)).map(str::to_string);
            r = r.child(press(m, b, &format!("newon|{p}|{d}")).on_payload_drop_as(move |s: &mut App, x: &(String, String), _, tx: &mut Tx| {
                if let Some(k) = &k {
                    let old = s.ix.get(&x.0).and_then(|n| n.prop(k)).map(Val::show).unwrap_or_default();
                    put(s, &x.0, k, Some(Val::Text(format!("{d}{}", old.get(10..).unwrap_or("")))), tx);
                }
            }));
        }
        c = c.child(r);
    }
    let label = date(&f.strftime("%B %Y").to_string());
    scroll(m, col().w_full().gap(8.0).child(nav(a, label)).child(c))
}

fn line(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    let Some(p) = date_prop(a, m, "start", None).or_else(|| date_prop(a, m, "date", None)) else { return need(a, m, tr("A timeline needs a date property on its notes."), "dates", tr("Choose a date")) };
    let q = date_prop(a, m, "end", Some(&p));
    let f = first(a);
    let n = f.days_in_month() as i32;
    let end = f.last_of_month();
    let frac = |d: jiff::civil::Date| (d - f).get_days() as f32 / n as f32;
    let mut c = col().w_full().radius(12.0).border(1.0, th.line).clip_rounded(12.0);
    let days = row().grow(1.0).children((1..=n).map(|d| {
        let now = f.year() == today().year() && f.month() == today().month() && d == today().day() as i32;
        row().flex_basis(0.0).grow(1.0).h(32.0).center().fill(if now { th.sunk } else { th.sunk.alpha(0.0) }).child(text(if d % 2 == 1 { d.to_string() } else { String::new() }).font(SMALL).color(if now { th.text } else { th.faint }))
    }));
    c = c.child(row().w_full().h(32.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(el().w(200.0)).child(days));
    let mut body = col().w_full();
    let mut spans: Vec<(u32, f32, f32)> = Vec::new();
    for id in g.iter().flat_map(|x| &x.1).take(300) {
        let x = at(a, m, *id);
        let Some(s) = day(&x.prop(&p)) else { continue };
        let e = q.as_ref().and_then(|q| day(&x.prop(q))).filter(|e| *e >= s).unwrap_or(s);
        if e < f || s > end {
            continue;
        }
        let note = &a.ix.notes[*id as usize];
        let (l, r) = (frac(s.max(f)), frac(e.min(end)) + 1.0 / n as f32);
        spans.push((*id, l, r));
        let (bg, fg) = note.prop("status").map_or(th.label("blue"), |s| { let (_, bg, _, fg) = th.status(&s.show()); (bg, fg) });
        let bar = row().key(format!("t{}", note.path)).role("link").label(a.name_of(note)).left_frac(l).w_frac(r - l).h(26.0).px(8.0).radius(8.0).center_y().fill(bg).child(if r - l > 0.12 { text(a.name_of(note)).font(SMALL_M).color(fg).truncate() } else { el() });
        body = body.child(row().w_full().h(42.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(row().w(200.0).pl(12.0).child(name(a, &m.def, *id, 180.0))).child(row().grow(1.0).h(26.0).child(open_on(bar, note.path.clone()))));
    }
    if spans.is_empty() {
        c = c.child(row().w_full().h(64.0).center().child(text(tr("Nothing falls in this month")).font(UI_R).color(th.faint)));
    } else {
        c = c.child(body.child(arrows(a, &m.def, &spans)));
    }
    scroll(m, col().w_full().gap(8.0).child(nav(a, date(&f.strftime("%B %Y").to_string()))).child(c))
}

fn arrows(a: &App, d: &Def, spans: &[(u32, f32, f32)]) -> El {
    let mut area = el().grow(1.0).h_full();
    let mid = |row: usize| row as f32 * 42.0 + 20.0;
    for (to, (id, start, _)) in spans.iter().enumerate() {
        for on in crate::rel::blockers(a, d, *id) {
            let Some((from, (_, _, end))) = spans.iter().enumerate().find(|x| x.1.0 == on) else { continue };
            let late = *end > *start + 0.001;
            let c = if late { a.th.label("red").1 } else { a.th.icon };
            let (x, y, z) = (end.min(*start), mid(from), mid(to));
            let across = el().absolute(0.0, if late { z } else { y }).left_frac(x).w_frac((end - start).abs()).h(1.5).fill(c);
            let down = el().absolute(0.0, y.min(z)).left_frac(if late { *end } else { *start }).w(1.5).h((z - y).abs()).fill(c);
            let dot = el().absolute(-3.0, z - 2.5).left_frac(*start).size(6.0, 6.0).radius(3.0).fill(c);
            area = area.child(across).child(down).child(dot);
        }
    }
    row().absolute(0.0, 0.0).w_full().h_full().child(el().w(200.0)).child(area)
}

fn chart(a: &App, m: &Me, g: &base::Groups) -> El {
    let th = &a.th;
    if m.def.looks[m.i].group.is_none() {
        return need(a, m, tr("A chart needs a property to group its bars by."), "groups", tr("Choose a property"));
    }
    let sum = m.def.looks[m.i].sums.first();
    let v: Vec<(String, f64)> = g
        .iter()
        .map(|(k, ids)| {
            let n = match sum {
                Some((p, how)) => total(how, &ids.iter().map(|i| at(a, m, *i).prop(p)).collect::<Vec<_>>()).parse().unwrap_or(0.0),
                None => ids.len() as f64,
            };
            (if k.is_empty() { tr("Empty").into() } else { pretty(&Val::Text(k.clone())) }, n)
        })
        .collect();
    let top = v.iter().map(|x| x.1).fold(0.0, f64::max).max(1e-9);
    let what = sum.map_or(tr("Number of notes").to_string(), |(p, how)| trf("{} of {}", &[&tr(&cap(how)), &m.def.label(p).to_lowercase()]));
    let mut c = col().w_full().max_w(820.0).gap(10.0).child(text(what).font(SMALL_M).color(th.mut_));
    for (i, (k, n)) in v.iter().enumerate() {
        c = c.child(row().w_full().h(34.0).gap(14.0).center_y().child(text(k.clone()).font(UI_R).color(th.text).truncate().w(150.0)).child(row().grow(1.0).h(24.0).child(el().w_frac((n / top).max(0.004) as f32).h(24.0).radius(7.0).fill(th.vivid(i as u8 % 8)))).child(text(((n * 100.0).round() / 100.0).to_string()).font(UI).color(th.text).w(64.0)));
    }
    scroll(m, c)
}

fn flat(v: &Y) -> Vec<String> {
    match v.get("filters") {
        Some(Y::S(t)) if !t.is_empty() => vec![t.clone()],
        Some(m) => m.list("and").iter().filter_map(|x| if let Y::S(t) = x { Some(t.clone()) } else { None }).collect(),
        None => Vec::new(),
    }
}

fn say(t: &str) -> String {
    let t = t.replace("note.", "").replace("file.name", tr("Name"));
    if let Some((k, v)) = t.split_once(" == ") {
        return trf("{} is {}", &[&cap(k), &v.trim_matches('"')]);
    }
    if let Some((k, v)) = t.split_once(" != ") {
        return trf("{} is not {}", &[&cap(k), &v.trim_matches('"')]);
    }
    if let Some(k) = t.strip_suffix(".isEmpty()") {
        return k.strip_prefix('!').map_or_else(|| trf("{} is empty", &[&cap(k)]), |k| trf("{} is filled in", &[&cap(k)]));
    }
    if let Some((k, v)) = t.split_once(".contains(") {
        return trf("{} contains {}", &[&cap(k), &v.trim_end_matches(')').trim_matches('"')]);
    }
    t
}

pub fn def_of(s: &App) -> Option<Me> {
    let key = s.db_on.clone();
    let t = s.db_text.borrow().get(&key).cloned()?;
    let def = load(s, &key, &t)?;
    let i = s.db_cur.get(&key).copied().unwrap_or(0).min(def.looks.len() - 1);
    Some(Me { key, def, i, page: true })
}

pub fn store(s: &mut App, y: &Y, i: usize, tx: &mut Tx) {
    let key = s.db_on.clone();
    let new = base::annotate(s.db_text.borrow().get(&key).map_or("", String::as_str), &base::write(y));
    if let Some(p) = key.strip_prefix("f:") {
        s.db_text.borrow_mut().insert(key.clone(), new.clone());
        s.db_cur.insert(key.clone(), i);
        s.send(Cmd::Bytes { path: p.into(), bytes: new.into_bytes() });
        return;
    }
    let Some((p, _)) = key.strip_prefix("b:").and_then(|k| k.rsplit_once('|')) else { return };
    let old = s.db_text.borrow().get(&key).cloned().unwrap_or_default();
    let mut hit = false;
    s.change_text(
        p,
        |t| {
            let at = t.match_indices(old.trim_end()).map(|x| x.0).find(|i| t[..*i].trim_end_matches(['\n', '\r']).ends_with("```base"));
            hit = at.is_some();
            at.map_or(t.to_string(), |i| format!("{}{}{}", &t[..i], new.trim_end(), &t[i + old.trim_end().len()..]))
        },
        tx,
    );
    if !hit {
        return s.say(tr("This database changed while you were editing it"), tx);
    }
    let body = if old.ends_with('\n') { new } else { new.trim_end().to_string() };
    let k = format!("b:{p}|{:x}", hash(&body));
    s.db_text.borrow_mut().insert(k.clone(), body);
    s.db_cur.insert(k.clone(), i);
    s.db_on = k;
}

pub fn amend(s: &mut App, tx: &mut Tx, f: impl FnOnce(&mut Y, usize)) {
    let Some(m) = def_of(s) else { return };
    let mut y = m.def.y.clone();
    let v = y.at("views", Y::L(Vec::new())).vec();
    if v.is_empty() {
        v.push(map(&[("type", "table"), ("name", tr("Table"))]));
    }
    f(&mut y, m.i);
    store(s, &y, m.i, tx);
}

pub fn change(s: &mut App, tx: &mut Tx, f: impl FnOnce(&mut Y)) {
    amend(s, tx, |y, i| f(&mut y.at("views", Y::L(Vec::new())).vec()[i]));
}

fn pop(s: &mut App, key: &str, items: Vec<MenuItem>) {
    let k = anchor(s, key);
    s.menu = Some(Menu { key: Some(k), at: [0.0; 4], items, sel: 0 });
}

pub fn all_props(s: &App, m: &Me) -> Vec<String> {
    let mut v = vec!["file.name".to_string()];
    v.extend(known(s, m));
    if let Some(Y::M(made)) = m.def.mike("columns") {
        v.extend(made.iter().map(|c| format!("note.{}", c.0)).filter(|c| !cols(s, m).contains(c)));
    }
    for c in cols(s, m) {
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v.extend(m.def.forms.iter().map(|f| format!("formula.{}", f.0)));
    let stamped = |k: &str| v.iter().any(|p| m.def.kind(p) == k);
    let skip = [stamped("created").then_some("file.ctime"), stamped("edited").then_some("file.mtime")];
    for x in ["file.ctime", "file.mtime", "file.tags", "file.folder"] {
        if !v.iter().any(|y| y == x) && !skip.contains(&Some(x)) {
            v.push(x.into());
        }
    }
    v.dedup();
    v
}

fn editable(s: &App, m: &Me) -> Vec<String> {
    all_props(s, m).into_iter().filter(|p| p.starts_with("note.") && !m.def.fixed(p)).collect()
}

fn pick(s: &App, m: &Me, op: &str) -> Vec<MenuItem> {
    all_props(s, m).into_iter().map(|p| mi(prop_icon(p.rsplit('.').next().unwrap_or(&p), None), &m.def.label(&p), format!("db:{op}|{p}"))).collect()
}

fn lit(v: &str) -> String {
    match Val::parse(v) {
        Val::Num(n) => n.to_string(),
        Val::Bool(b) => b.to_string(),
        _ => format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")),
    }
}

fn id_ok(p: &str) -> String {
    let k = p.strip_prefix("note.").unwrap_or(p);
    if p.starts_with("file.") || p.starts_with("formula.") || k.chars().all(|c| c.is_alphanumeric() || c == '_') { p.into() } else { format!("note[{}]", lit(k)) }
}

fn anchor(s: &App, op: &str) -> String {
    let k = s.db_on.clone();
    format!("{op}{:x}", hash(&k))
}

pub fn act(s: &mut App, op: &str, tx: &mut Tx) {
    let Some(m) = def_of(s) else { return };
    let mut it = op.splitn(4, '|');
    let id = it.next().unwrap_or("");
    let (x, y, z) = (it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string());
    let look = &m.def.looks[m.i];
    let at_key = |s: &App, a: &str| Some(anchor(s, a));
    match id {
        "views" => pop(s, "dbadd", KINDS.iter().map(|k| mi(k.2, tr(k.1), format!("db:view|{}", k.0))).collect()),
        "view" => {
            let mut d = m.def.y.clone();
            let n = KINDS.iter().find(|k| k.0 == x).map_or(tr("View"), |k| k.1);
            let mut v = map(&[("type", &x), ("name", n)]);
            if let Some(o) = m.def.y.list("views").get(m.i).and_then(|v| v.get("order")) {
                v.put("order", Some(o.clone()));
            }
            if matches!(x.as_str(), "board" | "chart") && known(s, &m).iter().any(|p| p == "note.status") {
                v.put("groupBy", Some(map(&[("property", "note.status"), ("direction", "ASC")])));
            }
            let l = d.at("views", Y::L(Vec::new())).vec();
            l.push(v);
            let i = l.len() - 1;
            store(s, &d, i, tx);
        }
        "more" => {
            let mut v = vec![mi("rename", tr("Rename view"), "db:rename"), mi("columns", tr("Columns"), "db:cols"), mi("props", tr("Group by"), "db:groups")];
            if matches!(look.kind.as_str(), "calendar" | "timeline") {
                v.push(mi("date", tr("Date to use"), "db:dates"));
            }
            v.push(mi("math", tr("New formula"), "db:form"));
            let tick = |k: &str, icon: &'static str| if m.def.named(k).is_empty() { icon } else { "tick" };
            v.push(mi(tick("parent", "toggle"), tr("Sub-items"), "db:subitems"));
            v.push(mi(tick("blocked", "blocked"), tr("Dependencies"), "db:deps"));
            if m.key.starts_with("f:") {
                v.push(mi("commands", tr("Rules"), "db:rules"));
            }
            v.push(mi("duplicate", tr("Duplicate view"), "db:copy"));
            v.push(mi("export", tr("Save as CSV"), "db:csv"));
            if m.def.looks.len() > 1 {
                v.push(mi("remove", tr("Remove view"), "db:drop"));
            }
            pop(s, "dbm", v);
        }
        "rename" => s.input(tr("Rename view"), tr("Name"), &look.name, "db:rename", tx),
        "copy" => {
            let mut d = m.def.y.clone();
            let l = d.at("views", Y::L(Vec::new())).vec();
            if let Some(mut v) = l.get(m.i).cloned() {
                v.put("name", Some(ys(format!("{} copy", look.name))));
                l.insert(m.i + 1, v);
                store(s, &d, m.i + 1, tx);
            }
        }
        "drop" => {
            let mut d = m.def.y.clone();
            let l = d.at("views", Y::L(Vec::new())).vec();
            if l.len() > 1 {
                l.remove(m.i);
                store(s, &d, m.i.saturating_sub(1), tx);
            }
        }
        "cols" => {
            let on = cols(s, &m);
            let mut v: Vec<MenuItem> = all_props(s, &m).into_iter().map(|p| mi(if on.contains(&p) { "tick" } else { "" }, &m.def.label(&p), format!("db:tog|{p}"))).collect();
            let from = if x.is_empty() { "dbm" } else { &x };
            v.push(mi("add", tr("New property"), format!("db:addprop|{from}")));
            v.push(mi("math", tr("New formula"), "db:form"));
            pop(s, from, v);
        }
        "tog" => {
            let mut c = cols(s, &m);
            match c.iter().position(|p| *p == x) {
                Some(i) => {
                    c.remove(i);
                }
                None => c.push(x),
            }
            change(s, tx, |v| v.put("order", Some(Y::L(c.into_iter().map(ys).collect()))));
        }
        "addprop" => pop(s, &x, ADD.iter().map(|k| mi(k.2, tr(k.1), format!("db:newcol|{}", k.0))).collect()),
        "newcol" => match x.as_str() {
            "relation" => {
                let mut v = vec![mi("database", tr("This database"), "db:rfrom|self")];
                v.extend(s.ix.files.iter().filter(|f| f.ends_with(".base") && m.key.strip_prefix("f:") != Some(&***f)).map(|f| mi("database", stem(f).trim_end_matches(".base"), format!("db:rfrom|{f}"))));
                v.extend(s.ix.dirs.iter().filter(|d| !s.is_tmpl(&format!("{d}/"))).map(|d| mi(s.dir_icon(d), d, format!("db:rfrom|{d}"))));
                pop(s, "dbm", v);
            }
            "rollup" => {
                let v: Vec<MenuItem> = all_props(s, &m).iter().filter(|p| matches!(m.def.kind(p), "relation" | "back")).map(|p| mi("link", &m.def.label(p), format!("db:rrel|{}", p.strip_prefix("note.").unwrap_or(p)))).collect();
                if v.is_empty() {
                    return s.say(tr("A rollup needs a relation first"), tx);
                }
                pop(s, "dbm", v);
            }
            _ => s.input(tr("New property"), tr("Name"), ADD.iter().find(|k| k.0 == x).map_or("", |k| tr(k.3)), &format!("db:addcol|{x}"), tx),
        },
        "rfrom" => {
            let n = match x.as_str() {
                "self" => tr("Related"),
                f => stem(f).trim_end_matches(".base"),
            };
            s.input(tr("New relation"), tr("Name"), n, &format!("db:addcol|relation|{x}"), tx);
        }
        "rrel" => {
            let from = m.def.col(&x).map_or("", |c| c.str("from")).to_string();
            let mut names: Vec<String> = vec!["file.name".into()];
            for i in crate::rel::candidates(s, &m.def, &from) {
                for (k, _) in &s.ix.notes[i as usize].props {
                    if !names.contains(k) {
                        names.push(k.clone());
                    }
                }
            }
            let v = names.iter().map(|p| mi(prop_icon(p, None), &m.def.label(p), format!("db:rprop|{x}|{p}"))).collect();
            pop(s, "dbm", v);
        }
        "rprop" => pop(s, "dbm", CALCS.iter().map(|c| mi("", tr(c.1), format!("db:rcalc|{x}|{y}|{}", c.0))).collect()),
        "rcalc" => {
            let how = CALCS.iter().find(|c| c.0 == z).map_or("", |c| tr(c.1));
            let n = if z == "done" { how.to_string() } else { trf("{} of {}", &[&how, &m.def.label(&y).to_lowercase()]) };
            s.input(tr("New rollup"), tr("Name"), &n, &format!("db:addcol|rollup|{x}|{y}|{z}"), tx);
        }
        "other" => crate::rel::other_side(s, &x, tx),
        "prefix" => s.input(tr("ID prefix"), tr("Such as TASK, or leave empty"), m.def.col(&x).map_or("", |c| c.str("prefix")), &format!("db:prefix|{x}"), tx),
        "form" => s.input(tr("New formula"), tr("Name = what to work out, such as Left = goal - saved"), "", "db:form", tx),
        "col" => {
            let mut v = vec![mi("sort-name", tr("Sort up"), format!("db:sort|{x}|ASC")), mi("sort", tr("Sort down"), format!("db:sort|{x}|DESC")), mi("filter", tr("Filter by this"), format!("db:fop|{x}")), mi("props", tr("Group by this"), format!("db:group|{x}")), mi("chart", tr("Total"), format!("db:sums|{x}"))];
            if let Some(f) = x.strip_prefix("formula.") {
                v.push(mi("edit-value", tr("Edit formula"), format!("db:editform|{f}")));
            }
            if m.def.kind(&x) == "id" {
                v.push(mi("edit-value", tr("Set prefix"), format!("db:prefix|{}", x.strip_prefix("note.").unwrap_or(&x))));
            }
            if m.def.kind(&x) == "relation" && m.def.col(&x).is_some_and(|c| c.str("from").ends_with(".base")) {
                v.push(mi("link", tr("Show on the other side"), format!("db:other|{}", x.strip_prefix("note.").unwrap_or(&x))));
            }
            if x != "file.name" {
                v.push(mi("preview", tr("Hide column"), format!("db:tog|{x}")));
            }
            let k = format!("h{}{x}", hash(&s.db_on));
            s.menu = Some(Menu { key: Some(k), at: [0.0; 4], items: v, sel: 0 });
        }
        "editform" => {
            let t = m.def.y.get("formulas").map_or(String::new(), |f| f.str(&x).to_string());
            s.input(tr("Edit formula"), tr("Name = what to work out"), &format!("{x} = {t}"), "db:form", tx);
        }
        "sums" => {
            let mut v: Vec<MenuItem> = SUMS.iter().map(|k| mi("", tr(k), format!("db:sum|{x}|{k}"))).collect();
            v.push(mi("", tr("None"), format!("db:sum|{x}|")));
            let k = format!("h{}{x}", hash(&s.db_on));
            s.menu = Some(Menu { key: Some(k), at: [0.0; 4], items: v, sel: 0 });
        }
        "sum" => change(s, tx, |v| {
            let t = v.at("summaries", Y::M(Vec::new()));
            t.put(x.strip_prefix("note.").unwrap_or(&x), None);
            t.put(&x, (!y.is_empty()).then(|| ys(y)));
            if matches!(t, Y::M(t) if t.is_empty()) {
                v.put("summaries", None);
            }
        }),
        "sorts" => {
            let mut v: Vec<MenuItem> = look.sort.iter().map(|(p, d)| mi("remove", &format!("{}, {}", m.def.label(p), if *d { "down" } else { "up" }), format!("db:unsort|{p}"))).collect();
            v.extend(pick(s, &m, "sort"));
            s.menu = Some(Menu { key: at_key(s, "dbs"), at: [0.0; 4], items: v, sel: 0 });
        }
        "sort" | "unsort" => {
            let mut l: Vec<(String, bool)> = look.sort.clone();
            let old = l.iter().position(|o| o.0 == x);
            if id == "unsort" {
                l.retain(|o| o.0 != x);
            } else if y.is_empty() {
                match old {
                    Some(i) => l[i].1 = !l[i].1,
                    None => l.push((x, false)),
                }
            } else {
                l = vec![(x, y == "DESC")];
            }
            change(s, tx, |v| v.put("sort", (!l.is_empty()).then(|| Y::L(l.iter().map(|(p, d)| map(&[("property", p), ("direction", if *d { "DESC" } else { "ASC" })])).collect()))));
        }
        "groups" => {
            let mut v = pick(s, &m, "group");
            v.push(mi("remove", tr("No groups"), "db:group|"));
            let k = if look.group.is_none() && matches!(look.kind.as_str(), "board" | "chart") { Some(format!("dbneed{}", hash(&s.db_on))) } else { at_key(s, "dbm") };
            s.menu = Some(Menu { key: k, at: [0.0; 4], items: v, sel: 0 });
        }
        "group" => change(s, tx, |v| v.put("groupBy", (!x.is_empty()).then(|| map(&[("property", &x), ("direction", "ASC")])))),
        "dates" => {
            let v = pick(s, &m, "date");
            s.menu = Some(Menu { key: at_key(s, "dbm"), at: [0.0; 4], items: v, sel: 0 });
        }
        "date" => {
            let k = if look.kind == "timeline" { "start" } else { "date" };
            change(s, tx, |v| v.put(k, Some(ys(x))));
        }
        "filter" => {
            let mut v: Vec<MenuItem> = m.def.y.list("views").get(m.i).map(flat).unwrap_or_default().iter().enumerate().map(|(i, f)| mi("remove", &say(f), format!("db:unfilter|{i}"))).collect();
            v.extend(pick(s, &m, "fop"));
            s.menu = Some(Menu { key: at_key(s, "dbf"), at: [0.0; 4], items: v, sel: 0 });
        }
        "unfilter" => {
            let n: usize = x.parse().unwrap_or(usize::MAX);
            change(s, tx, |v| {
                let mut l = flat(v);
                if n < l.len() {
                    l.remove(n);
                }
                keep(v, l);
            });
        }
        "fop" => {
            let p = x;
            let v = [("is", tr("Is")), ("not", tr("Is not")), ("has", tr("Contains")), ("more", tr("Is more than, or after")), ("less", tr("Is less than, or before")), ("empty", tr("Is empty")), ("full", tr("Is filled in"))].iter().map(|o| mi("", o.1, format!("db:fval|{p}|{}", o.0))).collect();
            s.menu = Some(Menu { key: at_key(s, "dbf"), at: [0.0; 4], items: v, sel: 0 });
        }
        "fval" => match y.as_str() {
            "empty" | "full" => add_filter(s, format!("{}{}.isEmpty()", if y == "full" { "!" } else { "" }, id_ok(&x)), tx),
            _ => {
                let k = x.strip_prefix("note.").map(str::to_string);
                let vals = k.map(|k| seen(s, &k)).unwrap_or_default();
                if matches!(y.as_str(), "is" | "not") && !vals.is_empty() && vals.len() < 12 {
                    let v = vals.iter().map(|t| mi("", t, format!("db:fset|{x}|{y}|{t}"))).collect();
                    s.menu = Some(Menu { key: at_key(s, "dbf"), at: [0.0; 4], items: v, sel: 0 });
                } else {
                    s.input(tr("Filter"), &m.def.label(&x), "", &format!("db:fset|{x}|{y}"), tx);
                }
            }
        },
        "fset" => {
            let pre = m.def.col(&x).map_or("", |c| c.str("prefix"));
            let z = z.strip_prefix(pre).and_then(|r| r.strip_prefix('-')).filter(|_| m.def.kind(&x) == "id").unwrap_or(&z);
            let (p, v) = (id_ok(&x), lit(z));
            add_filter(
                s,
                match y.as_str() {
                    "is" => format!("{p} == {v}"),
                    "not" => format!("{p} != {v}"),
                    "more" => format!("{p} > {v}"),
                    "less" => format!("{p} < {v}"),
                    _ => format!("{p}.contains({v})"),
                },
                tx,
            );
        }
        "column" => s.input(tr("New column"), tr("Name"), "", "db:column", tx),
        "new" => {
            let act = if x.is_empty() { "db:new".to_string() } else { format!("db:new|{}|{x}", look.group.as_ref().map_or("", |g| &g.0)) };
            s.input(tr("New row"), tr("Name"), "", &act, tx);
        }
        "newt" => s.input(tr("New row"), tr("Name"), "", &format!("db:newt|{x}"), tx),
        "rules" => s.ask = Some(Ask::Rules),
        "rwhen" => {
            s.ask = None;
            let v = editable(s, &m).into_iter().map(|p| mi(prop_icon(p.trim_start_matches("note."), None), &m.def.label(&p), format!("db:ris|{p}"))).collect();
            pop(s, "dbm", v);
        }
        "ris" => {
            let vals = seen(s, x.trim_start_matches("note."));
            if vals.is_empty() {
                return s.input(tr("New rule"), &trf("When {} becomes", &[&m.def.label(&x)]), "", &format!("db:ris|{x}"), tx);
            }
            let mut v: Vec<MenuItem> = vals.iter().map(|t| mi("", t, format!("db:rset|{x}|{t}"))).collect();
            v.push(mi("edit-value", tr("Type a value"), format!("db:rtype|{x}")));
            pop(s, "dbm", v);
        }
        "rtype" => s.input(tr("New rule"), &trf("When {} becomes", &[&m.def.label(&x)]), "", &format!("db:ris|{x}"), tx),
        "rset" => {
            let v = editable(s, &m).into_iter().filter(|p| *p != x).map(|p| mi(prop_icon(p.trim_start_matches("note."), None), &m.def.label(&p), format!("db:rto|{x}|{y}|{p}"))).collect();
            pop(s, "dbm", v);
        }
        "rto" => pop(s, "dbm", vec![mi("date", tr("Today's date"), format!("db:rsave|{x}|{y}|{z}")), mi("edit-value", tr("Type a value"), format!("db:rvalue|{x}|{y}|{z}"))]),
        "rsave" => crate::rules::add(s, tx, &x, &y, &z, "today"),
        "rvalue" => s.input(tr("New rule"), &trf("Set {} to", &[&m.def.label(&z)]), "", &format!("db:rvalue|{x}|{y}|{z}"), tx),
        "subitems" => crate::rel::switch_link(s, tx, "parent", "parent"),
        "deps" => {
            let on = m.def.named("blocked").is_empty();
            crate::rel::switch_link(s, tx, "blocked", "Blocked by");
            let mut c = cols(s, &m);
            if on && !c.iter().any(|p| p == "note.Blocked by") {
                c.push("note.Blocked by".into());
                change(s, tx, |v| v.put("order", Some(Y::L(c.into_iter().map(ys).collect()))));
            }
        }
        "sub" => s.input(tr("New sub-item"), tr("Name"), "", &format!("db:sub|{x}"), tx),
        "parent" => crate::rel::pick(s, &x, m.def.named("parent"), "self", tx),
        "tmenu" | "tadd" | "tdef" | "tdrop" => template_menu(s, &m, id),
        "tput" | "tset" | "tdel" => {
            let (mut l, mut def) = (templates(&m.def), m.def.named("default").to_string());
            match id {
                "tput" => l.push(x),
                "tset" => def = x,
                _ => l.retain(|p| *p != x),
            }
            amend(s, tx, |y, _| keep_templates(y, l, &def));
        }
        "newon" => s.input(tr("New row"), tr("Name"), "", &format!("db:new|{x}|{y}"), tx),
        "cell" => put(s, &x, &y, (!z.is_empty()).then(|| Val::parse(&z)), tx),
        "type" => {
            let v = s.ix.get(&x).and_then(|n| n.prop(&y)).cloned().unwrap_or(Val::Null);
            edit_cell(s, &x, &y, &v, tx);
        }
        "bulk" => {
            let v = all_props(s, &m).into_iter().filter(|p| !m.def.fixed(p)).filter_map(|p| p.strip_prefix("note.").map(|k| mi(prop_icon(k, None), &m.def.label(&p), format!("db:bulkset|{k}")))).collect();
            s.menu = Some(Menu { key: at_key(s, "dbset"), at: [0.0; 4], items: v, sel: 0 });
        }
        "bulkset" => s.input(&trf("Set {} on {} notes", &[&x, &s.db_sel.len()]), tr("Leave empty to cancel"), "", &format!("db:bulkset|{x}"), tx),
        "trash" => {
            let n = s.db_sel.len();
            s.ask = Some(Ask::Sure { title: trf("Move {} to trash?", &[&trn(n, "{} note", "{} notes")]), body: tr("You can put them back from the trash.").into(), yes: tr("Move to trash").into(), act: "db:trashall".into() });
        }
        "trashall" => {
            s.settle();
            for p in std::mem::take(&mut s.db_sel) {
                s.send(Cmd::Trash(p.to_string()));
            }
        }
        "csv" => {
            let cs = cols(s, &m);
            let mut t = base::csv_line(&cs.iter().map(|c| m.def.label(c)).collect::<Vec<_>>());
            for id in rows(s, &m.def, m.i).iter().flat_map(|g| g.1.iter()) {
                t += &base::csv_line(&cs.iter().map(|c| m.def.dress(c, at(s, &m, *id).prop(c)).show()).collect::<Vec<_>>());
            }
            let base = m.key.strip_prefix("f:").map_or_else(|| tr("Table").to_string(), |p| p.trim_end_matches(".base").to_string());
            let p = s.free_name(&format!("{base}.csv"));
            s.send(Cmd::Bytes { path: p.clone(), bytes: t.into_bytes() });
            s.say(trf("Saved as {}", &[&p]), tx);
        }
        _ if id.starts_with("form") => crate::form::act(s, tx, &m, id, &x, &y),
        _ => {}
    }
}

fn keep(v: &mut Y, l: Vec<String>) {
    let mut rest = v.get("filters").cloned().unwrap_or(Y::M(Vec::new()));
    if matches!(rest, Y::S(_)) {
        rest = Y::M(Vec::new());
    }
    let mut a: Vec<Y> = rest.list("and").iter().filter(|x| !matches!(x, Y::S(_))).cloned().collect();
    a.extend(l.into_iter().map(ys));
    rest.put("and", (!a.is_empty()).then_some(Y::L(a)));
    v.put("filters", if matches!(&rest, Y::M(m) if m.is_empty()) { None } else { Some(rest) });
}

fn add_filter(s: &mut App, t: String, tx: &mut Tx) {
    change(s, tx, |v| {
        let mut l = flat(v);
        if !l.contains(&t) {
            l.push(t);
        }
        keep(v, l);
    });
}

fn wants(f: &Y, out: &mut Vec<(String, Val)>, folder: &mut Option<String>) {
    let mut one = |t: &str| {
        if let Some(b) = t.strip_prefix("file.inFolder(") {
            *folder = Some(b.trim_end_matches(')').trim_matches(['"', '\'']).to_string());
        } else if let Some(b) = t.strip_prefix("file.hasTag(") {
            out.push(("tags".into(), Val::List(vec![b.trim_end_matches(')').split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_string()])));
        } else if let Some((k, v)) = t.split_once(" == ") {
            let k = k.strip_prefix("note.").unwrap_or(k);
            if !k.contains(['.', '(', '[']) && !v.contains(['(', '&', '|']) {
                out.push((k.into(), Val::parse(v)));
            }
        }
    };
    match f {
        Y::S(t) => one(t),
        m => m.list("and").iter().for_each(|x| wants(x, out, folder)),
    }
}

fn templates(d: &Def) -> Vec<String> {
    let Some(Y::L(l)) = d.mike("templates") else { return Vec::new() };
    l.iter().filter_map(|x| if let Y::S(t) = x { Some(t.clone()) } else { None }).collect()
}

pub fn add(s: &mut App, tx: &mut Tx, m: &Me, name: &str, set: Vec<(String, Val)>, tmpl: &str) {
    let (mut ps, mut folder) = (Vec::new(), None);
    for f in [m.def.y.get("filters"), m.def.y.list("views").get(m.i).and_then(|v| v.get("filters"))].into_iter().flatten() {
        wants(f, &mut ps, &mut folder);
    }
    ps.retain(|p| set.iter().all(|x| x.0 != p.0));
    ps.extend(set);
    let d = folder.unwrap_or_else(|| m.key.strip_prefix("f:").map_or(String::new(), |p| dir(p).into()));
    let n = clean(name);
    let n = if n.is_empty() { "Untitled" } else { &n };
    let body = s.ix.get(tmpl).map_or(String::new(), |t| s.fill(&t.text, n));
    let t = with_props(body, ps);
    let t = crate::rel::stamp_ids(s, tx, &m.def, t);
    s.send(Cmd::Create { path: join(&d, &format!("{n}.md")), text: t, open: false });
}

fn with_props(body: String, ps: Vec<(String, Val)>) -> String {
    let had = crate::note::props(&body);
    ps.into_iter().fold(body, |t, (k, v)| {
        let v = match (had.iter().find(|p| p.0 == k), v) {
            (Some((_, Val::List(old))), Val::List(new)) => Val::List(old.iter().cloned().chain(new.into_iter().filter(|x| !old.contains(x))).collect()),
            (_, v) => v,
        };
        crate::note::set_prop(&t, &k, Some(&v))
    })
}

fn template_menu(s: &mut App, m: &Me, op: &str) {
    let have = templates(&m.def);
    let def = m.def.named("default").to_string();
    let item = |p: &str, act: &str| mi(if *p == def && matches!(act, "newt" | "tset") { "tick" } else { "template" }, if p.is_empty() { tr("Blank page") } else { stem(p) }, format!("db:{act}|{p}"));
    let v: Vec<MenuItem> = match op {
        "tadd" => s.templates().iter().filter(|n| !have.iter().any(|h| **h == *n.path)).map(|n| item(&n.path, "tput")).collect(),
        "tdef" => std::iter::once("").chain(have.iter().map(String::as_str)).map(|p| item(p, "tset")).collect(),
        "tdrop" => have.iter().map(|p| item(p, "tdel")).collect(),
        _ => {
            let mut v: Vec<MenuItem> = have.iter().map(String::as_str).chain([""]).map(|p| item(p, "newt")).collect();
            v.push(mi("add", tr("Add template"), "db:tadd"));
            if !have.is_empty() {
                v.push(mi("pin", tr("Set default"), "db:tdef"));
                v.push(mi("remove", tr("Remove template"), "db:tdrop"));
            }
            v
        }
    };
    if v.is_empty() {
        return s.menu = None;
    }
    pop(s, "dbt", v);
}

fn keep_templates(y: &mut Y, l: Vec<String>, def: &str) {
    let m = y.at("mike", Y::M(Vec::new()));
    m.put("default", (!def.is_empty() && l.iter().any(|x| x == def)).then(|| ys(def)));
    m.put("templates", (!l.is_empty()).then(|| Y::L(l.into_iter().map(ys).collect())));
}

pub fn answer(s: &mut App, op: &str, v: &str, tx: &mut Tx) {
    let mut it = op.splitn(3, '|');
    let id = it.next().unwrap_or("");
    let (x, y) = (it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string());
    let Some(m) = def_of(s) else { return };
    match id {
        "rename" => change(s, tx, |l| l.put("name", Some(ys(v)))),
        "fset" => act(s, &format!("fset|{x}|{y}|{v}"), tx),
        "column" => change(s, tx, |l| {
            let c = l.at("columns", Y::L(Vec::new())).vec();
            if !c.contains(&ys(v)) {
                c.push(ys(v));
            }
        }),
        "addcol" => {
            let mut c = cols(s, &m);
            let id = format!("note.{v}");
            if !c.contains(&id) {
                c.push(id);
            }
            let mut spec = map(&[("type", &x)]);
            match x.as_str() {
                "relation" => spec.put("from", Some(ys(y.as_str()))),
                "rollup" => {
                    for (k, t) in ["relation", "property", "calc"].into_iter().zip(y.split('|')) {
                        spec.put(k, Some(ys(t)));
                    }
                }
                _ => {}
            }
            amend(s, tx, |d, i| {
                if x != "text" {
                    d.at("mike", Y::M(Vec::new())).at("columns", Y::M(Vec::new())).put(v, Some(spec));
                }
                d.at("views", Y::L(Vec::new())).vec()[i].put("order", Some(Y::L(c.into_iter().map(ys).collect())));
            });
            crate::rel::number(s, tx);
        }
        "prefix" => amend(s, tx, |d, _| d.at("mike", Y::M(Vec::new())).at("columns", Y::M(Vec::new())).at(&x, Y::M(Vec::new())).put("prefix", (!v.is_empty()).then(|| ys(v)))),
        "form" => {
            let Some((k, e)) = v.split_once('=').map(|(k, e)| (k.trim().to_string(), e.trim().to_string())).filter(|x| !x.0.is_empty()) else { return s.say(tr("Write it as a name, an equals sign, then the sum"), tx) };
            if base::expr(&e).is_none() {
                return s.say(trf("Mike can't read \"{}\"", &[&e]), tx);
            }
            let mut c = cols(s, &m);
            let id = format!("formula.{k}");
            if !c.contains(&id) {
                c.push(id);
            }
            let mut d = m.def.y.clone();
            d.at("formulas", Y::M(Vec::new())).put(&k, Some(ys(e)));
            let l = d.at("views", Y::L(Vec::new())).vec();
            if l.is_empty() {
                l.push(map(&[("type", "table"), ("name", tr("Table"))]));
            }
            l[m.i].put("order", Some(Y::L(c.into_iter().map(ys).collect())));
            store(s, &d, m.i, tx);
        }
        "bulkset" => {
            let Some(val) = typed(v) else { return };
            for p in s.db_sel.clone() {
                put(s, &p, &x, Some(val.clone()), tx);
            }
        }
        "new" => add(s, tx, &m, v, x.strip_prefix("note.").map(|k| (k.to_string(), Val::parse(&y))).into_iter().collect(), m.def.named("default")),
        "newt" => add(s, tx, &m, v, Vec::new(), &x),
        "formhelp" => crate::form::help(s, tx, &m, &x, v),
        "ris" => act(s, &format!("rset|{x}|{v}"), tx),
        "rvalue" => {
            if let Some((is, set)) = y.split_once('|') {
                crate::rules::add(s, tx, &x, is, set, v);
            }
        }
        "sub" => {
            s.db_fold.remove(x.as_str());
            let up = (m.def.named("parent").to_string(), crate::rel::link_to(s, &x));
            add(s, tx, &m, v, vec![up], m.def.named("default"));
        }
        _ => {}
    }
}

pub fn fresh(s: &mut App, d: &str, tx: &mut Tx) {
    let name = if d.is_empty() { tr("Database") } else { stem(d) };
    let p = s.free_name(&join(d, &format!("{name}.base")));
    let mut y = Y::M(Vec::new());
    if !d.is_empty() {
        y.put("filters", Some(Y::M(vec![("and".into(), Y::L(vec![ys(format!("file.inFolder({})", lit(d)))]))])));
    }
    let mut b = map(&[("type", "board"), ("name", tr("Board"))]);
    b.put("groupBy", Some(map(&[("property", "note.status"), ("direction", "ASC")])));
    y.put("views", Some(Y::L(vec![map(&[("type", "table"), ("name", tr("Table"))]), b])));
    let t = base::write(&y);
    s.db_text.borrow_mut().insert(format!("f:{p}"), t.clone());
    s.send(Cmd::Bytes { path: p.clone(), bytes: t.into_bytes() });
    s.open(View::File(p), false, tx);
}

pub fn opened(s: &mut App, p: &str, tx: &mut Tx) {
    let key = format!("f:{p}");
    if file_text(s, p).and_then(|t| load(s, &key, &t)).is_some_and(|d| d.mike("columns").is_some()) {
        s.db_on = key;
        crate::rel::number(s, tx);
    }
}

pub fn sheet(a: &App, p: &str) -> El {
    let th = &a.th;
    let Some(t) = file_text_raw(a, p) else { return broken(a, tr("This file could not be opened as text.")) };
    let v = base::csv(&t);
    let n = v.first().map_or(0, Vec::len).min(40);
    let q = p.to_string();
    let head = row().w_full().gap(12.0).center_y().child(el().size(44.0, 44.0).radius(13.0).center().fill(th.label("green").0).child(th.ic("table", 24.0))).child(text(stem(p).to_string()).font(ts(26.0, 34.0, 600.0).tracking(-0.5)).color(th.text).truncate().grow(1.0)).child(tool(a, "database", tr("Turn into notes"), "csvgo").on_press(move |s: &mut App, tx: &mut Tx| import(s, &q, tx)));
    let count = v.len().saturating_sub(1);
    let v = Rc::new(v);
    let line = move |a: &App, r: &[String], top: bool| row().w_full().h(40.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], a.th.line).children((0..n).map(|i| row().flex_basis(150.0).grow(1.0).min_w(0.0).pr(14.0).child(text(r.get(i).cloned().unwrap_or_default()).font(if top { SMALL_M } else { UI_R }).color(if top { a.th.mut_ } else { a.th.text }).truncate())));
    let top = line(a, v.first().map(Vec::as_slice).unwrap_or_default(), true);
    let body = col().w_full().virtual_rows::<App>(count, 40.0, |_, i| std::borrow::Cow::Owned(format!("r{i}")), move |s, i| v.get(i + 1).map_or(el(), |r| line(s, r, false)));
    let inner = col().w_full().min_w(n as f32 * 150.0).grow(1.0).min_h(0.0).child(top).child(col().key("csvrows").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(body));
    col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).px(24.0).pt(6.0).pb(16.0).gap(16.0).child(head).child(row().key("csvx").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll_x().child(inner))
}

fn file_text_raw(a: &App, p: &str) -> Option<String> {
    let k = format!("c:{p}");
    if let Some(t) = a.db_text.borrow().get(&k) {
        return Some(t.clone());
    }
    let t = std::fs::read_to_string(a.root.as_ref()?.join(p)).ok()?;
    a.db_text.borrow_mut().insert(k, t.clone());
    Some(t)
}

fn import(s: &mut App, p: &str, tx: &mut Tx) {
    let Some(t) = file_text_raw(s, p) else { return };
    let v = base::csv(&t);
    let Some((head, body)) = v.split_first().filter(|x| !x.1.is_empty()) else { return s.say(tr("This file has no rows"), tx) };
    let mut d = p.rsplit_once('.').map_or(p, |x| x.0).to_string();
    let mut n = 2;
    while s.root.as_ref().is_some_and(|r| r.join(&d).exists()) {
        d = format!("{} {n}", p.rsplit_once('.').map_or(p, |x| x.0));
        n += 1;
    }
    for r in body {
        let mut t = String::new();
        for (k, c) in head.iter().zip(r).skip(1) {
            if !k.trim().is_empty() && !c.trim().is_empty() {
                t = crate::note::set_prop(&t, &k.trim().to_lowercase(), Some(&Val::parse(c)));
            }
        }
        let name = clean(&r[0]);
        s.send(Cmd::Create { path: join(&d, &format!("{}.md", if name.is_empty() { "Untitled" } else { &name })), text: t, open: false });
    }
    fresh(s, &d, tx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_values_win_over_a_template_but_tags_add_up() {
        let body = "---\nstatus: Draft\ntags:\n  - work\n---\nText\n".to_string();
        let ps = vec![("status".into(), Val::Text("Done".into())), ("tags".into(), Val::List(vec!["work".into(), "idea".into()]))];
        let t = with_props(body, ps);
        assert_eq!(crate::note::props(&t), [("status".to_string(), Val::Text("Done".into())), ("tags".to_string(), Val::List(vec!["work".into(), "idea".into()]))]);
        assert!(t.ends_with("Text\n"));
    }
}
