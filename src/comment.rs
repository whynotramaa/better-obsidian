use rune::{Cursor, El, Key, ScrollSpec, TextEdit, Tx, col, el, row, text};

use crate::lang::{tr, trf};
use crate::app::App;
use crate::block::icon_btn;
use crate::md::{self, Kind, R};
use crate::theme::{SMALL, SMALL_M, UI, UI_R};
use crate::ui::{button, field};

const OPEN: &str = "%%comment";

#[derive(Debug, PartialEq)]
pub struct Thread {
    pub at: R,
    pub id: Option<String>,
    pub done: bool,
    pub entries: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Side {
    draft: TextEdit,
    target: Option<usize>,
    reply: Option<(usize, TextEdit)>,
    done: bool,
    shown: Option<String>,
}

pub fn threads(t: &str) -> Vec<Thread> {
    md::blocks(t, md::front(t))
        .into_iter()
        .filter(|b| b.kind == Kind::Comment)
        .filter_map(|b| {
            let mut lines = t[b.at.clone()].lines();
            let head = lines.next()?.strip_prefix(OPEN).filter(|h| h.is_empty() || h.starts_with(' '))?;
            let id = head.split_whitespace().find_map(|w| w.strip_prefix('^')).map(String::from);
            let done = head.split_whitespace().any(|w| w == "resolved");
            let mut entries: Vec<(String, String)> = Vec::new();
            for l in lines.map(str::trim).filter(|l| !l.is_empty() && *l != "%%") {
                match (l.split_once(" | "), entries.last_mut()) {
                    (Some((when, what)), _) => entries.push((when.into(), what.into())),
                    (None, Some(last)) => last.1 = format!("{} {l}", last.1),
                    (None, None) => entries.push((String::new(), l.into())),
                }
            }
            Some(Thread { at: b.at, id, done, entries })
        })
        .collect()
}

fn entry(what: &str, now: &str) -> String {
    format!("{now} | {}", what.split_whitespace().collect::<Vec<_>>().join(" ").replace("%%", "% %"))
}

fn id_at_end(s: &str) -> Option<&str> {
    let w = s.trim_end().rsplit([' ', '\n']).next()?;
    let id = w.strip_prefix('^')?;
    (!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')).then_some(id)
}

fn pin(t: &str, at: usize, new: &str) -> Option<(String, String)> {
    let bs = md::blocks(t, md::front(t));
    let i = bs.iter().rposition(|b| b.at.start <= at && !matches!(b.kind, Kind::Blank | Kind::Comment | Kind::Rule))?;
    let b = &bs[i];
    let after = bs.get(i + 1).map(|n| t[n.at.clone()].trim()).filter(|s| s.starts_with('^'));
    if let Some(id) = id_at_end(&t[b.at.clone()]).or_else(|| after.and_then(id_at_end)) {
        return Some((t.to_string(), id.to_string()));
    }
    let end = b.at.start + t[b.at.clone()].trim_end().len();
    let sep = if matches!(b.kind, Kind::Para | Kind::Item | Kind::Head(_) | Kind::Quote) { " " } else { "\n" };
    Some((format!("{}{sep}^{new}{}", &t[..end], &t[end..]), new.to_string()))
}

pub fn start(t: &str, at: Option<usize>, what: &str, now: &str, new: &str) -> String {
    let (mut out, id) = at.and_then(|at| pin(t, at, new)).map_or_else(|| (t.to_string(), String::new()), |(t, id)| (t, format!(" ^{id}")));
    while !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    format!("{out}{OPEN}{id}\n{}\n%%\n", entry(what, now))
}

pub fn reply(t: &str, n: usize, what: &str, now: &str) -> String {
    let Some(x) = threads(t).into_iter().nth(n) else { return t.into() };
    let body = t[x.at.clone()].trim_end().strip_suffix("%%").unwrap_or(&t[x.at.clone()]).trim_end();
    format!("{}{body}\n{}\n%%{}", &t[..x.at.start], entry(what, now), &t[x.at.end..])
}

pub fn resolve(t: &str, n: usize) -> String {
    let Some(x) = threads(t).into_iter().nth(n) else { return t.into() };
    let end = t[x.at.start..].find('\n').map_or(t.len(), |i| x.at.start + i);
    let head = t[x.at.start..end].trim_end();
    let head = if x.done { head.replace(" resolved", "") } else { format!("{head} resolved") };
    format!("{}{head}{}", &t[..x.at.start], &t[end..])
}

pub fn remove(t: &str, n: usize) -> String {
    let all = threads(t);
    let Some(x) = all.get(n) else { return t.into() };
    let after = t[x.at.end..].trim_start_matches('\n');
    let before = t[..x.at.start].trim_end_matches('\n');
    let gap = if after.is_empty() { "\n" } else { "\n\n" };
    let mut out = if before.is_empty() { after.to_string() } else { format!("{before}{gap}{after}") };
    if let Some(id) = x.id.as_deref().filter(|id| id.starts_with("c-") && all.iter().filter(|y| y.id.as_deref() == Some(id)).count() == 1) {
        let mark = format!("^{id}");
        if let Some(i) = out.find(&mark).filter(|i| out[i + mark.len()..].chars().next().is_none_or(char::is_whitespace)) {
            let from = if out[..i].ends_with([' ', '\n']) { i - 1 } else { i };
            out.replace_range(from..i + mark.len(), "");
        }
    }
    out
}

pub fn anchor(t: &str, id: &str) -> Option<R> {
    md::section(t, &format!("^{id}"))
}

fn now() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M").to_string()
}

fn add(a: &mut App, path: &str, tx: &mut Tx) {
    let Some(s) = &mut a.remarks else { return };
    let what = s.draft.text.trim().to_string();
    if what.is_empty() {
        return;
    }
    s.draft = TextEdit::new("");
    let at = s.target.take();
    let new = format!("c-{:06x}", crate::vault::now() & 0xff_ffff);
    a.change_text(path, |t| start(t, at, &what, &now(), &new), tx);
    tx.focus_when_shown("say", false);
}

fn send_reply(a: &mut App, path: &str, tx: &mut Tx) {
    let Some(s) = &mut a.remarks else { return };
    let Some((n, e)) = s.reply.take() else { return };
    if !e.text.trim().is_empty() {
        a.change_text(path, |t| reply(t, n, e.text.trim(), &now()), tx);
    }
}

pub fn show(a: &mut App, path: &str, id: &str, tx: &mut Tx) {
    let done = a.docs.get(path).is_some_and(|d| threads(&d.edit.text).iter().any(|x| x.done && x.id.as_deref() == Some(id)));
    let s = a.remarks.get_or_insert_default();
    s.done |= done;
    s.shown = Some(id.into());
    tx.scroll_into_view(format!("said-{id}"));
}

pub fn on_line(a: &mut App, tx: &mut Tx) {
    let Some(d) = a.doc() else { return };
    if !d.placed {
        return a.say(tr("Click the line you want to comment on first"), tx);
    }
    let at = d.edit.focus.max(d.body());
    let s = a.remarks.get_or_insert_default();
    s.target = Some(at);
    tx.focus_when_shown("say", false);
}

fn quoted(t: &str, at: R) -> String {
    md::plain(t[at].lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim_start_matches(['#', '-', '>', ' ', '*'])).trim_start_matches("[ ] ").trim_start_matches("[x] ").to_string()
}

fn jump(a: &mut App, path: &str, id: &str, tx: &mut Tx) {
    let Some(d) = a.docs.get_mut(path) else { return };
    let Some(r) = anchor(&d.edit.text, id) else { return a.say(tr("That line is no longer in the note"), tx) };
    if d.mode == crate::app::Mode::Read {
        d.mode = crate::app::Mode::Write;
    }
    let at = r.start + d.edit.text[r.clone()].trim_end().len();
    a.jump_to(path, at, tx);
}

fn input_with(a: &App, e: &TextEdit, key: &str, hint: &str, pick: fn(&mut App) -> Option<&mut TextEdit>, send: impl Fn(&mut App, &mut Tx) + Clone + 'static) -> El {
    let f = field(a, e, key, hint).grow(1.0).on_edit_opt(pick).on_submit(send).on_input_key(|s: &mut App, ev, _| {
        let out = ev.key == Key::Escape;
        if out && let Some(x) = &mut s.remarks {
            x.reply = None;
            x.target = None;
        }
        out
    });
    row().w_full().h(36.0).px(10.0).radius(10.0).fill(a.th.sunk).border(1.0, a.th.line).center_y().child(f)
}

fn card(a: &App, s: &Side, path: &str, t: &str, n: usize, x: &Thread) -> El {
    let th = &a.th;
    let shown = x.id.is_some() && x.id == s.shown;
    let mut c = col().w_full().padding(12.0).gap(8.0).radius(12.0).border(1.0, if shown { th.acc } else { th.line }).fill(if x.done { th.panel } else { th.raise });
    if let Some(id) = &x.id {
        c = c.key(format!("said-{id}"));
    }
    let place = x.id.as_deref().map(|id| anchor(t, id).map_or_else(|| tr("Line removed").to_string(), |r| quoted(t, r)));
    let (p, id) = (path.to_string(), x.id.clone());
    let head = row().w_full().h(20.0).gap(8.0).center_y().child(th.ic(if x.id.is_some() { "comment" } else { "note" }, 14.0)).child(text(place.unwrap_or_else(|| tr("Whole note").into())).font(SMALL_M).color(th.mut_).truncate().grow(1.0));
    c = c.child(match id {
        Some(id) => head.key(format!("go{n}")).role("link").label(tr("Go to line")).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| jump(s, &p, &id, tx)),
        None => head,
    });
    for (when, what) in &x.entries {
        c = c.child(col().w_full().gap(1.0).child(text(what.clone()).font(UI_R).color(if x.done { th.mut_ } else { th.text }).wrap()).child(text(when.clone()).font(SMALL).color(th.faint)));
    }
    if let Some((_, e)) = s.reply.as_ref().filter(|r| r.0 == n) {
        let p = path.to_string();
        c = c.child(input_with(a, e, "reply", tr("Reply"), |s| s.remarks.as_mut().and_then(|x| x.reply.as_mut()).map(|r| &mut r.1), move |s, tx| send_reply(s, &p, tx)));
    }
    let (p1, p2) = (path.to_string(), path.to_string());
    let done = x.done;
    let mut foot = row().w_full().gap(6.0).center_y();
    if !done {
        foot = foot.child(button(a, &format!("re{n}"), tr("Reply"), false).h(28.0).px(10.0).on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(x) = &mut s.remarks {
                x.reply = Some((n, TextEdit::new("")));
                tx.focus_when_shown("reply", false);
            }
        }));
    }
    foot = foot
        .child(button(a, &format!("ok{n}"), if done { tr("Reopen") } else { tr("Resolve") }, false).h(28.0).px(10.0).on_press(move |s: &mut App, tx: &mut Tx| s.change_text(&p1, |t| resolve(t, n), tx)))
        .child(el().grow(1.0))
        .child(icon_btn(a, "trash", tr("Delete comment"), &format!("del{n}")).on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(x) = &mut s.remarks {
                x.reply = None;
            }
            s.change_text(&p2, |t| remove(t, n), tx);
        }));
    c.child(foot)
}

pub fn panel(a: &App, path: &str, narrow: bool) -> El {
    let th = &a.th;
    let Some(s) = &a.remarks else { return el() };
    let Some(d) = a.docs.get(path) else { return el() };
    let t = d.text();
    let all = threads(t);
    let head = row().w_full().h(52.0).pl(14.0).pr(10.0).center_y().child(text(tr("Comments")).font(UI).color(th.text).grow(1.0)).child(icon_btn(a, "close", tr("Close comments"), "comments-close").on_press(|s: &mut App| s.remarks = None));
    let mut list = col().w_full().px(12.0).pb(12.0).gap(8.0);
    for (n, x) in all.iter().enumerate().filter(|x| !x.1.done) {
        list = list.child(card(a, s, path, t, n, x));
    }
    let done = all.iter().filter(|x| x.done).count();
    if all.is_empty() {
        list = list.child(text(tr("No comments yet. Right click a line to comment on it.")).font(SMALL).color(th.faint).wrap());
    }
    if done > 0 {
        list = list.child(row().key("resolved").role("button").label(tr("Resolved comments")).w_full().h(28.0).gap(8.0).center_y().cursor(Cursor::Pointer).child(th.icm(if s.done { "down" } else { "right" }, 12.0, th.faint)).child(text(trf("Resolved ({})", &[&done])).font(SMALL_M).color(th.faint)).on_press(|s: &mut App| {
            if let Some(x) = &mut s.remarks {
                x.done = !x.done;
            }
        }));
        if s.done {
            for (n, x) in all.iter().enumerate().filter(|x| x.1.done) {
                list = list.child(card(a, s, path, t, n, x));
            }
        }
    }
    let mut foot = col().w_full().padding(12.0).gap(6.0).border_sides([1.0, 0.0, 0.0, 0.0], th.line);
    if let Some(at) = s.target {
        let line = crate::editor::line_of(t, at.min(t.len()));
        foot = foot.child(row().w_full().h(28.0).gap(8.0).center_y().child(th.ic("comment", 14.0)).child(text(trf("On: {}", &[&quoted(t, line)])).font(SMALL_M).color(th.mut_).truncate().grow(1.0)).child(icon_btn(a, "close", tr("Comment on the whole note instead"), "untarget").on_press(|s: &mut App| {
            if let Some(x) = &mut s.remarks {
                x.target = None;
            }
        })));
    }
    let p = path.to_string();
    let hint = if s.target.is_some() { tr("Comment on this line") } else { tr("Comment on this note") };
    foot = foot.child(input_with(a, &s.draft, "say", hint, |s| s.remarks.as_mut().map(|x| &mut x.draft), move |s, tx| add(s, &p, tx)));
    let base = col().key("comments").h_full();
    let base = if narrow { base.w_full() } else { base.w(300.0).border_sides([0.0, 0.0, 0.0, 1.0], th.line) };
    base.child(head).child(col().key("threads").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(list)).child(foot)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "# Plan\n\nfirst line\n\n- [ ] a task\n\n```\ncode\n```\n";

    #[test]
    fn comments_live_in_the_note_and_leave_no_trace_when_deleted() {
        let at = NOTE.find("task").unwrap();
        let a = start(NOTE, Some(at), "why\nthis %% one?", "2026-01-02 03:04", "c-1");
        assert!(a.contains("- [ ] a task ^c-1\n"), "{a}");
        let x = threads(&a);
        assert_eq!((x.len(), x[0].id.as_deref(), x[0].done), (1, Some("c-1"), false));
        assert_eq!(x[0].entries, [("2026-01-02 03:04".to_string(), "why this % % one?".to_string())]);
        let b = start(&a, Some(at), "again", "t", "c-2");
        assert_eq!(threads(&b)[1].id.as_deref(), Some("c-1"));
        let c = resolve(&reply(&b, 0, "because", "t2"), 0);
        let x = threads(&c);
        assert_eq!((x[0].done, x[0].entries.len(), x[0].entries[1].1.as_str(), x[1].done), (true, 2, "because", false));
        assert!(!threads(&resolve(&c, 0))[0].done);
        let d = remove(&c, 0);
        assert!(d.contains("^c-1") && threads(&d).len() == 1);
        assert_eq!(remove(&d, 0), NOTE);
    }

    #[test]
    fn blocks_get_their_id_on_the_next_line_and_whole_note_comments_get_none() {
        let a = start(NOTE, Some(NOTE.find("code").unwrap()), "x", "t", "c-9");
        assert!(a.contains("```\ncode\n```\n^c-9\n"), "{a}");
        assert_eq!(&a[anchor(&a, "c-9").unwrap()], "```\ncode\n```");
        assert_eq!(remove(&a, 0), NOTE);
        let b = start(NOTE, None, "whole", "t", "c-9");
        assert_eq!(threads(&b)[0].id, None);
        assert!(!b.contains('^'));
        assert_eq!(remove(&b, 0), NOTE);
    }
}
