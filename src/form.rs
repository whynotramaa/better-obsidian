use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, col, el, row, spacer, text, text_input};

use crate::lang::{tr, trf};
use crate::app::{App, Menu, MenuItem, cap, mi};
use crate::base::{self, Y, map, s as ys};
use crate::block::{check, icon_btn};
use crate::grid::{Me, add, change, cols, seen, typed};
use crate::note::Val;
use crate::theme::{SMALL, UI, UI_R};
use crate::ui::button;

#[derive(Clone, Debug, PartialEq)]
struct Field {
    prop: String,
    help: String,
    required: bool,
}

const NAME: &str = "file.name";

fn fields(a: &App, m: &Me) -> Vec<Field> {
    let v = m.def.y.list("views").get(m.i).map(|v| v.list("fields")).unwrap_or_default();
    if !v.is_empty() {
        return parsed(v);
    }
    cols(a, m).into_iter().filter(|p| p.starts_with("note.") && !m.def.fixed(p)).map(|prop| Field { prop, help: String::new(), required: false }).collect()
}

fn parsed(v: &[Y]) -> Vec<Field> {
    v.iter().filter(|f| !f.str("property").is_empty()).map(|f| Field { prop: base::full(f.str("property")), help: f.str("help").into(), required: f.str("required") == "true" }).collect()
}

fn written(v: Vec<Field>) -> Option<Y> {
    let list: Vec<Y> = v
        .into_iter()
        .map(|f| {
            let mut y = map(&[("property", &f.prop)]);
            y.put("help", (!f.help.is_empty()).then(|| ys(f.help)));
            y.put("required", f.required.then(|| ys("true")));
            y
        })
        .collect();
    (!list.is_empty()).then_some(Y::L(list))
}

fn save(s: &mut App, tx: &mut Tx, v: Vec<Field>) {
    change(s, tx, |y| y.put("fields", written(v)));
}

fn toggled(held: &str, link: &str) -> String {
    let had = held.lines().any(|l| l == link);
    held.lines().filter(|l| *l != link).chain((!had).then_some(link)).collect::<Vec<_>>().join("\n")
}

fn slot(m: &Me, p: &str) -> String {
    format!("{}|{p}", m.key)
}

fn held(a: &App, m: &Me, p: &str) -> String {
    a.form.get(&slot(m, p)).map_or(String::new(), |e| e.text.clone())
}

fn hold(a: &mut App, k: String, v: &str) {
    let mut e = TextEdit::new(v);
    e.set_caret(v.len());
    a.form.insert(k, e);
}

fn value(a: &App, m: &Me, p: &str) -> Option<Val> {
    let t = held(a, m, p);
    match m.def.kind(p) {
        "relation" => (!t.is_empty()).then(|| Val::List(t.lines().map(str::to_string).collect())),
        _ => typed(&t),
    }
}

fn missing(a: &App, m: &Me) -> Vec<String> {
    let need = std::iter::once(NAME.to_string()).chain(fields(a, m).into_iter().filter(|f| f.required).map(|f| f.prop));
    need.filter(|p| held(a, m, p).trim().is_empty()).collect()
}

fn submit(s: &mut App, tx: &mut Tx, m: &Me) {
    if !missing(s, m).is_empty() {
        s.form_tried = true;
        return;
    }
    let name = held(s, m, NAME);
    let set = fields(s, m).iter().filter_map(|f| value(s, m, &f.prop).map(|v| (f.prop.trim_start_matches("note.").to_string(), v))).collect();
    add(s, tx, m, &name, set, m.def.named("default"));
    let pre = slot(m, "");
    s.form.retain(|k, _| !k.starts_with(&pre));
    s.form_tried = false;
    s.say(trf("Added \"{}\"", &[&name.trim()]), tx);
    tx.focus_when_shown(format!("in{}", slot(m, NAME)), false);
}

fn boxed() -> El {
    row().w_full().h(40.0).px(12.0).gap(8.0).radius(10.0).center_y()
}

fn input(a: &App, m: &Me, p: &str, hint: &str) -> El {
    let th = &a.th;
    let k = slot(m, p);
    let empty = TextEdit::new("");
    let (k2, me) = (k.clone(), m.clone());
    let e = a.form.get(&k).unwrap_or(&empty);
    boxed().fill(th.sunk).border(1.0, th.line).child(
        text_input(e, UI_R)
            .key(format!("in{k}"))
            .label(m.def.label(p))
            .single_line()
            .placeholder(hint.to_string(), th.faint)
            .color(th.text)
            .grow(1.0)
            .on_edit_opt(move |s: &mut App| Some(s.form.entry(k2.clone()).or_default()))
            .on_input_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                let go = ev.key == Key::Enter;
                if go {
                    submit(s, tx, &me);
                }
                go
            }),
    )
}

fn choice(a: &App, m: &Me, p: &str) -> El {
    let th = &a.th;
    let t = held(a, m, p).replace("[[", "").replace("]]", "").replace('\n', ", ");
    let shown = if t.is_empty() { tr("Choose").to_string() } else { t };
    let color = if held(a, m, p).is_empty() { th.faint } else { th.text };
    let (me, q, k) = (m.clone(), p.to_string(), format!("pick{}", slot(m, p)));
    boxed().key(k).role("button").label(m.def.label(p)).border(1.0, th.line).cursor(Cursor::Pointer).hover_fill(th.sunk).child(text(shown).font(UI_R).color(color).truncate().grow(1.0)).child(th.icm("down", 12.0, th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| {
        s.db_on = me.key.clone();
        choose(s, tx, &me, &q);
    })
}

fn choose(s: &mut App, tx: &mut Tx, m: &Me, p: &str) {
    let held = held(s, m, p);
    let items: Vec<MenuItem> = if m.def.kind(p) == "relation" {
        let from = m.def.col(p).map_or("", |c| c.str("from"));
        crate::rel::candidates(s, &m.def, from)
            .into_iter()
            .take(100)
            .map(|i| {
                let path = &s.ix.notes[i as usize].path;
                let link = format!("[[{}]]", s.ix.link_name(path));
                mi(if held.lines().any(|l| l == link) { "tick".into() } else { s.icon_of(&s.ix.notes[i as usize]) }, &s.name_of(&s.ix.notes[i as usize]), format!("db:formset|{p}|{link}"))
            })
            .collect()
    } else {
        seen(s, p.trim_start_matches("note.")).into_iter().map(|v| mi("", &v, format!("db:formset|{p}|{v}"))).collect()
    };
    if items.is_empty() {
        return s.say(tr("There is nothing to choose from yet"), tx);
    }
    s.menu = Some(Menu { key: Some(format!("pick{}", slot(m, p))), at: [0.0; 4], items, sel: 0 });
}

fn control(a: &App, m: &Me, p: &str) -> El {
    let th = &a.th;
    let k = p.trim_start_matches("note.");
    if m.def.kind(p) == "relation" || k == "status" {
        return choice(a, m, p);
    }
    let tick = a.ix.notes.iter().filter_map(|n| n.prop(k)).take(20).any(|v| matches!(v, Val::Bool(_)));
    if tick {
        let on = held(a, m, p) == "true";
        let (key, id) = (slot(m, p), format!("chk{}", slot(m, p)));
        return row().h(40.0).center_y().child(check(th, if on { b'x' } else { b' ' }).key(id).role("checkbox").checked(on).label(m.def.label(p)).cursor(Cursor::Pointer).on_press(move |s: &mut App| hold(s, key.clone(), if on { "" } else { "true" })));
    }
    input(a, m, p, if k.contains("date") || matches!(k, "due" | "start" | "end") { "YYYY-MM-DD" } else { "" })
}

fn label(a: &App, m: &Me, f: &Field, bad: bool, more: bool) -> El {
    let th = &a.th;
    let mut head = row().w_full().h(24.0).gap(4.0).center_y().child(text(if f.prop == NAME { tr("Name").to_string() } else { m.def.label(&f.prop) }).font(UI).color(th.text));
    if f.required {
        head = head.child(text("*").font(UI).color(th.label("red").1));
    }
    if bad {
        head = head.child(text(tr("Needed")).font(SMALL).color(th.label("red").1).pl(4.0));
    }
    if more {
        let (me, p, id) = (m.clone(), f.prop.clone(), format!("fm{}", f.prop));
        head = head.child(spacer()).child(icon_btn(a, "more", tr("Field options"), &id).size(24.0, 24.0).on_press(move |s: &mut App, tx: &mut Tx| {
            s.db_on = me.key.clone();
            act(s, tx, &me, "formmore", &p, "");
        }));
    }
    let mut c = col().w_full().gap(4.0).child(head);
    if !f.help.is_empty() {
        c = c.child(text(f.help.clone()).font(SMALL).color(th.mut_).wrap());
    }
    c
}

pub fn view(a: &App, m: &Me) -> El {
    let bad = if a.form_tried { missing(a, m) } else { Vec::new() };
    let name = Field { prop: NAME.into(), help: String::new(), required: true };
    let mut c = col().w_full().max_w(560.0).gap(16.0).child(col().w_full().gap(4.0).child(label(a, m, &name, bad.iter().any(|p| p == NAME), false)).child(input(a, m, NAME, "")));
    for f in fields(a, m) {
        c = c.child(col().w_full().gap(4.0).child(label(a, m, &f, bad.contains(&f.prop), true)).child(control(a, m, &f.prop)));
    }
    let (me, me2) = (m.clone(), m.clone());
    let choose = button(a, "formfields", tr("Choose fields"), false).on_press(move |s: &mut App, tx: &mut Tx| {
        s.db_on = me.key.clone();
        act(s, tx, &me, "formfields", "", "");
    });
    let go = button(a, "formadd", tr("Add"), true).on_press(move |s: &mut App, tx: &mut Tx| {
        s.db_on = me2.key.clone();
        submit(s, tx, &me2);
    });
    el().w_full().child(c.child(row().w_full().pt(4.0).child(choose).child(spacer()).child(go)))
}

pub fn act(s: &mut App, tx: &mut Tx, m: &Me, id: &str, p: &str, v: &str) {
    let mut list = fields(s, m);
    let at = list.iter().position(|f| f.prop == p);
    match (id, at) {
        ("formset", _) => {
            let held = held(s, m, p);
            let new = if m.def.kind(p) == "relation" { toggled(&held, v) } else { v.to_string() };
            hold(s, slot(m, p), &new);
        }
        ("formfields", _) => {
            let items = crate::grid::all_props(s, m).into_iter().filter(|p| p.starts_with("note.") && !m.def.fixed(p)).map(|p| mi(if list.iter().any(|f| f.prop == p) { "tick" } else { "" }, &cap(&m.def.label(&p)), format!("db:formfield|{p}"))).collect();
            s.menu = Some(Menu { key: Some("formfields".into()), at: [0.0; 4], items, sel: 0 });
        }
        ("formfield", at) => {
            match at {
                Some(i) => {
                    list.remove(i);
                }
                None => list.push(Field { prop: p.into(), help: String::new(), required: false }),
            }
            save(s, tx, list);
        }
        ("formmore", Some(i)) => {
            let mut items = vec![mi(if list[i].required { "tick" } else { "" }, tr("Required"), format!("db:formreq|{p}")), mi("edit-value", tr("Help text"), format!("db:formhelp|{p}"))];
            if i > 0 {
                items.push(mi("line-up", tr("Move up"), format!("db:formup|{p}")));
            }
            items.push(mi("remove", tr("Remove from form"), format!("db:formfield|{p}")));
            s.menu = Some(Menu { key: Some(format!("fm{p}")), at: [0.0; 4], items, sel: 0 });
        }
        ("formreq", Some(i)) => {
            list[i].required = !list[i].required;
            save(s, tx, list);
        }
        ("formup", Some(i)) if i > 0 => {
            list.swap(i, i - 1);
            save(s, tx, list);
        }
        ("formhelp", Some(i)) => s.input(tr("Help text"), tr("Shown under the label, or leave empty"), &list[i].help, &format!("db:formhelp|{p}"), tx),
        _ => {}
    }
}

pub fn help(s: &mut App, tx: &mut Tx, m: &Me, p: &str, v: &str) {
    let mut list = fields(s, m);
    if let Some(f) = list.iter_mut().find(|f| f.prop == p) {
        f.help = v.into();
        save(s, tx, list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_fields_survive_the_file() {
        let v = vec![Field { prop: "note.owner".into(), help: "Who: one name".into(), required: true }, Field { prop: "note.due".into(), help: String::new(), required: false }];
        let mut y = map(&[("type", "form")]);
        y.put("fields", written(v.clone()));
        let back = base::read(&base::write(&y)).unwrap();
        assert_eq!(parsed(back.list("fields")), v);
        assert_eq!(written(Vec::new()), None);
    }

    #[test]
    fn choosing_a_link_twice_takes_it_out() {
        let one = toggled("", "[[A]]");
        let two = toggled(&one, "[[B]]");
        assert_eq!(two, "[[A]]\n[[B]]");
        assert_eq!(toggled(&two, "[[A]]"), "[[B]]");
    }
}
