use std::sync::Arc;

use jiff::civil::{Date, DateTime, Weekday, date};
use jiff::tz::TimeZone;
use jiff::{Span, ZonedDateTime};
use rune::{Cursor, El, ScrollSpec, Tx, col, el, row, text};

use crate::lang::{tr, trf};
use crate::app::{App, Ask, View};
use crate::md;
use crate::note::{Note, Val};
use crate::theme::{SMALL, UI, UI_R};

const MARKS: [&str; 2] = ["⏰", "(@"];

pub struct Reminder {
    pub at: DateTime,
    pub path: Arc<str>,
    pub what: String,
}

impl Reminder {
    fn key(&self) -> String {
        format!("{}\n{}\n{}", self.path, self.at, self.what)
    }
}

pub fn stamp(s: &str) -> Option<DateTime> {
    let s = s.trim_start_matches([' ', '\u{fe0f}', '"']);
    let day: Date = s.get(..10)?.parse().ok()?;
    let time = s.get(10..).and_then(|r| r.strip_prefix([' ', 'T'])).and_then(|r| r.get(..5)).and_then(|t| t.parse::<jiff::civil::Time>().ok());
    Some(day.to_datetime(time.unwrap_or(jiff::civil::time(9, 0, 0, 0))))
}

fn spot(line: &str) -> Option<(usize, usize)> {
    MARKS.iter().find_map(|m| line.find(m).map(|i| (i, m.len())))
}

pub fn in_line(line: &str) -> Option<DateTime> {
    spot(line).and_then(|(i, n)| stamp(&line[i + n..]))
}

pub fn mark(at: DateTime) -> String {
    format!("⏰ {}", at.strftime("%Y-%m-%d %H:%M"))
}

pub fn label(at: DateTime) -> String {
    let year = if at.year() == ZonedDateTime::now().year() { "" } else { " %Y" };
    crate::lang::date(&at.strftime(&format!("%-d %b{year} %H:%M")).to_string())
}

pub fn set_line(line: &str, at: DateTime) -> String {
    let Some((i, n)) = spot(line).filter(|_| in_line(line).is_some()) else {
        let (body, id) = line.rfind(" ^").map_or((line, ""), |i| line.split_at(i));
        return format!("{} {}{id}", body.trim_end(), mark(at));
    };
    let rest = &line[i + n..];
    let rest = rest.trim_start_matches([' ', '\u{fe0f}']);
    let used = if rest.get(10..16).is_some_and(|t| t.get(1..).is_some_and(|t| t.parse::<jiff::civil::Time>().is_ok())) { 16 } else { 10 };
    let tail = &rest[used..];
    let tail = if &line[i..i + n] == "(@" { tail.strip_prefix(')').unwrap_or(tail) } else { tail };
    format!("{}{}{tail}", &line[..i], mark(at))
}

fn clock(s: &str, bare: bool) -> Option<(i8, i8)> {
    let (s, pm) = match (s.strip_suffix("am"), s.strip_suffix("pm")) {
        (Some(x), _) => (x, Some(false)),
        (_, Some(x)) => (x, Some(true)),
        _ => (s, None),
    };
    let (h, m) = match s.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?),
        Some(_) => return None,
        None if pm.is_some() || bare => (s.parse::<i8>().ok()?, 0),
        None => return None,
    };
    let h = match pm {
        Some(_) if !(1..=12).contains(&h) => return None,
        Some(pm) => h % 12 + if pm { 12 } else { 0 },
        None => h,
    };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

pub fn when(phrase: &str, now: DateTime) -> Option<DateTime> {
    let low = phrase.to_lowercase().replace(" am", "am").replace(" pm", "pm");
    let mut w: Vec<&str> = low.split_whitespace().filter(|w| !matches!(*w, "at" | "on")).collect();
    if let ["in", n, unit] = w[..] {
        let n: i64 = n.parse().ok().filter(|n| (1..=10_000).contains(n))?;
        let span = match unit.trim_end_matches('s') {
            "min" | "minute" => Span::new().try_minutes(n),
            "hour" => Span::new().try_hours(n),
            "day" => Span::new().try_days(n),
            "week" => Span::new().try_weeks(n),
            _ => return None,
        };
        return now.checked_add(span.ok()?).ok();
    }
    let today = now.date();
    let ahead = |n: i64| today.checked_add(Span::new().days(n)).ok();
    let days = [Weekday::Monday, Weekday::Tuesday, Weekday::Wednesday, Weekday::Thursday, Weekday::Friday, Weekday::Saturday, Weekday::Sunday];
    let mut hour = (9, 0);
    let mut day = None;
    if w.starts_with(&["next", "week"]) {
        day = ahead(7);
        w.drain(..2);
    } else if let Some(first) = w.first().copied() {
        day = match first {
            "today" => Some(today),
            "tonight" => {
                hour = (20, 0);
                Some(today)
            }
            "tomorrow" => ahead(1),
            x => days.iter().position(|d| format!("{d:?}").to_lowercase() == x).and_then(|i| {
                let gap = (i as i64 - today.weekday().to_monday_zero_offset() as i64).rem_euclid(7);
                ahead(if gap == 0 { 7 } else { gap })
            }).or_else(|| x.parse::<Date>().ok().filter(|_| x.len() == 10)),
        };
        if day.is_some() {
            w.remove(0);
        }
    }
    let time = match w[..] {
        [] => None,
        [t] => Some(clock(t, day.is_some())?),
        _ => return None,
    };
    if day.is_none() && time.is_none() {
        return None;
    }
    let (h, m) = time.unwrap_or(hour);
    let at = |d: Date| date(d.year(), d.month(), d.day()).at(h, m, 0, 0);
    match day {
        Some(d) => Some(at(d)),
        None if at(today) > now => Some(at(today)),
        None => ahead(1).map(at),
    }
}

pub fn of(n: &Note) -> impl Iterator<Item = Reminder> {
    let note = n.prop("reminder").map(Val::show).and_then(|v| stamp(&v)).map(|at| Reminder { at, path: n.path.clone(), what: String::new() });
    let tasks = n.tasks.iter().filter(|t| !t.done()).filter_map(|t| t.remind.map(|at| Reminder { at, path: n.path.clone(), what: t.text.to_string() }));
    note.into_iter().chain(tasks)
}

fn ms(at: DateTime) -> Option<i64> {
    at.to_zoned_datetime(TimeZone::system()).ok().map(|z| z.timestamp().as_millisecond())
}

pub fn arm(a: &mut App, start: bool, tx: &mut Tx) {
    let now = ZonedDateTime::now().datetime();
    let mut all: Vec<Reminder> = a.ix.notes.iter().filter(|n| !a.is_tmpl(&n.path)).flat_map(|n| of(n)).collect();
    all.sort_by_key(|r| r.at);
    let told = a.vs().told;
    let due: Vec<&Reminder> = all.iter().filter(|r| r.at <= now && !told.contains(&r.key())).collect();
    if !due.is_empty() {
        announce(a, &due, start, tx);
    }
    let keep: Vec<String> = all.iter().filter(|r| r.at <= now).map(Reminder::key).collect();
    if keep != told {
        a.vs_mut().told = keep;
        a.store();
    }
    let Some(next) = all.iter().find(|r| r.at > now).and_then(|r| ms(r.at)) else { return };
    let wake = next.min(crate::vault::now() + 300_000);
    if a.armed.is_none_or(|t| wake < t || t <= crate::vault::now()) {
        a.armed = Some(wake);
        a.later((wake - crate::vault::now()).max(0) as f64 / 1000.0 + 0.05, tx, move |a, tx| {
            if a.armed == Some(wake) {
                a.armed = None;
                arm(a, false, tx);
            }
        });
    }
}

fn announce(a: &mut App, due: &[&Reminder], start: bool, tx: &mut Tx) {
    let lines: Vec<(String, String, String)> = due
        .iter()
        .rev()
        .take(20)
        .map(|r| {
            let name = a.ix.get(&r.path).map_or_else(String::new, |n| a.name_of(n));
            let what = if r.what.is_empty() { name.clone() } else { r.what.clone() };
            (r.path.to_string(), what, format!("{name}, {}", label(r.at)))
        })
        .collect();
    let posts: Vec<_> = lines
        .iter()
        .take(3)
        .map(|(path, what, sub)| rune_notify::Notification::new(format!("mike-{:x}", crate::vault::hash(&format!("{path}{what}{sub}"))), what.clone()).body(sub.clone()).info("path", path.clone()).sound(true))
        .collect();
    rune_notify::permission(move |_| {
        for n in &posts {
            rune_notify::post(n);
        }
    });
    if start {
        a.ask = Some(Ask::Missed(lines));
    } else {
        let (path, what, _) = &lines[0];
        a.say_with(trf("Reminder: {}", &[&what]), &format!("open:{path}"), tx);
    }
}

pub fn listen(handle: rune::AppHandle<App>) {
    let _ = rune_notify::register(&rune_notify::Identity::new("mike", "Mike"));
    rune_notify::on_click(move |click| {
        let Some(path) = click.get("path").map(str::to_string) else { return };
        handle.update(move |a, tx| {
            a.ask = None;
            a.open(View::Note(path), false, tx);
            rune_notify::bring_to_front();
        });
    });
}

pub fn set(a: &mut App, path: &str, phrase: &str, tx: &mut Tx) {
    let Some(at) = when(phrase, ZonedDateTime::now().datetime()).or_else(|| stamp(phrase)) else { return a.say(tr("Try a time like tomorrow 9am or 2026-12-30 09:00"), tx) };
    let caret = a.docs.get(path).map(|d| d.edit.focus);
    let task = caret.and_then(|c| {
        let t = a.docs[path].text();
        md::blocks(t, md::front(t)).into_iter().find(|b| b.task.is_some() && b.at.start <= c && c <= b.at.end).map(|b| b.at)
    });
    match task {
        Some(r) => a.change_text(path, |t| format!("{}{}{}", &t[..r.start], set_line(&t[r.clone()], at), &t[r.end..]), tx),
        None => a.set_prop(path, "reminder", Some(Val::Text(at.strftime("%Y-%m-%d %H:%M").to_string())), tx),
    }
    a.say(trf("Reminder set for {}", &[&label(at)]), tx);
}

pub fn missed(a: &App, list: &[(String, String, String)]) -> El {
    let th = &a.th;
    let mut c = col().w_full().gap(2.0);
    for (i, (path, what, sub)) in list.iter().enumerate() {
        let p = path.clone();
        c = c.child(row().key(format!("missed{i}")).role("button").label(what.clone()).w_full().min_h(52.0).px(10.0).gap(11.0).radius(10.0).center_y().hover_fill(th.sel).cursor(Cursor::Pointer).child(th.ic("reminder", 20.0)).child(col().grow(1.0).min_w(0.0).child(text(what.clone()).font(UI).color(th.text).truncate()).child(text(sub.clone()).font(SMALL).color(th.mut_).truncate())).on_press(move |s: &mut App, tx: &mut Tx| {
            s.ask = None;
            s.open(View::Note(p.clone()), false, tx);
        }));
    }
    if list.is_empty() {
        c = c.child(text(tr("Nothing was missed")).font(UI_R).color(th.mut_));
    }
    el().key("missed").w_full().max_h(330.0).scroll(ScrollSpec::default()).child(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reminders_and_plain_phrases() {
        let now = date(2026, 12, 28).at(14, 0, 0, 0);
        let at = |d: i8, h: i8, m: i8| Some(date(2026, 12, d).at(h, m, 0, 0));
        assert_eq!(in_line("call ⏰ 2026-12-30 09:15 ^a"), at(30, 9, 15));
        assert_eq!(in_line("call (@2026-12-30 18:00)"), at(30, 18, 0));
        assert_eq!(in_line("call ⏰ 2026-12-30"), at(30, 9, 0));
        assert_eq!(in_line("call 2026-12-30 09:00"), None);
        for (p, want) in [("tomorrow 9am", at(29, 9, 0)), ("Tomorrow at 9:30 pm", at(29, 21, 30)), ("18:30", at(28, 18, 30)), ("9am", at(29, 9, 0)), ("friday", at(1, 0, 0).map(|_| date(2027, 1, 1).at(9, 0, 0, 0))), ("monday 8", Some(date(2027, 1, 4).at(8, 0, 0, 0))), ("in 2 hours", at(28, 16, 0)), ("next week", Some(date(2027, 1, 4).at(9, 0, 0, 0))), ("2026-12-31 07:00", at(31, 7, 0)), ("tonight", at(28, 20, 0))] {
            assert_eq!(when(p, now), want, "{p}");
        }
        for p in ["", "9", "soon", "tomorrow banana", "25:00", "13pm", "in 0 days", "rust notes"] {
            assert_eq!(when(p, now), None, "{p}");
        }
        let new = date(2027, 1, 2).at(10, 5, 0, 0);
        assert_eq!(set_line("- [ ] call ⏰ 2026-12-30 09:15 📅 2026-12-30", new), "- [ ] call ⏰ 2027-01-02 10:05 📅 2026-12-30");
        assert_eq!(set_line("- [ ] call (@2026-12-30 09:15) now", new), "- [ ] call ⏰ 2027-01-02 10:05 now");
        assert_eq!(set_line("- [ ] call ^x1", new), "- [ ] call ⏰ 2027-01-02 10:05 ^x1");
    }
}
