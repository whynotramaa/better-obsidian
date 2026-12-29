use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use jiff::ToSpan;
use jiff::civil::Date;
use rune::{Cursor, El, FileDialogOptions, Key, KeyEvent, ScrollSpec, Tx, col, el, row, spacer, text};

use crate::lang::{date, tr, trf, trn};
use crate::app::{App, View, moment, today};
use crate::bits::{self, Desk};
use crate::block::{self, Src, blocks, icon_btn, note_icon, note_row};
use crate::grid::{first, nav};
use crate::md;
use crate::note::{Note, dir, join, stem};
use crate::theme::{SMALL, SMALL_M, UI, UI_R, ts};
use crate::vault::Cmd;
use crate::{docx, pdf};

fn weekly_path(a: &App, d: Date) -> String {
    let c = a.obsidian("plugins/periodic-notes/data.json");
    let c = &c["weekly"];
    let f = c["format"].as_str().filter(|s| !s.is_empty()).unwrap_or("gggg-[W]ww").to_string();
    let folder = c["folder"].as_str().filter(|s| !s.is_empty()).map_or_else(|| dir(&a.daily_path(d)).to_string(), |s| s.trim_matches('/').to_string());
    let z = d.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap_or_else(|_| jiff::ZonedDateTime::now());
    join(&folder, &format!("{}.md", moment(&z, &f)))
}

pub fn weekly(a: &mut App, d: Date, tx: &mut Tx) {
    let p = weekly_path(a, d);
    if a.ix.get(&p).is_some() {
        return a.open(View::Note(p), false, tx);
    }
    a.settle();
    a.send(Cmd::Create { path: p, text: String::new(), open: true });
}

fn gist(n: &Note) -> String {
    md::plain(n.body().lines().find(|l| !l.trim().is_empty() && !l.starts_with(['#', '`', '<'])).unwrap_or("").trim_start_matches(['-', '*', '>', ' ']).trim_start_matches("[ ] ").trim_start_matches("[x] "))
}

fn date_of(ms: i64) -> Option<Date> {
    Some(jiff::Timestamp::from_millisecond(ms).ok()?.to_zoned_datetime(jiff::tz::TimeZone::system()).date())
}

pub fn calendar(a: &App) -> El {
    let th = &a.th;
    let f = first(a);
    let start = f.checked_sub((f.weekday().to_monday_zero_offset() as i32).days()).unwrap_or(f);
    let weeks = if start.checked_add(35.days()).is_ok_and(|d| d.first_of_month() == f) { 6 } else { 5 };
    let mut due: BTreeMap<&str, Vec<(&Note, &str)>> = BTreeMap::new();
    let mut wrote: BTreeMap<Date, Vec<u32>> = BTreeMap::new();
    let hi = f.last_of_month();
    for (i, n) in a.ix.notes.iter().enumerate() {
        for t in n.tasks.iter().filter(|t| !t.due.is_empty() && !t.done()) {
            due.entry(&t.due).or_default().push((n, &t.text));
        }
        if let Some(d) = date_of(n.mtime).filter(|d| *d >= f && *d <= hi) {
            wrote.entry(d).or_default().push(i as u32);
        }
    }
    let mut c = col().w_full().radius(12.0).border(1.0, th.line).clip_rounded(12.0);
    c = c.child(row().w_full().h(32.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(row().w(44.0).h(32.0).center().child(text(tr("Week")).font(SMALL).color(th.faint))).children([tr("Mon"), tr("Tue"), tr("Wed"), tr("Thu"), tr("Fri"), tr("Sat"), tr("Sun")].map(|d| row().flex_basis(0.0).grow(1.0).h(32.0).px(10.0).center_y().child(text(d).font(SMALL_M).color(th.mut_)))));
    for w in 0..weeks {
        let mon = start.checked_add((w * 7).days()).unwrap_or(start);
        let made = a.ix.get(&weekly_path(a, mon)).is_some();
        let line = [0.0, 0.0, if w + 1 < weeks { 1.0 } else { 0.0 }, 0.0];
        let mut r = row().w_full().min_h(92.0).border_sides(line, th.line);
        r = r.child(
            col().key(format!("wk{w}")).role("button").label(trf("Weekly note, week {}", &[&mon.iso_week_date().week()])).w(44.0).pt(8.0).items_center().border_sides([0.0, 1.0, 0.0, 0.0], th.line).cursor(Cursor::Pointer).hover_fill(th.sunk).child(text(mon.iso_week_date().week().to_string()).font(SMALL_M).color(if made { th.text } else { th.faint })).on_press(move |s: &mut App, tx: &mut Tx| weekly(s, mon, tx)),
        );
        for i in 0..7 {
            let d = mon.checked_add(i.days()).unwrap_or(mon);
            let now = d == today();
            let mut num = row().size(24.0, 24.0).radius(12.0).center().child(text(d.day().to_string()).font(SMALL_M).color(if now { th.onacc } else if d.month() == f.month() { th.text } else { th.faint }));
            if now {
                num = num.fill(th.acc);
            }
            let mut b = col().key(format!("cal{d}")).role("button").label(trf("Daily note for {}", &[&d])).flex_basis(0.0).grow(1.0).min_w(0.0).padding(5.0).gap(3.0).border_sides([0.0, if i < 6 { 1.0 } else { 0.0 }, 0.0, 0.0], th.line).cursor(Cursor::Pointer).hover_fill(th.sunk.alpha(0.6)).child(num);
            if let Some(n) = a.ix.get(&a.daily_path(d)) {
                let g = gist(n);
                b = b.child(col().w_full().min_w(0.0).px(6.0).py(3.0).radius(7.0).fill(th.sunk).child(text(if g.is_empty() { tr("Daily note").into() } else { g }).font(SMALL).color(th.mut_).wrap().max_lines(2)));
            }
            let v = due.get(d.to_string().as_str()).map(Vec::as_slice).unwrap_or_default();
            for (_, t) in v.iter().take(2) {
                b = b.child(row().w_full().px(6.0).h(22.0).gap(5.0).center_y().child(th.icm("todo", 12.0, if d < today() { th.vivid(3) } else { th.mut_ })).child(text(md::plain(t)).font(SMALL).color(th.text).truncate()));
            }
            if v.len() > 2 {
                b = b.child(text(trn(v.len() - 2, "{} more", "{} more in all")).font(SMALL).color(th.faint).px(6.0));
            }
            r = r.child(b.on_press(move |s: &mut App, tx: &mut Tx| s.daily(d, tx)));
        }
        c = c.child(r);
    }
    let mut out = col().w_full().max_w(1080.0).gap(8.0).child(nav(a, date(&f.strftime("%B %Y").to_string()))).child(c);
    if !wrote.is_empty() {
        out = out.child(text(tr("What you wrote")).font(ts(16.0, 24.0, 600.0)).color(th.text).pt(24.0));
    }
    let mut left = 80;
    for (d, mut ids) in wrote.into_iter().rev() {
        if left == 0 {
            break;
        }
        ids.sort_by_key(|i| std::cmp::Reverse(a.ix.notes[*i as usize].mtime));
        ids.truncate(left);
        left -= ids.len();
        out = out.child(row().w_full().gap(16.0).pt(6.0).child(text(date(&d.strftime("%a %-d").to_string())).font(SMALL_M).color(th.mut_).w(56.0).pt(10.0)).child(col().grow(1.0).min_w(0.0).children(ids.iter().map(|i| note_row(a, *i, &gist(&a.ix.notes[*i as usize]), "wr")))));
    }
    col().key("cal-page").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(row().w_full().px(24.0).pt(6.0).pb(60.0).justify_center().child(out))
}

pub fn parts(t: &str) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut from = md::front(t);
    for b in md::blocks(t, from).iter().filter(|b| b.kind == md::Kind::Rule) {
        if !t[from..b.at.start].trim().is_empty() {
            v.push((from, b.at.start));
        }
        from = b.at.end;
    }
    if !t[from..].trim().is_empty() || v.is_empty() {
        v.push((from, t.len()));
    }
    v
}

pub fn slides(a: &App, p: &Arc<str>, i: usize) -> El {
    let th = &a.th;
    let t = a.docs.get(p).map(|d| d.edit.text.to_string()).or_else(|| a.ix.get(p).map(|n| n.text.to_string())).unwrap_or_default();
    let v = parts(&t);
    let i = i.min(v.len() - 1);
    let (x, z) = v[i];
    a.big.set(1.55);
    let body = blocks(a, &t[x..z], &Src { depth: 1, ..Src::at(p.clone(), x) }, &[]);
    a.big.set(1.0);
    let go = |n: isize| move |s: &mut App| step(s, n);
    let bar = row().w_full().h(56.0).px(16.0).gap(4.0).center_y().child(text(trf("{} of {}", &[&(i + 1), &v.len()])).font(SMALL).color(th.faint)).child(spacer()).child(icon_btn(a, "back", tr("Previous slide"), "slprev").on_press(go(-1))).child(icon_btn(a, "forward", tr("Next slide"), "slnext").on_press(go(1))).child(icon_btn(a, "close", tr("Stop"), "slstop").on_press(|s: &mut App| s.slides = None));
    let page = col().key(format!("slide{i}")).w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(col().w_full().min_h_frac(1.0).px(48.0).pb(56.0).center().child(col().w_full().max_w(980.0).child(body)));
    col().w_full().h_full().fill(th.panel).child(bar).child(page)
}

pub fn step(s: &mut App, n: isize) {
    let Some((p, i)) = &mut s.slides else { return };
    let len = s.docs.get(p).map(|d| parts(&d.edit.text).len()).or_else(|| s.ix.get(p).map(|n| parts(&n.text).len())).unwrap_or(1);
    *i = i.saturating_add_signed(n).min(len - 1);
}

pub fn slide_key(s: &mut App, ev: &KeyEvent) -> bool {
    match ev.key {
        Key::Escape => s.slides = None,
        Key::Right | Key::Down | Key::PageDown | Key::Enter => step(s, 1),
        Key::Text(ref t) if t == " " => step(s, 1),
        Key::Left | Key::Up | Key::PageUp => step(s, -1),
        Key::Home => step(s, isize::MIN / 2),
        Key::End => step(s, isize::MAX / 2),
        _ => return false,
    }
    true
}

#[derive(Clone, PartialEq)]
pub struct Card {
    pub path: Arc<str>,
    pub q: String,
    pub a: String,
    pub plan: Option<(Date, f64, f64)>,
    end: usize,
    note: Option<(usize, usize)>,
}

fn plan(t: &str) -> Option<(Date, f64, f64)> {
    let mut i = t.split_once("<!--SR:!")?.1.split_once("-->")?.0.split('!').next()?.split(',');
    Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?, i.next()?.parse().ok()?))
}

pub fn cards(p: &Arc<str>, t: &str) -> Vec<Card> {
    let mut v: Vec<Card> = Vec::new();
    let (mut at, mut fence) = (md::front(t), false);
    let mut lines: Vec<(usize, &str)> = Vec::new();
    for l in t[at..].split_inclusive('\n') {
        lines.push((at, l.trim_end()));
        at += l.len();
    }
    let mut i = 0;
    while i < lines.len() {
        let (s, l) = lines[i];
        i += 1;
        if l.trim_start().starts_with("```") {
            fence = !fence;
        }
        if fence || l.is_empty() {
            continue;
        }
        let (q, ans, mut end) = if let Some((q, x)) = l.split_once("::").filter(|x| !x.0.trim().is_empty() && !x.0.contains('`')) {
            let x = x.trim_start_matches(':');
            (q.trim().to_string(), x.split("<!--SR").next().unwrap_or(x).trim().to_string(), s + l.len())
        } else {
            let mut j = i;
            while j < lines.len() && !lines[j].1.is_empty() && !matches!(lines[j].1, "?" | "??") {
                j += 1;
            }
            if j >= lines.len() || lines[j].1.is_empty() {
                continue;
            }
            let q = t[s..lines[j].0].trim().to_string();
            let from = j + 1;
            let mut k = from;
            while k < lines.len() && !lines[k].1.is_empty() && !lines[k].1.starts_with("<!--SR") {
                k += 1;
            }
            if k == from {
                continue;
            }
            i = k;
            let e = lines[k - 1].0 + lines[k - 1].1.len();
            (q, t[lines[from].0..e].trim().to_string(), e)
        };
        if ans.is_empty() {
            continue;
        }
        let mut note = None;
        if let Some(x) = l.find("<!--SR").filter(|_| l.contains("::")) {
            note = Some((s + x, s + l.len()));
            end = s + l[..x].trim_end().len();
        } else if let Some((s, l)) = lines.get(i).filter(|l| l.1.starts_with("<!--SR")) {
            note = Some((*s, s + l.len()));
            i += 1;
        }
        let plan = note.and_then(|(x, z)| plan(&t[x..z]));
        v.push(Card { path: p.clone(), q, a: ans, plan, end, note });
    }
    v
}

fn all(a: &App) -> Vec<Card> {
    a.ix.notes.iter().filter(|n| n.has_tag("flashcards") && !a.is_tmpl(&n.path)).flat_map(|n| cards(&n.path, &n.text)).collect()
}

fn is_due(c: &Card) -> bool {
    c.plan.is_none_or(|p| p.0 <= today())
}

pub fn deal(s: &mut App) {
    s.settle();
    s.deck = all(s).into_iter().filter(is_due).collect();
    s.flip = false;
}

fn next(c: &Card, how: usize) -> (f64, f64) {
    let (gap, ease) = c.plan.map_or((0.0, 250.0), |p| (p.1, p.2));
    let ease = (ease + [-20.0, -15.0, 0.0, 20.0][how]).clamp(130.0, 400.0);
    let days = if gap < 1.0 { [0.0, 1.0, 3.0, 4.0][how] } else { [0.0, gap * 1.2, gap * ease / 100.0, gap * ease / 100.0 * 1.3][how] };
    (days.round().clamp(0.0, 3650.0), ease)
}

pub fn rate(s: &mut App, how: usize, tx: &mut Tx) {
    if !s.flip || s.deck.is_empty() {
        return;
    }
    let mut c = s.deck.remove(0);
    let (days, ease) = next(&c, how);
    let on = today().checked_add((days as i64).days()).unwrap_or(today());
    let tag = format!("<!--SR:!{on},{days},{ease}-->");
    let mut hit = false;
    s.change_text(
        &c.path.clone(),
        |t| {
            let Some(x) = cards(&c.path, t).into_iter().find(|x| x.q == c.q && x.a == c.a) else { return t.to_string() };
            hit = true;
            match x.note {
                Some((a, z)) => format!("{}{tag}{}", &t[..a], &t[z..]),
                None => format!("{}\n{tag}{}", &t[..x.end], &t[x.end..]),
            }
        },
        tx,
    );
    if !hit {
        s.say(tr("That card changed, so its date was not saved"), tx);
    }
    if how == 0 {
        c.plan = Some((on, days, ease));
        s.deck.push(c);
    }
    s.flip = false;
}

pub fn deck_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.deck.is_empty() || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match ev.key {
        Key::Enter if !s.flip => s.flip = true,
        Key::Text(ref t) if !s.flip && t == " " => s.flip = true,
        Key::Text(ref t) if s.flip && matches!(t.as_str(), "1" | "2" | "3" | "4") => rate(s, t.parse::<usize>().unwrap_or(3) - 1, tx),
        _ => return false,
    }
    true
}

pub fn study(a: &App) -> El {
    let th = &a.th;
    let mid = |c: El| el().w_full().grow(1.0).center().px(24.0).child(c);
    let Some(c) = a.deck.first() else {
        let v = all(a);
        let due = v.iter().filter(|c| is_due(c)).count();
        let (t, sub) = if v.is_empty() {
            (tr("No flashcards yet"), tr("Add #flashcards to a note, then write cards as \"Question::Answer\". For longer ones, put a line with only ? between the question and the answer.").to_string())
        } else if due == 0 {
            let on = v.iter().filter_map(|c| c.plan.map(|p| p.0)).min().map(|d| date(&d.strftime("%-d %B").to_string())).unwrap_or_default();
            (tr("All done for today"), format!("{} {}", trn(v.len(), "{} card in all.", "{} cards in all."), trf("The next one is due on {}.", &[&on])))
        } else {
            (tr("Flashcards"), trf("Due now: {} of {}", &[&due, &trn(v.len(), "{} card", "{} cards")]))
        };
        let mut b = col().center().gap(6.0).max_w(420.0).child(th.ic("cards", 36.0)).child(text(t).font(ts(16.0, 24.0, 600.0)).color(th.text).pt(8.0)).child(text(sub).font(UI_R).color(th.mut_).wrap().align(rune::Align::Center));
        if due > 0 {
            b = b.child(row().pt(12.0).child(btn(a, "deal", tr("Start"), "", true).on_press(deal)));
        }
        return mid(b);
    };
    let show = |t: &str| blocks(a, t, &Src { depth: 1, ..Src::at(c.path.clone(), 0) }, &[]);
    let mut b = col().w_full().padding(28.0).gap(18.0).radius(16.0).border(1.0, th.line).fill(th.panel).child(show(&c.q));
    if a.flip {
        b = b.child(el().w_full().h(1.0).fill(th.line)).child(show(&c.a));
    }
    let p = c.path.to_string();
    let from = a.ix.get(&p).map(|n| row().key("cardfrom").role("link").label(tr("Open note")).gap(8.0).center_y().cursor(Cursor::Pointer).child(note_icon(a, &a.icon_of(n), 16.0)).child(text(a.name_of(n)).font(SMALL).color(th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p.clone()), false, tx)));
    let head = row().w_full().center_y().children(from).child(spacer()).child(text(trn(a.deck.len(), "{} left", "{} left in all")).font(SMALL).color(th.faint));
    let mut r = row().w_full().gap(8.0).justify_center().flex_wrap();
    if a.flip {
        for (i, t) in [tr("Again"), tr("Hard"), tr("Good"), tr("Easy")].into_iter().enumerate() {
            let d = next(c, i).0;
            let when = if d == 0.0 { tr("today").into() } else if d < 31.0 { trf("{} d", &[&d]) } else { trf("{} mo", &[&(d / 30.4).round()]) };
            r = r.child(btn(a, &format!("rate{i}"), t, &when, i == 2).on_press(move |s: &mut App, tx: &mut Tx| rate(s, i, tx)));
        }
    } else {
        r = r.child(btn(a, "flip", tr("Show answer"), "", true).on_press(|s: &mut App| s.flip = true));
    }
    col().key("study").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).scroll(ScrollSpec::default()).child(row().w_full().px(24.0).pt(24.0).pb(40.0).justify_center().child(col().w_full().max_w(640.0).gap(14.0).child(head).child(b).child(r)))
}

fn btn(a: &App, key: &str, t: &str, sub: &str, main: bool) -> El {
    let th = &a.th;
    let b = row().key(key.to_string()).role("button").label(t.to_string()).h(36.0).px(16.0).gap(8.0).radius(10.0).center_y().cursor(Cursor::Pointer);
    let (b, fg) = if main { (b.fill(th.acc).hover_fill(th.acc.mix(th.panel, 0.12)), th.onacc) } else { (b.fill(th.sunk).hover_fill(th.hover), th.text) };
    let b = b.child(text(t.to_string()).font(UI).color(fg));
    if sub.is_empty() { b } else { b.child(text(sub.to_string()).font(SMALL).color(if main { th.onacc.alpha(0.7) } else { th.mut_ })) }
}

pub const CSS: &str = "body{max-width:720px;margin:48px auto;padding:0 24px;font:17px/1.65 system-ui,sans-serif;color:#232220;background:#fbfaf9}h1,h2,h3{line-height:1.25;letter-spacing:-.01em}pre{background:#f1f0ee;padding:14px 16px;border-radius:12px;overflow:auto}code{font-size:.9em}blockquote{margin:1em 0;padding:2px 18px;border-left:3px solid #d9d7d3}table{border-collapse:collapse}td,th{border:1px solid #e3e1dd;padding:6px 12px;text-align:left}img{max-width:100%}a{color:inherit}@media(prefers-color-scheme:dark){body{color:#ececee;background:#2b2c30}pre{background:#232428}blockquote,td,th{border-color:#44464c}}@media print{body{margin:0 auto;background:none;color:#000}}";

fn pictures(a: &Desk, from: &str, t: &str) -> String {
    let mut o = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("![[") {
        o.push_str(&rest[..i]);
        let Some(e) = rest[i..].find("]]") else { break };
        let id = rest[i + 3..i + e].split('|').next().unwrap_or("");
        let f = match a.ix.find(from, id, false) {
            Some(crate::note::Hit::File(f)) if block::is_image(&a.ix.files[f as usize]) => Some(a.ix.files[f as usize].clone()),
            _ => None,
        };
        let data = f.and_then(|f| Some((f.rsplit('.').next()?.to_lowercase(), std::fs::read(a.root.join(&*f)).ok()?)));
        match data {
            Some((x, b)) => o.push_str(&format!("\u{1}{};base64,{}\u{2}", if x == "svg" { "svg+xml".into() } else if x == "jpg" { "jpeg".into() } else { x }, base64::engine::general_purpose::STANDARD.encode(&b))),
            None => o.push_str(&rest[i + 1..i + e + 2]),
        }
        rest = &rest[i + e + 2..];
    }
    o.push_str(rest);
    o
}

pub fn export(s: &mut App, p: &str, kind: &'static str, tx: &mut Tx) {
    s.settle();
    let (Some(n), Some(root), Some(me)) = (s.ix.get(p), s.root.clone(), s.me.clone()) else { return };
    let t = s.docs.get(p).map_or(n.text.to_string(), |d| d.edit.text.to_string());
    let (name, p, font) = (s.name_of(n), p.to_string(), if s.font(2).is_empty() { s.font(0).to_string() } else { s.font(2).to_string() });
    let desk = Desk { ix: s.ix.clone(), root, web: s.set.web, style: bits::paper_style() };
    let title = match kind {
        "pdf" => tr("Save as PDF"),
        "docx" => tr("Save as a Word document"),
        _ => tr("Save as a web page"),
    };
    tx.save_file(FileDialogOptions { title: title.into(), file_name: Some(format!("{}.{kind}", stem(&p))), ..Default::default() }, move |a: &mut App, r, tx| {
        let Some(f) = a.picked(r, tx) else { return };
        let f = if f.extension().is_none() { f.with_extension(kind) } else { f };
        std::thread::spawn(move || {
            let done = desk.export(kind, &p, &name, &font, &t).and_then(|b| std::fs::write(&f, b).map_err(|e| e.to_string()));
            me.update(move |a, tx| match done {
                Ok(()) => a.say(trf("Saved \"{}\"", &[&f.file_name().unwrap_or_default().to_string_lossy()]), tx),
                Err(e) => a.say(trf("Could not save it. {}", &[&e]), tx),
            });
        });
    });
}

impl Desk {
    pub fn export(&self, kind: &str, path: &str, name: &str, font: &str, t: &str) -> Result<Vec<u8>, String> {
        if crate::lock::sealed(t) {
            return Err(tr("Remove the password before exporting this note").into());
        }
        match kind {
            "pdf" => pdf::make(name, font, &bits::read(self, path, t)),
            "docx" => docx::make(name, &bits::read(self, path, t)),
            "html" => Ok(web_page(self, path, name, t).into_bytes()),
            _ => Err(tr("Use a file name that ends in .pdf, .docx or .html.").into()),
        }
    }
}

fn web_page(d: &Desk, p: &str, name: &str, t: &str) -> String {
    let name = crate::html::escape(name);
    let body = crate::html::from_md(&pictures(d, p, &t[md::front(t)..])).replace('\u{1}', "<img alt=\"\" src=\"data:image/").replace('\u{2}', "\">");
    let head = if body.trim_start().starts_with("<h1") { String::new() } else { format!("<h1>{name}</h1>\n") };
    format!("<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n<style>{CSS}</style>\n{head}{body}</html>\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{Index, parse};

    #[test]
    fn a_locked_note_never_leaves_as_an_export() {
        let secret = "This note is locked in Mike.\n\n```mike-lock\nCIPHERTEXT\n```\n";
        let ix = Index::build(vec![Arc::new(parse("Secret.md".into(), secret.into(), 0, 0))], Vec::new(), Vec::new(), 1);
        let desk = Desk { ix: Arc::new(ix), root: ".".into(), web: false, style: bits::paper_style() };
        for kind in ["pdf", "docx", "html"] {
            assert!(desk.export(kind, "Secret.md", "Secret", "", secret).is_err());
        }
        let around = bits::read(&desk, "Day.md", "![[Secret]]\n");
        assert_eq!(around.len(), 1);
        assert!(matches!(&around[0].body, bits::Body::Text(_, r) if matches!(&r[0], bits::Run::Text(t, _) if t == "Secret is locked and was left out")));
    }
}
