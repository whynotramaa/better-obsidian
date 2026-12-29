use rune::{El, Key, SharedWindowSpec, Tx, col, row, text};

use crate::lang::{tr, trf};
use crate::app::{App, today};
use crate::theme::SMALL;
use crate::ui::{button, field};

const WINDOW: &str = "capture";
const INBOX: &str = "Inbox.md";

pub fn append(old: &str, line: &str) -> String {
    let gap = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    let mark = if line.starts_with(['-', '*', '#', '>']) { "" } else { "- " };
    format!("{old}{gap}{mark}{line}\n")
}

pub fn open(_: &mut App, tx: &mut Tx) {
    let spec = SharedWindowSpec::new(WINDOW, tr("Quick capture"), (520.0, 132.0), view)
        .min_size((380.0, 132.0))
        .on_focus(|_, on, tx| {
            if on {
                tx.focus_when_shown(WINDOW, false);
            }
        });
    tx.open_shared_window(spec);
    tx.focus_window(WINDOW);
    tx.focus_when_shown(WINDOW, false);
}

fn view(a: &App, _: &mut rune::Cx<App>) -> El {
    let th = &a.th;
    let target = if a.set.capture_inbox { tr("Inbox note") } else { tr("today's note") };
    let input = field(a, &a.capture, WINDOW, tr("Type a thought, then press Enter"))
        .grow(1.0)
        .on_edit_opt(|s: &mut App| Some(&mut s.capture))
        .on_submit(save)
        .on_input_key(|_: &mut App, ev, tx| {
            let out = ev.key == Key::Escape;
            if out {
                tx.close_window();
            }
            out
        });
    col()
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(12.0)
        .fill(th.float)
        .child(row().w_full().h(40.0).px(12.0).radius(10.0).fill(th.sunk).border(1.0, th.line).center_y().child(input))
        .child(row().w_full().h(36.0).gap(8.0).center_y().child(text(trf("Adds to {}. Esc closes.", &[&target])).font(SMALL).color(th.mut_).truncate().grow(1.0)).child(button(a, "capture-save", tr("Save"), true).on_press(save)))
}

fn save(a: &mut App, tx: &mut Tx) {
    let line = a.capture.text.trim().to_string();
    if line.is_empty() {
        return tx.close_window();
    }
    if a.root.is_none() {
        return a.say(tr("Open a folder first"), tx);
    }
    let path = if a.set.capture_inbox { INBOX.to_string() } else { a.daily_path(today()) };
    if a.is_sealed(&path) {
        return a.say(tr("Unlock that note first"), tx);
    }
    if a.docs.contains_key(&*path) {
        a.change_text(&path, |t| append(t, &line), tx);
    } else {
        let seed = if a.set.capture_inbox { String::new() } else { a.daily_seed(&path) };
        a.send(crate::vault::Cmd::Append { path, line, seed });
    }
    a.capture = Default::default();
    tx.close_window();
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds_a_line_at_the_end_without_gluing_it_to_the_last() {
        assert_eq!(super::append("", "milk"), "- milk\n");
        assert_eq!(super::append("# Day", "milk"), "# Day\n- milk\n");
        assert_eq!(super::append("a\n", "- [ ] call"), "a\n- [ ] call\n");
    }
}
