use rune::{El, Tx, row};

use crate::lang::{tr, trf};
use crate::app::{ACTIONS, App};
use crate::block::Src;
use crate::note::{Val, stem};
use crate::ui;

#[derive(Debug, PartialEq)]
struct Spec<'a> {
    name: &'a str,
    kind: &'a str,
    action: &'a str,
}

fn parse(body: &str) -> Spec<'_> {
    let get = |key: &str| body.lines().find_map(|l| l.trim().split_once(' ').filter(|x| x.0.trim_end_matches(':') == key).map(|x| x.1.trim())).unwrap_or("");
    Spec { name: get("name"), kind: get("type"), action: get("action") }
}

pub fn block(a: &App, body: &str, src: &Src, end: usize, k: u64) -> El {
    let spec = parse(body);
    let name = if spec.name.is_empty() { tr("Button") } else { spec.name };
    let (path, kind, action) = (src.path.clone(), spec.kind.to_lowercase(), spec.action.to_string());
    row().w_full().child(ui::button(a, &format!("run{k}"), name, false).on_press(move |s: &mut App, tx: &mut Tx| run(s, &path, end, &kind, &action, tx)))
}

fn run(a: &mut App, path: &str, end: usize, kind: &str, action: &str, tx: &mut Tx) {
    match kind {
        "link" if action.starts_with("[[") => a.follow(path, &format!("n:{}", action.trim_matches(['[', ']'])), false, tx),
        "link" => a.web(action, tx),
        "command" => match ACTIONS.iter().find(|x| x.1.eq_ignore_ascii_case(action.split_once(": ").map_or(action, |x| x.1))) {
            Some(x) => a.act(x.0, tx),
            None => a.say(trf("Mike has no command called \"{}\"", &[&action]), tx),
        },
        "template" => match a.templates().iter().find(|n| a.name_of(n).eq_ignore_ascii_case(action)) {
            Some(n) => {
                let new = a.fill(&n.text, stem(path));
                a.change_text(path, |t| if t.is_char_boundary(end) { format!("{}\n\n{}\n\n{}", t[..end].trim_end(), new.trim(), t[end..].trim_start()) } else { t.into() }, tx);
            }
            None => a.say(trf("There is no template called \"{}\"", &[&action]), tx),
        },
        "property" | "set property" => match action.split_once([':', '=']) {
            Some((k, v)) => a.set_prop(path, k.trim(), Some(Val::parse(v.trim())), tx),
            None => a.say(tr("Write the action as name: value"), tx),
        },
        _ => a.say(tr("This button has no type Mike knows"), tx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_block_reads_both_spellings() {
        let want = Spec { name: "Mark done", kind: "set property", action: "status: Done" };
        assert_eq!(parse("name Mark done\ntype set property\naction status: Done\n"), want);
        assert_eq!(parse("name: Mark done\ntype: set property\naction: status: Done"), want);
        assert_eq!(parse("nameless x").name, "");
    }
}
