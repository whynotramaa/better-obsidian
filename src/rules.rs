use rune::Tx;

use crate::lang::{tr, trf};
use crate::app::{App, Ask, today};
use crate::base::{At, Def, Y, map};
use crate::grid::{amend, file_text, load};
use crate::note::{Val, set_prop};

const TODAY: &str = "today";

pub fn list(d: &Def) -> &[Y] {
    match d.mike("rules") {
        Some(Y::L(l)) => l,
        _ => &[],
    }
}

pub fn say(d: &Def, r: &Y) -> String {
    let to = match r.str("to") {
        TODAY => tr("today's date").to_string(),
        "" => tr("nothing").to_string(),
        v => v.to_string(),
    };
    trf("When {} is {}, set {} to {}", &[&d.label(r.str("when")), &r.str("is"), &d.label(r.str("set")), &to])
}

fn fired(rules: &[Y], key: &str, val: &Val, day: &str) -> Vec<(String, Option<Val>)> {
    let now: Vec<String> = val.items().iter().map(|x| x.to_lowercase()).collect();
    let mut out: Vec<(String, Option<Val>)> = Vec::new();
    for r in rules {
        let (set, is) = (r.str("set"), Val::parse(r.str("is")).show().to_lowercase());
        if !r.str("when").eq_ignore_ascii_case(key) || set.eq_ignore_ascii_case(key) || !now.contains(&is) || out.iter().any(|x| x.0 == set) {
            continue;
        }
        let to = match r.str("to") {
            TODAY => Some(Val::Text(day.into())),
            "" => None,
            v => Some(Val::parse(v)),
        };
        out.push((set.into(), to));
    }
    out
}

pub fn apply(s: &mut App, path: &str, key: &str, val: &Val, tx: &mut Tx) {
    let Some(id) = s.ix.ids.get(path).copied() else { return };
    let mut todo: Vec<(String, Option<Val>)> = Vec::new();
    for f in s.ix.files.iter().filter(|f| f.ends_with(".base")) {
        let Some(d) = file_text(s, f).and_then(|t| load(s, &format!("f:{f}"), &t)) else { continue };
        let x = At { ix: &s.ix, n: &s.ix.notes[id as usize], id, def: &d, deep: 0 };
        if list(&d).is_empty() || !d.filt.iter().all(|f| x.pass(f)) {
            continue;
        }
        let new: Vec<_> = fired(list(&d), key, val, &today().to_string()).into_iter().filter(|n| todo.iter().all(|t| t.0 != n.0)).collect();
        todo.extend(new);
    }
    for (k, v) in todo {
        s.change_text(path, |t| set_prop(t, &k, v.as_ref()), tx);
    }
}

fn keep(s: &mut App, tx: &mut Tx, f: impl FnOnce(&mut Vec<Y>)) {
    amend(s, tx, |y, _| {
        let m = y.at("mike", Y::M(Vec::new()));
        let l = m.at("rules", Y::L(Vec::new())).vec();
        f(l);
        if l.is_empty() {
            m.put("rules", None);
        }
    });
    s.ask = Some(Ask::Rules);
}

pub fn add(s: &mut App, tx: &mut Tx, when: &str, is: &str, set: &str, to: &str) {
    let bare = |p: &str| p.strip_prefix("note.").unwrap_or(p).to_string();
    let rule = map(&[("when", &bare(when)), ("is", is), ("set", &bare(set)), ("to", if to.eq_ignore_ascii_case(TODAY) { TODAY } else { to })]);
    keep(s, tx, |l| l.push(rule));
}

pub fn remove(s: &mut App, tx: &mut Tx, i: &str) {
    let Ok(i) = i.parse::<usize>() else { return };
    keep(s, tx, |l| {
        if i < l.len() {
            l.remove(i);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_fires_only_when_its_value_arrives() {
        let y = crate::base::read("r:\n  - when: status\n    is: Done\n    set: finished\n    to: today\n  - when: status\n    is: Done\n    set: status\n    to: Again\n  - when: urgent\n    is: true\n    set: rank\n    to: 1\n").unwrap();
        let r = y.list("r");
        let day = "2026-01-02";
        assert_eq!(fired(r, "status", &Val::Text("done".into()), day), [("finished".to_string(), Some(Val::Text(day.into())))]);
        assert_eq!(fired(r, "urgent", &Val::Bool(true), day), [("rank".to_string(), Some(Val::Num(1.0)))]);
        assert!(fired(r, "status", &Val::Text("Doing".into()), day).is_empty());
        assert!(fired(r, "status", &Val::Null, day).is_empty());
    }
}
