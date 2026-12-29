use std::borrow::Cow;
use std::sync::Arc;

use rune::{Align, CaretShape, CaretStyle, Cursor, Cx, DragPayload, El, Key, KeyEvent, LineWidgetHeight, MultiCaretClick, ScrollSpec, Side, SurfaceFit, TextEdit, Tx, col, el, row, spacer, text, text_input};

use crate::lang::{date, tr, trf, trn};
use crate::app::{ACTIONS, App, Ask, Menu, MenuItem, Mode, PALETTE, Row, SugKind, VaultSet, View, cap, mi, prop_icon, today};
use crate::icons;
use crate::block::{self, Src, check, icon_btn, marked, note_icon, note_row, seg};
use crate::md::{self, Kind};
use crate::{server, vim};
use crate::note::{Hit, Note, Task, Val, date_in, dir, join, stem};
use crate::theme::{Wt, ACCENTS, NAV, SMALL, SMALL_M, UI, UI_R, mono, ts};
use crate::vault;

const TITLE: rune::TextStyle = ts(36.0, 42.0, 600.0);

pub fn root(a: &App, cx: &mut Cx<App>) -> El {
    let th = &a.th;
    cx.foreground(th.text);
    cx.focus_ring(2.0, 1.0, th.acc);
    cx.web_focus();
    cx.controls_preserve_focus_on_press();
    cx.press_on_return();
    cx.tab_into_view();
    let (w, h) = cx.window_size();
    let narrow = w < 720.0;
    a.narrow.set(narrow);
    a.tall.set(h);
    let mut body = row().w_full().h_full().fill(th.frame).on_press_within(crate::layout::front).on_pointer_move(|s: &mut App, p| s.mouse = [p.x, p.y]);
    if a.root.is_none() {
        return body.child(welcome(a)).child(toast(a));
    }
    if let Some((p, i)) = &a.slides {
        return body.child(crate::more::slides(a, p, *i));
    }
    let side = if narrow { a.drawer } else { a.sidebar && !a.focus_mode };
    if side && !narrow {
        body = body.child(sidebar(a));
    }
    let slim = !a.sidebar && !a.focus_mode && !narrow;
    if slim {
        body = body.child(rail(a));
    }
    let mut main = row().grow(1.0).min_w(0.0).h_full().padding(8.0).pl(if (side && !narrow) || slim { 0.0 } else { 8.0 }).gap(8.0);
    main = main.child(panel(a, cx, a.view(), true, narrow));
    if let Some(v) = a.side.as_ref().filter(|_| w > 900.0) {
        main = main.child(panel(a, cx, v, false, narrow));
    }
    body = body.child(main);
    if side && narrow {
        body = body.child(el().absolute(0.0, 0.0).w_full().h_full().fill(th.frame.alpha(0.6)).on_press(|s: &mut App| s.drawer = false)).child(el().absolute(0.0, 0.0).h_full().fill(th.frame).border(1.0, th.strong).child(sidebar(a)).raise());
    }
    if a.front.is_none() {
        body = overlays(a, cx, body, w, h);
    }
    body
}

pub fn overlays(a: &App, cx: &mut Cx<App>, body: El, w: f32, h: f32) -> El {
    let mut body = body.child(el().key(PALETTE).absolute(w / 2.0, palette_top(h)).size(1.0, 1.0));
    body = body.child(hover_card(a)).child(suggestions(a, cx)).child(menu(a, h)).child(toast(a)).child(crate::media::bar(a, w, h)).child(crate::ai::card(a, w, h));
    if a.find.is_some() {
        body = body.child(finder(a, w, h));
    }
    if a.ask.is_some() {
        body = body.child(ask(a, w, h));
    }
    body
}

pub fn button(a: &App, key: &str, label: &str, main: bool) -> El {
    let th = &a.th;
    let b = row().key(key.to_string()).role("button").label(label.to_string()).h(36.0).px(15.0).radius(10.0).center().cursor(Cursor::Pointer);
    if main {
        b.fill(th.acc).hover_fill(th.acc.mix(th.panel, 0.12)).child(text(label.to_string()).font(UI).color(th.onacc))
    } else {
        b.fill(th.raise).border(1.0, th.line).hover_fill(th.sel).child(text(label.to_string()).font(UI).color(th.text))
    }
}

pub fn field(a: &App, e: &TextEdit, key: &str, hint: &str) -> El {
    text_input(e, UI_R).key(key.to_string()).label(hint.to_string()).single_line().placeholder(hint.to_string(), a.th.faint).color(a.th.text)
}

fn welcome(a: &App) -> El {
    let th = &a.th;
    let mut c = col().w(420.0).gap(14.0).child(text("Mike").font(TITLE.tracking(-0.9)).color(th.text));
    if a.loading {
        return el().w_full().h_full().center().child(c.child(text(tr("Opening your notes")).font(UI_R).color(th.mut_)));
    }
    c = c.child(text(tr("Your notes stay as plain Markdown files in a folder you pick. An Obsidian vault works as it is.")).font(ts(15.0, 24.0, 400.0)).color(th.mut_).wrap()).child(row().pt(6.0).child(button(a, "pick", tr("Open a folder"), true).on_press(|s: &mut App, tx: &mut Tx| s.act("vault", tx))));
    if !a.set.recents.is_empty() {
        let mut l = col().w_full().pt(14.0);
        for r in a.set.recents.iter().take(6) {
            let p = r.clone();
            l = l.child(row().key(format!("rec{}", r.display())).role("button").label(r.display().to_string()).w_full().h(52.0).px(10.0).gap(12.0).radius(10.0).center_y().hover_fill(th.hover).cursor(Cursor::Pointer).child(th.ic("vault", 20.0)).child(col().min_w(0.0).grow(1.0).child(text(r.file_name().unwrap_or_default().to_string_lossy().into_owned()).font(UI).color(th.text).truncate()).child(text(r.parent().map_or(String::new(), |p| p.display().to_string())).font(SMALL).color(th.faint).truncate())).on_press(move |s: &mut App| s.open_vault(p.clone())));
        }
        c = c.child(l);
    }
    el().w_full().h_full().center().child(c)
}


fn nav(a: &App, icon: &str, label: &str, v: View, note: String, hot: bool, last: bool) -> El {
    let th = &a.th;
    let on = *a.view() == v;
    let mut r = row().key(format!("nav{label}")).role("button").label(label.to_string()).w_full().h(44.0).px(12.0).gap(12.0).center_y().radius(12.0).cursor(Cursor::Pointer).hover_fill(th.hover).child(th.ic(icon, 20.0)).child(text(label.to_string()).font(NAV.wt(if on { 600.0 } else { 500.0 })).color(th.text).grow(1.0));
    if !note.is_empty() {
        r = r.child(text(note).font(SMALL).color(if hot { th.vivid(4) } else { th.faint }));
    }
    let r = r.on_press(move |s: &mut App, tx: &mut Tx| s.open(v.clone(), false, tx));
    let c = col().w_full().child(r);
    if last { c } else { c.child(el().w_full().pl(12.0).child(el().w_full().h(1.0).fill(th.line.alpha(0.45)))) }
}

fn sidebar(a: &App) -> El {
    let th = &a.th;
    let name = a.root.as_ref().and_then(|r| r.file_name()).unwrap_or_default().to_string_lossy().into_owned();
    let inbox = a.unfiled;
    let due = a.due;
    let head = row().w_full().h(52.0).mt(8.0).px(12.0).gap(8.0).center_y().child(
        row().key("vault").role("button").label(tr("Change folder")).grow(1.0).min_w(0.0).gap(8.0).center_y().cursor(Cursor::Pointer).child(text(name).font(ts(16.0, 22.0, 600.0)).color(th.text).truncate()).child(th.icm("down", 12.0, th.mut_)).on_press(|s: &mut App| {
            let mut items = vec![mi("folder-open", tr("Open another folder"), "vault"), mi("window", tr("Open in a new window"), "window")];
            items.extend(s.set.recents.iter().skip(1).take(6).map(|r| mi("vault", &r.file_name().unwrap_or_default().to_string_lossy(), format!("open-vault:{}", r.display()))));
            s.menu = Some(Menu { key: Some("vault".into()), at: [0.0; 4], items, sel: 0 });
        }),
    ).child(icon_btn(a, "newnote", tr("New note"), "new").on_press(|s: &mut App, tx: &mut Tx| s.act("new-root", tx))).child(icon_btn(a, "sidebar", tr("Hide sidebar"), "hide").on_press(|s: &mut App, tx: &mut Tx| s.act("sidebar", tx)));
    let find = row().key("findbtn").role("button").label(tr("Find or create")).w_full().h(38.0).px(12.0).gap(10.0).radius(10.0).center_y().fill(th.panel).border(1.0, th.line).cursor(Cursor::Pointer).child(th.ic("find", 17.0)).child(text(tr("Find or create")).font(UI_R).color(th.faint).grow(1.0)).child(text("Ctrl O").font(SMALL).color(th.faint)).on_press(|s: &mut App, tx: &mut Tx| s.act("find", tx));
    let places = col()
        .w_full()
        .pt(8.0)
        .child(nav(a, "inbox", tr("Inbox"), View::Inbox, if inbox > 0 { format!("{inbox}") } else { String::new() }, false, false))
        .child(
            col().w_full().child(row().key("navToday").role("button").label(tr("Today")).w_full().h(44.0).px(12.0).gap(12.0).center_y().radius(12.0).cursor(Cursor::Pointer).hover_fill(th.hover).child(th.ic("today", 20.0)).child(text(tr("Today")).font(NAV).color(th.text).grow(1.0)).child(row().key("navCal").role("button").label(tr("Open Calendar")).help(tr("Calendar")).h(28.0).px(8.0).mr(-8.0).radius(8.0).center_y().cursor(Cursor::Pointer).hover_fill(th.sel).child(text(date(&today().strftime("%-d %b").to_string())).font(SMALL).color(th.faint)).on_press(|s: &mut App, tx: &mut Tx| s.act("calendar", tx))).on_press(|s: &mut App, tx: &mut Tx| s.act("today", tx))).child(el().w_full().pl(12.0).child(el().w_full().h(1.0).fill(th.line))),
        )
        .child(nav(a, "tasks", tr("Tasks"), View::Tasks, if due > 0 { trn(due, "{} due", "{} due now") } else { String::new() }, false, false))
        .child(nav(a, "graph", tr("Graph"), View::Graph, String::new(), false, false))
        .child(nav(a, "star", tr("Starred"), View::Starred, String::new(), false, true));
    let label = row().w_full().h(36.0).pl(12.0).pr(4.0).center_y().child(text(tr("Folders")).font(SMALL).color(th.faint).grow(1.0)).child(icon_btn(a, "sort", tr("Sort notes"), "sort").on_press(|s: &mut App| {
        s.menu = Some(Menu { key: Some("sort".into()), at: [0.0; 4], items: vec![mi("sort-name", tr("By name"), "sort:name"), mi("sort-edited", tr("Last edited first"), "sort:edited"), mi("sort-created", tr("Newest first"), "sort:created"), mi("sort-hand", tr("By hand"), "sort:hand")], sel: 0 });
    })).child(icon_btn(a, "newfolder", tr("New folder"), "addf").on_press(|s: &mut App, tx: &mut Tx| s.act("new-folder", tx)));
    let tree = scroller("treebox").grow(1.0).flex_basis(0.0).min_h(0.0).child(col().key("tree").w_full().virtual_rows::<App>(a.rows.len(), 40.0, |s, i| Cow::Owned(s.rows.get(i).map_or(String::new(), |r| r.path.to_string())), |s, i| s.rows.get(i).map_or(el(), |r| tree_row(s, r))));
    let foot = row().w_full().h(48.0).gap(4.0).center_y().child(foot_btn(a, "trash", tr("Trash"))).child(foot_btn(a, "settings", tr("Settings")));
    col().w(272.0).h_full().px(8.0).child(head).child(find).child(places).child(label).child(tree).child(foot)
}

fn rail_btn(a: &App, icon: &str, label: &str, key: &str, on: bool) -> El {
    let e = el().key(format!("rail{key}")).role("button").label(label.to_string()).help(label.to_string()).help_side(Side::Right).size(40.0, 40.0).radius(12.0).center().cursor(Cursor::Pointer).child(note_icon(a, icon, 20.0));
    if on { e.fill(a.th.raise).border(1.0, a.th.line) } else { e.hover_fill(a.th.hover) }
}

fn rail(a: &App) -> El {
    let go = |icon: &str, label: &str, act: &'static str, on: bool| rail_btn(a, icon, label, act, on).on_press(move |s: &mut App, tx: &mut Tx| s.act(act, tx));
    let v = a.view();
    let line = || el().w(24.0).h(1.0).fill(a.th.line.alpha(0.45));
    let top = col().items_center().gap(4.0).child(go("sidebar", tr("Show sidebar"), "sidebar", false)).child(go("newnote", tr("New note"), "new-root", false)).child(go("find", tr("Find or create"), "find", false)).child(line());
    let places = col().items_center().gap(4.0).child(go("inbox", tr("Inbox"), "inbox", *v == View::Inbox)).child(go("today", tr("Today"), "today", false)).child(go("tasks", tr("Tasks"), "tasks", *v == View::Tasks)).child(go("graph", tr("Graph"), "graph", *v == View::Graph)).child(go("star", tr("Starred"), "starred", *v == View::Starred)).child(line());
    let here = if let View::Note(p) = v { p.split_once('/').map_or("", |x| x.0) } else { "" };
    let mut list = col().w_full().items_center().gap(4.0);
    for d in a.ix.dirs.iter().filter(|d| !d.contains('/')) {
        let p = d.to_string();
        list = list.child(rail_btn(a, &a.dir_icon(d), d, d, **d == *here).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("peek:{p}"), tx)));
    }
    let foot = col().items_center().gap(4.0).child(go("trash", tr("Trash"), "trash", *v == View::Trash)).child(go("settings", tr("Settings"), "settings", *v == View::Settings));
    col().key("rail").w(56.0).h_full().pt(14.0).pb(8.0).gap(4.0).items_center().child(top).child(places).child(scroller("railbox").grow(1.0).flex_basis(0.0).min_h(0.0).child(list)).child(foot)
}

fn foot_btn(a: &App, id: &'static str, label: &str) -> El {
    row().key(format!("foot{id}")).role("button").label(label.to_string()).h(36.0).px(12.0).gap(9.0).radius(10.0).center_y().hover_fill(a.th.hover).cursor(Cursor::Pointer).child(a.th.ic(id, 18.0)).child(text(label.to_string()).font(UI).color(a.th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.act(id, tx))
}

pub fn note_menu(p: &str) -> Vec<MenuItem> {
    let i = |ic, t: &str, id: &str| mi(ic, t, format!("{id}:{p}"));
    vec![
        i("open-tab", tr("Open in new tab"), "open-tab"),
        i("beside", tr("Open beside"), "split"),
        i("sidebar", tr("Open at the side"), "at-side"),
        i("star", tr("Star or unstar"), "star"),
        i("swap-icon", tr("Change icon"), "icon"),
        i("image", tr("Cover picture"), "cover"),
        i("toc", tr("Outline"), "outline"),
        i("text", tr("Font, width and size"), "face"),
        i("rename", tr("Rename"), "rename"),
        i("moveto", tr("Move to folder"), "move"),
        i("duplicate", tr("Duplicate"), "duplicate"),
        i("merge", tr("Merge into another note"), "merge"),
        i("copy-link", tr("Copy link"), "copy-link"),
        i("app-link", tr("Copy link for other apps"), "copy-link"),
        i("graph", tr("Graph around this note"), "graph"),
        i("slides", tr("Show as slides"), "slides"),
        i("export-pdf", tr("Save as PDF"), "file"),
        i("export-docx", tr("Save as Word"), "note"),
        i("export-html", tr("Save as a web page"), "export-html"),
        i("history", tr("Version history"), "versions"),
        i("reveal", tr("Show in file manager"), "reveal"),
        i("to-trash", tr("Move to trash"), "delete"),
    ]
}

fn tree_row(a: &App, r: &Row) -> El {
    let th = &a.th;
    let pad = 12.0 + r.depth as f32 * 14.0;
    let path = r.path.to_string();
    let drop_dir = if r.dir { path.clone() } else { dir(&path).to_string() };
    let (p1, p2, p3) = (path.clone(), path.clone(), path.clone());
    let e = if r.dir {
        let open = a.open_dirs.contains(&path);
        let mut e = row().w_full().h(44.0).pl(pad).pr(6.0).gap(12.0).radius(12.0).center_y().child(note_icon(a, &a.dir_icon(&path), 20.0)).child(text(stem(&path).to_string()).font(NAV).color(th.text).truncate().grow(1.0));
        let here = open && matches!(a.view(), View::Note(p) if dir(p) == path);
        if here {
            let q = path.clone();
            e = e.fill(th.raise).border(1.0, th.line).child(el().key(format!("add{path}")).role("button").label(tr("New note here")).size(28.0, 28.0).radius(14.0).center().fill(th.frame).hover_fill(th.hover).cursor(Cursor::Pointer).child(th.icm("add", 14.0, th.glyph)).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("new:{q}/"), tx)));
        } else {
            e = e.hover_fill(th.hover);
            if r.count > 0 {
                e = e.child(text(r.count.to_string()).font(SMALL).color(th.faint).pr(8.0));
            }
        }
        e.label(stem(&path).to_string()).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("toggle-dir:{p1}"), tx)).on_secondary_press(move |s: &mut App, p, _| {
            let i = |ic, t: &str, id: &str| mi(ic, t, format!("{id}:{p2}"));
            s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![i("newnote", tr("New note here"), "new"), i("newfolder", tr("New folder inside"), "new-folder"), i("database", tr("Database of this folder"), "new-base"), i("canvas", tr("New canvas here"), "new-canvas"), i("drawing", tr("New drawing here"), "new-drawing"), i("swap-icon", tr("Change icon"), "icon"), i("template", tr("Template for new notes"), "pick-template"), i("export-html", tr("Publish as a website"), "publish"), i("rename", tr("Rename"), "rename"), i("moveto", tr("Move to folder"), "move"), i("reveal", tr("Show in file manager"), "reveal"), i("to-trash", tr("Move to trash"), "delete")], sel: 0 });
        })
    } else {
        let Some(n) = r.note.and_then(|i| a.ix.notes.get(i as usize)) else {
            let on = matches!(a.view(), View::File(p) if **p == *r.path);
            let name = crate::pad::title(&path).to_string();
            let e = row().w_full().h(36.0).pl(pad + 18.0).pr(8.0).gap(11.0).radius(10.0).center_y().hover_fill(th.hover).child(th.ic(block::file_icon(&path), 18.0)).child(text(name.clone()).font(if on { UI.wt(600.0) } else { UI_R }).color(if on { th.text } else { th.mut_ }).truncate().grow(1.0));
            return e.key(format!("tr:{path}")).role("treeitem").focusable(true).label(name).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::File(p1.clone()), false, tx)).on_secondary_press(move |s: &mut App, p, _| {
                let i = |ic, t: &str, id: &str| mi(ic, t, format!("{id}:{p2}"));
                s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![i("rename", tr("Rename"), "rename"), i("moveto", tr("Move to folder"), "move"), i("reveal", tr("Show in file manager"), "reveal"), i("to-trash", tr("Move to trash"), "delete")], sel: 0 })
            });
        };
        let on = matches!(a.view(), View::Note(p) if **p == *r.path);
        let name = a.name_of(n);
        let mut e = row().w_full().h(36.0).pl(pad + 18.0).pr(8.0).gap(11.0).radius(10.0).center_y().hover_fill(th.hover).child(note_icon(a, &a.icon_of(n), 18.0)).child(text(name.clone()).font(if on { UI.wt(600.0) } else { UI_R }).color(if on { th.text } else { th.mut_ }).truncate().grow(1.0));
        if on {
            e = e.child(th.icm("drag", 14.0, th.faint));
        }
        e.label(name)
            .on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p1.clone()), false, tx))
            .on_middle_press(move |s: &mut App, tx: &mut Tx| s.open(View::Note(p2.clone()), true, tx))
            .on_secondary_press(move |s: &mut App, p, _| s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: note_menu(&p3), sel: 0 }))
    };
    let (from, on_top) = (path.clone(), path.clone());
    e.key(format!("tr:{path}")).role("treeitem").focusable(true).cursor(Cursor::Pointer).draggable(move |_: &App| Some(DragPayload::new(from.clone()))).on_payload_drop_as(move |s: &mut App, f: &String, _, tx: &mut Tx| {
        if s.set.sort == "hand" && s.ix.get(&on_top).is_some() && dir(f) == drop_dir && s.ix.get(f).is_some() {
            s.arrange(f, &on_top, tx);
        } else if *f != drop_dir && !drop_dir.starts_with(&format!("{f}/")) && dir(f) != drop_dir {
            s.move_to(f, &join(&drop_dir, f.rsplit('/').next().unwrap_or(f)));
        }
    })
}

fn view_name(a: &App, v: &View) -> (String, String) {
    let s = |i: &str, n: &str| (i.to_string(), n.to_string());
    let s = |i: &str, n: &str| s(i, if matches!(v, View::File(_) | View::Tag(_) | View::Search(_)) { n } else { tr(n) });
    match v {
        View::Home => s("note", tr("New tab")),
        View::Note(p) => a.ix.get(p).map_or(("note".into(), stem(p).to_string()), |n| (a.icon_of(n), a.name_of(n))),
        View::File(p) => s(block::file_icon(p), crate::pad::title(p)),
        View::Inbox => s("inbox", tr("Inbox")),
        View::Tasks => s("tasks", tr("Tasks")),
        View::Calendar => s("calendar", tr("Calendar")),
        View::Cards => s("cards", tr("Flashcards")),
        View::Graph => s("graph", tr("Graph")),
        View::Starred => s("star", tr("Starred")),
        View::Tag(t) => s("tags", &format!("#{t}")),
        View::Tags => s("tags", tr("Tags")),
        View::Search(_) => s("search", tr("Search")),
        View::Props => s("props", tr("Properties")),
        View::Loose => s("attach", tr("Loose ends")),
        View::Trash => s("trash", tr("Trash")),
        View::Settings => s("settings", tr("Settings")),
        View::Sync => s("settings", tr("Sync")),
        View::Ai => s("settings", "AI"),
    }
}

fn tabs(a: &App) -> El {
    let th = &a.th;
    let mut r = row().key("tabs").w_full().h(44.0).px(8.0).gap(4.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line);
    for (i, t) in a.tabs.iter().enumerate() {
        let on = i == a.cur;
        let (ic, name) = view_name(a, &t.view);
        let mut b = row().key(format!("tab{i}")).role("tab").checked(on).label(name.clone()).h(32.0).max_w(220.0).flex_basis(170.0).shrink().min_w(44.0).pl(10.0).pr(4.0).gap(8.0).radius(9.0).center_y().cursor(Cursor::Pointer).hover_fill(th.sunk).child(note_icon(a, &ic, 16.0)).child(text(name).font(UI).color(if on { th.text } else { th.mut_ }).truncate().grow(1.0));
        if on {
            b = b.fill(th.raise).border(1.0, th.line);
        }
        b = if t.pin { b.child(el().size(24.0, 24.0).center().child(th.icm("pin", 13.0, th.mut_))) } else { b.child(el().key(format!("x{i}")).role("button").label(tr("Close tab")).size(24.0, 24.0).radius(7.0).center().hover_fill(th.hover).child(th.icm("close", 12.0, th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.close_tab(i, tx))) };
        r = r.child(
            b.on_press(move |s: &mut App, tx: &mut Tx| {
                s.settle();
                s.cur = i;
                s.shown(tx);
            })
            .on_middle_press(move |s: &mut App, tx: &mut Tx| s.close_tab(i, tx))
            .on_secondary_press(move |s: &mut App, p, _| s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![mi("pin", tr("Pin or unpin"), format!("pin:{i}")), mi("window", tr("Move to its own window"), format!("pop-out:{i}")), mi("close", tr("Close"), format!("close-tab:{i}")), mi("close-others", tr("Close the others"), format!("close-others:{i}"))], sel: 0 }))
            .draggable(move |_: &App| Some(DragPayload::new(i)))
            .on_payload_drop_as(move |s: &mut App, f: &usize, _, _| {
                let t = s.tabs.remove(*f);
                s.tabs.insert(i.min(s.tabs.len()), t);
                s.cur = i.min(s.tabs.len() - 1);
            }),
        );
    }
    r
}

fn panel(a: &App, cx: &mut Cx<App>, v: &View, main: bool, narrow: bool) -> El {
    let th = &a.th;
    let mut p = col().key(if main { "main" } else { "beside" }).min_w(0.0).h_full().radius(16.0).fill(th.panel).border(1.0, th.line).clip_rounded(16.0);
    p = if !main && a.peek { p.w(420.0) } else { p.flex_basis(0.0).grow(1.0) };
    if main && (a.tabs.len() > 1 || a.tabs.iter().any(|t| t.pin)) && !a.focus_mode {
        p = p.child(tabs(a));
    }
    if !a.focus_mode {
        p = p.child(top_bar(a, v, main, narrow));
    }
    if main && a.bar.is_some() {
        p = p.child(find_bar(a));
    }
    p.child(match v {
        View::Note(p) | View::File(p) if crate::pad::is_pad(p) => if main { crate::pad::page(a, p) } else { page("beside-pad", crate::pad::embed(a, p)) },
        View::Note(path) if main && narrow && a.remarks.is_some() && a.docs.contains_key(path.as_str()) => crate::comment::panel(a, path, narrow).grow(1.0).flex_basis(0.0).min_h(0.0),
        View::Note(path) if main && a.remarks.is_some() && a.docs.contains_key(path.as_str()) => row().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).child(col().grow(1.0).min_w(0.0).h_full().child(note_page(a, cx, path))).child(crate::comment::panel(a, path, narrow)),
        View::Note(path) => note_page(a, cx, path),
        View::File(f) if f.ends_with(".base") => crate::grid::page(a, f),
        View::File(f) if f.ends_with(".csv") || f.ends_with(".tsv") => crate::grid::sheet(a, f),
        View::File(f) if f.to_ascii_lowercase().ends_with(".pdf") => col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).px(24.0).pb(24.0).child(crate::reader::view(a, f, 0, None, None)),
        View::File(f) => file_page(a, f),
        View::Graph => crate::ui::graph(a),
        View::Settings => page("settings-page", settings(a)),
        View::Sync => page("sync-page", crate::sync::page(a)),
        View::Ai => page("ai-settings", crate::ai::page(a)),
        View::Calendar => crate::more::calendar(a),
        View::Cards => crate::more::study(a),
        View::Tasks => page("tasks-page", tasks(a)),
        View::Search(_) => page("search-page", search(a)),
        View::Home => empty(a, "note", tr("Nothing open"), tr("Press Ctrl O to find or create a note.")),
        View::Inbox => list(a, tr("Inbox"), tr("Notes that are not in a folder yet"), a.inbox(), a.inbox_files(), tr("New notes land here until you file them.")),
        View::Starred => {
            let ids = a.vs().stars.iter().filter_map(|p| a.ix.ids.get(p.as_str()).copied()).collect();
            starred(a, ids)
        }
        View::Tag(t) => {
            let ids = (0..a.ix.notes.len() as u32).filter(|i| a.ix.notes[*i as usize].has_tag(t)).collect();
            list(a, &format!("#{t}"), "", ids, vec![], tr("No notes use this tag."))
        }
        View::Tags => page("tags-page", tags(a)),
        View::Props => page("props-page", props_page(a)),
        View::Loose => page("loose-page", loose(a)),
        View::Trash => page("trash-page", trash(a)),
    })
}

fn scroller(key: &str) -> El {
    col().key(key.to_string()).w_full().scroll(ScrollSpec::default())
}

fn page(key: &str, c: El) -> El {
    scroller(key).grow(1.0).flex_basis(0.0).min_h(0.0).child(row().w_full().px(24.0).pt(10.0).pb(80.0).justify_center().child(c.w_full().max_w(760.0)))
}

fn empty(a: &App, icon: &str, t: &str, s: &str) -> El {
    el().w_full().grow(1.0).center().child(col().center().gap(6.0).child(a.th.ic(icon, 36.0)).child(text(t.to_string()).font(ts(16.0, 24.0, 600.0)).color(a.th.text).pt(8.0)).child(text(s.to_string()).font(UI_R).color(a.th.mut_)))
}

fn top_bar(a: &App, v: &View, main: bool, narrow: bool) -> El {
    let th = &a.th;
    let mut r = row().w_full().h(52.0).px(10.0).gap(2.0).center_y().window_drag();
    if main {
        if narrow {
            r = r.child(icon_btn(a, "sidebar", tr("Show sidebar"), "show").on_press(|s: &mut App, tx: &mut Tx| s.act("sidebar", tx)));
        }
        let t = &a.tabs[a.cur];
        r = r.child(icon_btn(a, "back", tr("Back"), "back").opacity(if t.back.is_empty() { 0.35 } else { 1.0 }).on_press(|s: &mut App, tx: &mut Tx| s.act("back", tx))).child(icon_btn(a, "forward", tr("Forward"), "forward").opacity(if t.fwd.is_empty() { 0.35 } else { 1.0 }).on_press(|s: &mut App, tx: &mut Tx| s.act("forward", tx)));
    }
    let View::Note(p) = v else {
        if let View::File(f) = v {
            r = r.child(text(if dir(f).is_empty() { tr("Vault").to_string() } else { dir(f).replace('/', " / ") }).font(UI_R).color(th.mut_).truncate().px(8.0));
        }
        r = r.child(spacer());
        return if main { r } else { r.child(icon_btn(a, "close", tr("Close"), "unsplit").on_press(|s: &mut App| s.side = None)) };
    };
    let d = dir(p).to_string();
    let mut crumb = row().gap(6.0).pl(6.0).min_w(0.0).shrink().center_y();
    let place = if d.is_empty() { tr("Inbox").to_string() } else { d.replace('/', " / ") };
    crumb = crumb.child(text(place).font(UI_R).color(th.faint).truncate());
    r = r.child(crumb).child(spacer());
    let Some(doc) = a.docs.get(p.as_str()) else { return r };
    if doc.secret.is_some() {
        let q = p.clone();
        r = r.child(button(a, if main { "locknow" } else { "locknow2" }, tr("Lock now"), false).h(32.0).mr(8.0).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("lock-now:{q}"), tx)));
    }
    if !narrow && doc.edit.selected().is_empty() {
        let said: usize = crate::comment::threads(&doc.edit.text).iter().map(|t| crate::editor::words(&doc.edit.text[t.at.clone()])).sum();
        let n = crate::editor::words(&doc.edit.text[md::front(&doc.edit.text)..]) - said;
        if n > 0 {
            r = r.child(text(format!("{}, {}", trn(n, "{} word", "{} words"), trf("{} min read", &[&n.div_ceil(230)]))).font(SMALL).color(th.faint).pr(10.0));
        }
    }
    if doc.dirty || doc.saving {
        r = r.child(el().size(6.0, 6.0).radius(3.0).fill(th.icon).key("unsaved").label(tr("Saving")).mr(8.0));
    }
    if a.set.vim && !doc.lock && doc.mode != Mode::Read {
        r = r.child(text(a.vim.label()).font(SMALL).color(th.faint).pr(10.0));
    }
    if doc.lock {
        r = r.child(icon_btn(a, "unlock", tr("Unlock editing"), "lock").on_press(|s: &mut App, tx: &mut Tx| s.act("lock", tx)));
    } else {
        let q = doc.path.clone();
        r = r.child(seg(a, &[(tr("Write"), doc.mode != Mode::Read), (tr("Read"), doc.mode == Mode::Read)], move |s: &mut App, i, _| {
            if let Some(d) = s.docs.get_mut(&q) {
                d.mode = if i == 1 { Mode::Read } else { Mode::Write };
            }
            s.restyle(&q);
        }, if main { "mode" } else { "mode2" }));
    }
    if main {
        let open = crate::comment::threads(doc.text()).iter().filter(|t| !t.done).count();
        if open > 0 {
            r = r.child(text(open.to_string()).font(SMALL_M).color(th.mut_).pl(6.0));
        }
        r = r.child(icon_btn(a, "comment", tr("Comments"), "comments").on_press(|s: &mut App, tx: &mut Tx| s.act("comments", tx)));
    }
    let on = a.set.vaults.get(&a.vkey()).is_some_and(|v| v.stars.contains(p));
    let (s1, m1) = (p.clone(), p.clone());
    r = r.child(el().w(6.0)).child(icon_btn(a, if on { "star" } else { "star-off" }, if on { tr("Unstar") } else { tr("Star") }, if main { "star" } else { "star2" }).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("star:{s1}"), tx)));
    let k = if main { "more" } else { "more2" };
    r = r.child(icon_btn(a, "more", tr("More"), k).on_press(move |s: &mut App| {
        let mut items = vec![mi("source", tr("Plain Markdown"), "source"), mi("find-in", tr("Find in this note"), "find-in"), mi("template", tr("Insert template"), "template"), mi("copy-md", tr("Copy as Markdown"), "copy-md"), mi("copy-rich", tr("Copy as rich text"), "copy-rich"), mi("lock", tr("Lock or unlock editing"), "lock")];
        if s.docs.get(&*m1).is_some_and(|d| d.secret.is_some()) {
            items.extend([mi("lock", tr("Change password"), "password"), mi("unlock", tr("Remove password"), "decrypt")]);
        } else {
            items.push(mi("lock", tr("Lock with a password"), "encrypt"));
        }
        items.extend(note_menu(&m1));
        s.menu = Some(Menu { key: Some(k.into()), at: [0.0; 4], items, sel: 0 });
    }));
    if main { r } else { r.child(icon_btn(a, "close", tr("Close"), "unsplit").on_press(|s: &mut App| s.side = None)) }
}

fn find_bar(a: &App) -> El {
    let th = &a.th;
    let b = a.bar.as_ref().unwrap();
    let n = a.doc().map_or(0, |d| d.finds.len());
    let box_ = |e: El| row().h(34.0).px(10.0).radius(9.0).fill(th.sunk).center_y().w(260.0).child(e.grow(1.0));
    let mut c = col().w_full().px(12.0).pb(8.0).gap(6.0).border_sides([0.0, 0.0, 1.0, 0.0], th.line);
    c = c.child(
        row().gap(6.0).center_y().child(box_(field(a, &b.edit, "find-in", tr("Find in this note")).on_edit_opt(|s: &mut App| s.bar.as_mut().map(|b| &mut b.edit)).on_input_change(|s: &mut App, _| {
            let q = s.bar.as_ref().map(|b| b.edit.text.clone()).unwrap_or_default();
            if let Some(b) = &mut s.bar {
                b.cur = 0;
            }
            s.set_finds(&q);
        }).on_input_key(|s: &mut App, ev, tx| {
            let up = matches!(ev.key, Key::Up) || (ev.key == Key::Enter && ev.mods.shift);
            let go = up || matches!(ev.key, Key::Enter | Key::Down);
            if go {
                s.find_step(up, tx);
            }
            go
        }))).child(text(if b.edit.text.is_empty() { String::new() } else if n == 0 { tr("No matches").into() } else { trf("{} of {}", &[&(b.cur + 1), &n]) }).font(SMALL).color(th.mut_).min_w(72.0)).child(button(a, "rep", tr("Replace"), false).h(32.0).on_press(|s: &mut App| {
            if let Some(b) = &mut s.bar {
                b.open = !b.open;
            }
        })).child(spacer()).child(icon_btn(a, "close", tr("Close find"), "barx").on_press(|s: &mut App| {
            s.bar = None;
            s.set_finds("");
        })),
    );
    if b.open {
        c = c.child(row().gap(6.0).center_y().child(box_(field(a, &b.with, "find-with", tr("Replace with")).on_edit_opt(|s: &mut App| s.bar.as_mut().map(|b| &mut b.with)))).child(button(a, "one", tr("Replace one"), false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| s.replace_in(false, tx))).child(button(a, "all", tr("Replace all"), false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| s.replace_in(true, tx))));
    }
    c
}

fn chip(a: &App, k: &str, v: &Val) -> El {
    let th = &a.th;
    let l = k.to_lowercase();
    let s = v.show();
    let base = row().h(28.0).radius(9.0).px(10.0).gap(7.0).center_y();
    if l == "status" || a.colour_of(&s).is_some() {
        return crate::grid::pill(a, &s);
    }
    if let Val::List(items) = v
        && !matches!(l.as_str(), "tags" | "tag" | "aliases")
        && !s.contains("[[")
    {
        let labels = items.iter().enumerate().map(|(i, x)| {
            let (bg, fg) = a.colour_of(x).unwrap_or((th.sunk, th.text));
            let x1 = x.clone();
            row().key(format!("item{k}{i}")).h(20.0).px(7.0).radius(6.0).center_y().fill(bg).child(text(x.clone()).font(SMALL_M).color(fg).truncate()).on_secondary_press(move |s: &mut App, p, _| s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![mi("highlight", tr("Label colour"), format!("colour:{x1}"))], sel: 0 }))
        });
        return base.border(1.0, th.line).max_w(420.0).child(th.ic(prop_icon(k, Some(v)), 15.0)).child(text(format!("{}:", cap(k))).font(SMALL_M).color(th.text)).children(labels);
    }
    let shown = if let Some(at) = crate::remind::stamp(&s).filter(|_| l == "reminder") { trf("Reminder: {}", &[&crate::remind::label(at)]) } else if let Val::Bool(b) = v { format!("{}: {}", cap(k), if *b { tr("Yes") } else { tr("No") }) } else if let Some(d) = date_in(&s).and_then(|d| d.parse::<jiff::civil::Date>().ok()) { d.strftime("%-d %b %Y").to_string() } else if matches!(l.as_str(), "tags" | "tag") { v.items().iter().map(|t| format!("#{}", t.trim_start_matches('#'))).collect::<Vec<_>>().join("  ") } else { s.replace("[[", "").replace("]]", "") };
    base.border(1.0, th.line).max_w(320.0).child(th.ic(prop_icon(k, Some(v)), 15.0)).child(text(if matches!(l.as_str(), "tags" | "tag") || date_in(&s).is_some() || matches!(v, Val::Bool(_)) || s.starts_with("[[") { shown } else { format!("{}: {shown}", cap(k)) }).font(SMALL_M).color(th.text).truncate())
}

fn chips(a: &App, n: &Note, lock: bool) -> El {
    let th = &a.th;
    let mut r = row().w_full().flex_wrap().gap(8.0).center_y();
    for (k, v) in n.props.iter().filter(|p| !crate::cover::KEYS.contains(&p.0.as_str()) && !crate::face::KEYS.contains(&p.0.as_str()) && !matches!(p.0.as_str(), "icon" | "locked" | "title" | "order" | "position" | "cssclasses") && p.1 != Val::Null) {
        if let Some((_, _, e)) = a.prop_edit.as_ref().filter(|e| *e.0 == *n.path && e.1 == *k) {
            r = r.child(prop_field(a, k, e));
            continue;
        }
        let (p, k1, v1, k2, v2) = (n.path.clone(), k.clone(), v.clone(), k.clone(), v.clone());
        r = r.child(chip(a, k, v).key(format!("chip{k}")).role("button").label(format!("{}: {}", cap(k), v.show())).help(cap(k)).cursor(Cursor::Pointer).hover_fill(th.sunk).on_press(move |s: &mut App, tx: &mut Tx| {
            if lock {
                return;
            }
            if let Val::Bool(b) = v1 {
                return s.set_prop(&p, &k1, Some(Val::Bool(!b)), tx);
            }
            let many = matches!(v1, Val::List(_));
            let mut seen: Vec<String> = Vec::new();
            let mut again = false;
            for v in s.ix.notes.iter().filter_map(|n| n.prop(&k1)).flat_map(Val::items).filter(|v| !v.is_empty()) {
                if seen.contains(&v) {
                    again = true;
                } else {
                    seen.push(v);
                }
            }
            let plain = matches!(v1, Val::Text(_) | Val::List(_)) && !matches!(k1.to_lowercase().as_str(), "tags" | "tag" | "aliases" | "reminder") && !seen.iter().any(|v| v.contains("[[") || v.chars().count() > 40 || date_in(v).is_some());
            if k1.eq_ignore_ascii_case("status") || (plain && seen.len() <= 12 && (many || again)) {
                let now = v1.items();
                let act = if many { "flip-prop" } else { "set-prop" };
                let mut items: Vec<_> = seen.iter().take(12).map(|v| mi(if now.contains(v) { "tick" } else { "" }, v, format!("{act}:{k1}={v}"))).collect();
                items.push(mi("edit-value", tr("Type another"), if many { format!("add-item:{k1}") } else { format!("new-prop:{k1}") }));
                items.push(mi("remove", tr("Remove"), format!("set-prop:{k1}=")));
                s.menu = Some(Menu { key: Some(format!("chip{k1}")), at: [0.0; 4], items, sel: 0 });
                return;
            }
            let mut e = TextEdit::new(v1.items().join(", "));
            e.set_selection(0, e.text.len());
            s.prop_edit = Some((p.clone(), k1.clone(), e));
            tx.focus_when_shown("prop", false);
        }).on_secondary_press(move |s: &mut App, p, _| s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![mi("edit-value", tr("Edit"), format!("new-prop:{k2}")), mi("highlight", tr("Label colour"), format!("colour:{}", v2.show())), mi("remove", tr("Remove from this note"), format!("set-prop:{k2}=")), mi("props", tr("All properties"), "props")], sel: 0 })));
    }
    if let Some((_, k, e)) = a.prop_edit.as_ref().filter(|e| *e.0 == *n.path && !n.props.iter().any(|p| p.0 == e.1)) {
        r = r.child(prop_field(a, k, e));
    }
    if !lock {
        r = r.child(row().key("add-prop").role("button").label(tr("Add property")).h(28.0).px(9.0).gap(6.0).radius(14.0).center_y().cursor(Cursor::Pointer).hover_fill(th.sunk).child(th.icm("add", 13.0, th.faint)).child(text(tr("Property")).font(SMALL_M).color(th.faint)).on_press(|s: &mut App, tx: &mut Tx| s.act("add-prop", tx)));
    }
    r
}

fn prop_done(s: &mut App, tx: &mut Tx) {
    if let Some((p, k, e)) = s.prop_edit.take() {
        let t = e.text.trim();
        let v = if t.is_empty() { None } else if matches!(k.as_str(), "tags" | "tag" | "aliases") || s.ix.get(&p).and_then(|n| n.prop(&k)).is_some_and(|v| matches!(v, Val::List(_))) { Some(Val::List(t.split(',').map(|x| x.trim().trim_start_matches('#').to_string()).filter(|x| !x.is_empty()).collect())) } else { Some(Val::parse(t)) };
        s.set_prop(&p, &k, v, tx);
    }
}

fn prop_field(a: &App, k: &str, e: &TextEdit) -> El {
    let th = &a.th;
    row().h(28.0).radius(14.0).px(11.0).gap(7.0).center_y().fill(th.sunk).border(1.0, th.strong).child(text(cap(k)).font(SMALL_M).color(th.mut_)).child(text_input(e, SMALL).key("prop").label(cap(k)).single_line().color(th.text).w((e.text.chars().count() as f32 * 7.5 + 22.0).clamp(30.0, 240.0)).on_edit_opt(|s: &mut App| s.prop_edit.as_mut().map(|e| &mut e.2)).on_submit(prop_done).on_focus_lost(prop_done).on_input_key(|s: &mut App, ev, _| {
        let x = ev.key == Key::Escape;
        if x {
            s.prop_edit = None;
        }
        x
    }))
}

fn title_done(s: &mut App, p: &str, tx: &mut Tx) {
    let Some(d) = s.docs.get(p) else { return };
    let new = crate::app::clean(&d.title.text);
    if new.is_empty() || new == stem(p) {
        if let Some(d) = s.docs.get_mut(p) {
            d.title = TextEdit::new(stem(p));
        }
        return;
    }
    let old = stem(p).to_string();
    if old.starts_with("Untitled") && d.mode != Mode::Read {
        s.change_text(p, |t| t.split_inclusive('\n').map(|l| if l.trim_end() == format!("# {old}") { l.replace(&old, &new) } else { l.into() }).collect(), tx);
    }
    s.move_to(p, &join(dir(p), &format!("{new}.md")));
}

pub fn note_page(a: &App, cx: &mut Cx<App>, p: &str) -> El {
    let th = &a.th;
    let (Some(d), Some(n)) = (a.docs.get(p), a.ix.get(p)) else {
        return if a.is_sealed(p) { crate::lock::page(a, p) } else { empty(a, "note", tr("This note is gone"), tr("It was moved or deleted outside Mike.")) };
    };
    let live = d.secret.as_ref().map(|_| Arc::new(crate::note::parse(n.path.clone(), d.text().into(), n.mtime, n.ctime)));
    let n = live.as_ref().unwrap_or(n);
    let key: Arc<str> = n.path.clone();
    let read = d.mode == Mode::Read;
    let (k1, k2, k3, k4) = (key.clone(), key.clone(), key.clone(), key.clone());
    let pi = p.to_string();
    let tile = el().key(format!("tile:{p}")).role("button").label(tr("Change icon")).size(48.0, 48.0).radius(14.0).center().fill(th.sunk).hover_fill(th.hover).cursor(Cursor::Pointer).child(note_icon(a, &a.icon_of(n), 28.0)).on_press(move |s: &mut App| s.ask = Some(Ask::Icon { path: pi.as_str().into(), edit: TextEdit::new("") }));
    let ts_ = TITLE.tracking(-0.9).family(a.fonts.head);
    let title = if read {
        text(stem(p).to_string()).font(ts_).color(th.text).wrap().selectable(true)
    } else {
        text_input(&d.title, ts_).key(format!("title:{p}")).label(tr("Title")).placeholder("Untitled", th.faint).color(th.text).w_full().on_edit_opt(move |s: &mut App| s.docs.get_mut(&k1).map(|d| &mut d.title)).on_focus_lost(move |s: &mut App, tx: &mut Tx| title_done(s, &k2, tx)).on_input_key(move |s: &mut App, ev, tx| {
            let go = matches!(ev.key, Key::Enter | Key::Down | Key::Tab);
            if go {
                tx.focus_when_shown(format!("edit:{k3}"), false);
            }
            if ev.key == Key::Escape
                && let Some(d) = s.docs.get_mut(&k3)
            {
                d.title = TextEdit::new(stem(&k3));
            }
            go
        })
    };
    a.face.set(crate::face::of(n));
    let mut head = col().w_full().gap(12.0).pb(18.0);
    if let Some(c) = crate::cover::view(a, n) {
        head = head.child(c);
    }
    let head = head.child(tile).child(title).child(chips(a, n, d.lock));
    let crumb = d.only.and_then(|at| crate::editor::unit_at(d.text(), at)).map(|u| {
        let name = md::plain(d.text()[u.at.clone()].lines().next().unwrap_or("").trim_start().trim_start_matches(['#', '-', '*', ' ']));
        let p = key.clone();
        row().w_full().gap(8.0).pb(10.0).center_y().child(button(a, "unfocus", tr("Whole note"), false).h(30.0).on_press(move |s: &mut App| s.focus_on(&p, None))).child(th.icm("right", 11.0, th.faint)).child(text(name).font(SMALL_M).color(th.mut_).truncate())
    });
    let body = if read { block::blocks(a, d.text(), &Src { path: key.clone(), map: [(0, 0)].into(), depth: 0, key: 0 }, &d.folded) } else { col().ml(-block::GUTTER).pl(block::GUTTER).hover_group().child(editor(a, cx, p)) };
    let wide = a.width() + 64.0;
    let mut c = col().w_full().max_w(wide).px(32.0).pt(if a.focus_mode { 80.0 } else { 28.0 }).child(head).children(crumb).child(body);
    c = c.child(el().key(format!("tail:{p}")).focusable(false).w_full().h(if a.set.typewriter { 420.0 } else { 90.0 }).cursor(Cursor::Text).on_press(move |s: &mut App, tx: &mut Tx| {
        if let Some(d) = s.docs.get_mut(&k4).filter(|d| d.mode != Mode::Read) {
            let n = d.edit.text.len();
            if !d.edit.text.is_empty() && !d.edit.text.ends_with('\n') && d.sheet.blocks.last().is_some_and(|b| b.rich()) {
                d.edit.set_caret(n);
                d.edit.insert("\n");
                s.changed(&k4, tx);
            }
            let n = s.docs[&k4].edit.text.len();
            s.jump_to(&k4, n, tx);
        }
    }));
    if !a.focus_mode {
        c = c.child(backlinks(a, n, p));
    }
    let q = p.to_string();
    let scroll = scroller(&format!("page:{p}")).grow(1.0).flex_basis(0.0).min_h(0.0).on_scroll_offset_state(move |s: &mut App, o, _| {
        let k = s.vkey();
        s.set.vaults.entry(k).or_default().spots.entry(q.clone()).or_default().0 = o.offset[1];
    }).child(row().w_full().justify_center().child(c));
    let mut wrap = col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).child(scroll);
    if !a.focus_mode {
        wrap = wrap.child(outline(a, p)).child(status(a, d));
    }
    a.face.set(Default::default());
    wrap
}

fn status(a: &App, d: &crate::app::Doc) -> El {
    let s = d.edit.selected();
    let t = if s.is_empty() { return el() } else { s };
    let words = t.split_whitespace().count();
    let mut l = format!("{}, {}", trn(words, "{} word", "{} words"), trn(t.chars().count(), "{} character", "{} characters"));
    if let Some(n) = crate::editor::sum(t).filter(|_| t.contains(char::is_whitespace)) {
        l.push_str(&trf(", sum {}", &[&n]));
    }
    row().left_frac(0.01).bottom_frac(0.012).h(26.0).px(10.0).radius(8.0).center_y().fill(a.th.float).border(1.0, a.th.line).child(text(l).font(SMALL).color(a.th.mut_))
}

fn editor(a: &App, _cx: &mut Cx<App>, p: &str) -> El {
    let th = &a.th;
    let d = &a.docs[p];
    let sh = &d.sheet;
    let st = if d.mode == Mode::Source { mono(15.0, 25.0) } else { block::style(a) };
    let k: Arc<str> = d.path.clone();
    let mut e = text_input(&d.edit, st).key(format!("edit:{p}")).label(tr("Note text")).return_inserts_newline(true).multi_caret_click(MultiCaretClick::Alt).color(th.text).w_full().spans(sh.spans.to_vec()).spellcheck(a.set.spell).spellcheck_skip(sh.blocks.iter().filter(|b| matches!(b.kind, Kind::Code | Kind::Math)).map(|b| b.at.clone()));
    if !sh.paint.hide.is_empty() {
        e = e.conceal(sh.paint.hide.iter().cloned());
    }
    if !sh.paint.swap.is_empty() {
        e = e.replace_ranges(sh.paint.swap.iter().cloned());
    }
    if !sh.paint.math.is_empty() {
        let base = st.size;
        let m: std::collections::HashMap<String, crate::tex::Pic> = sh.paint.math.iter().filter_map(|(r, k)| Some((format!("{k}{}", &d.edit.text[r.clone()]), a.tex(d.edit.text.get(r.clone())?, base * k)?))).collect();
        e = e.pill_inline_image(move |id| m.get(id).map(|p| p.inline())).pill_colors(rune::Color::TRANSPARENT, Some(th.mut_));
    }
    if !sh.paint.fam.is_empty() {
        e = e.span_families(sh.paint.fam.iter().cloned());
    }
    if !sh.paint.fills.is_empty() {
        e = e.line_fills(sh.paint.fills.iter().cloned());
    }
    if !sh.paint.deco.is_empty() {
        e = e.text_decorations(sh.paint.deco.iter().cloned());
    }
    if d.edit.text.len() == d.body() {
        e = e.placeholder(tr("Write, or type / for blocks"), th.faint);
    }
    if !sh.widgets.is_empty() {
        let src = Src { path: k.clone(), map: [(0, 0)].into(), depth: 0, key: 0 };
        let t = d.text();
        e = e.line_widgets(sh.widgets.iter().map(|(at, b, live)| {
            let w = if *live {
                let body = if b.kind == Kind::Code { b.code_body(t) } else { &t[b.at.clone()] };
                let k = vault::hash(body) ^ 7;
                if b.kind == Kind::Code { block::diagram(a, body, k).map_or_else(|e| text(e).font(SMALL).color(th.mut_), |d| row().w_full().center().child(d)) } else { block::widget(a, t, b, &src) }
            } else {
                block::widget(a, t, b, &src)
            };
            let mut w = el().w_full().py(7.0).child(w);
            if !*live && d.mode == Mode::Write {
                w = w.child(block::handle(a, &k, b.at.start).absolute(-42.0, 10.0));
                if a.grab.is_some_and(|g| g.1 == b.at.start) {
                    w = w.child(block::landing(a).w_full().absolute(0.0, 0.0));
                }
            }
            (*at, LineWidgetHeight::Auto, w)
        }));
    }
    if a.set.vim && !d.lock {
        if a.vim.mode != vim::Mode::Insert {
            let mut block = CaretStyle::DEFAULT;
            block.shape = CaretShape::Block;
            e = e.caret_style(block);
        }
        let q = k.clone();
        e = e.on_key_preview(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| s.vim_key(&q, ev, tx));
    }
    if d.mode == Mode::Write {
        let t = d.text();
        let arrows = crate::editor::folds(&sh.blocks, &d.folded);
        let only = d.only.map(|at| crate::editor::within(t, at));
        let mut fold = None;
        let folded: Vec<usize> = sh.blocks.iter().filter(|b| crate::editor::tucked(&mut fold, b, &d.folded)).map(|b| b.at.start).collect();
        let us: Vec<_> = crate::editor::units(t).into_iter().filter(|u| !folded.contains(&u.at.start) && !sh.widgets.iter().any(|w| !w.2 && w.1.at.start == u.at.start) && only.as_ref().is_none_or(|r| r.contains(&u.at.start))).collect();
        let end = a.grab.is_some_and(|g| g.1 == t.len());
        let last = us.len().saturating_sub(1);
        e = e.line_widgets(us.into_iter().enumerate().map(|(n, u)| {
            let at = u.at.start;
            let x = if u.kind == Kind::Item { t[at..].chars().take_while(|c| c.is_whitespace()).count() as f32 * 9.0 } else { 0.0 };
            let up = match u.kind {
                Kind::Item => -24.0,
                Kind::Head(_) => -27.0,
                _ => -23.0,
            };
            let first = t[at..].find('\n').map_or(t.len(), |i| at + i);
            let mut w = el().w_full().h(0.01).child(block::handle(a, &k, at).absolute(x - 42.0, up));
            if let Some(&(_, shut)) = arrows.iter().find(|x| x.0 == at) {
                w = w.child(block::fold_arrow(a, &k, at, shut).absolute(x - 22.0, up));
            }
            if a.grab.is_some_and(|g| g.1 == at) {
                w = w.child(block::landing(a).w_full().absolute(x, up - 6.0));
            }
            if end && n == last {
                w = w.child(block::landing(a).w_full().absolute(x, 1.0));
            }
            (first, LineWidgetHeight::Fixed(0.01), w)
        }));
    }
    let ks: [Arc<str>; 9] = std::array::from_fn(|_| k.clone());
    let [a1, a2, a3, a4, a5, a6, a7, a8, a9] = ks;
    e.on_edit_opt(move |s: &mut App| s.docs.get_mut(&a1).map(|d| &mut d.edit))
        .on_input_change(move |s: &mut App, tx: &mut Tx| s.changed(&a2, tx))
        .on_input_selection(move |s: &mut App, tx: &mut Tx| s.moved(&a3, tx))
        .on_input_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| s.edit_key(&a4, ev, tx))
        .on_input_paste(move |s: &mut App, c, tx| s.paste(&a5, c, tx))
        .on_focus_change(move |s: &mut App, on, _| {
            if let Some(d) = s.docs.get_mut(&a6) {
                d.focused = on;
            }
            if !on {
                s.sug = None;
            }
            s.restyle(&a6);
        })
        .on_input_press(move |s: &mut App, p, tx| press(s, &a7, p, tx))
        .on_hover_offset(move |s: &mut App, at, tx| {
            let hit = at.and_then(|i| s.docs.get(&a8).and_then(|d| d.sheet.paint.links.iter().find(|l| l.0.contains(&i)).map(|l| l.1.clone())));
            let m = s.mouse;
            if at.is_none() && s.hover.as_ref().is_some_and(|h| (m[0] - h.rect[0]).abs() < 60.0 && m[1] >= h.rect[1] - 2.0 && m[1] <= h.rect[1] + h.rect[3] + 2.0) {
                return;
            }
            s.point(&a8, hit.as_deref(), Some([m[0] - 8.0, m[1] - 14.0, 16.0, 28.0]), tx);
        })
        .on_drop_files(move |s: &mut App, f, tx| {
            let _ = &a9;
            s.add_files(f, tx);
        })
        .dir_by_paragraph()
        .on_secondary_press(|s: &mut App, p, _| {
            let mut items = vec![mi("reminder", tr("Set a reminder"), "remind"), mi("comment", tr("Comment"), "comment"), mi("bold", tr("Bold"), "bold"), mi("italic", tr("Italic"), "italic"), mi("highlight", tr("Highlight"), "highlight"), mi("highlight", tr("Text colour"), "tint:text"), mi("highlight", tr("Background colour"), "tint:back"), mi("inline-code", tr("Code"), "inline-code"), mi("link", tr("Link"), "link"), mi("split-note", tr("Move to a new note"), "split-note"), mi("focus", tr("Focus on this heading or item"), "zoom-here")];
            if s.set.ai.provider != crate::ai::Provider::Off {
                items.extend([mi("p-bulb", tr("Summarise"), "ai-summarise"), mi("p-bulb", tr("Rewrite"), "ai-rewrite"), mi("p-bulb", tr("Translate"), "ai-translate")]);
            }
            for (ic, l, h) in [("h2", tr("Heading"), "## "), ("tasks", tr("Task"), "- [ ] "), ("bullets", tr("List"), "- "), ("quote", tr("Quote"), "> "), ("text", tr("Plain text"), "")] {
                items.push(mi(ic, &trf("Turn into {}", &[&l.to_lowercase()]), format!("turn:{h}")));
            }
            if let Some(n) = s.hovered_note() {
                items.insert(0, mi("sidebar", tr("Open at the side"), format!("at-side:{n}")));
                s.hover = None;
            }
            s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items, sel: 0 });
        })
}

fn press(s: &mut App, p: &str, ev: &rune::InputPress, tx: &mut Tx) -> bool {
    if ev.mods().alt {
        return false;
    }
    let Some(d) = s.docs.get_mut(p) else { return false };
    let Some(g) = ev.glyph_offset() else { return false };
    d.placed = true;
    if ev.mods().ctrl && ev.mods().shift {
        let link = d.sheet.paint.links.iter().find(|l| l.0.contains(&g)).map(|l| l.1.clone());
        let Some(note) = link.and_then(|id| s.link_note(p, &id)) else { return false };
        s.peek(&note, tx);
        return true;
    }
    if ev.clicks() > 1 || ev.mods().shift {
        return false;
    }
    let box_ = d.sheet.blocks.iter().find(|b| b.task.is_some() && b.at.start <= g && g < b.mark + 4);
    if let Some(b) = box_ {
        let at = b.mark + 1;
        s.toggle_task(p, at, tx);
        return true;
    }
    if let Some((_, id)) = d.sheet.paint.links.iter().find(|l| l.0.contains(&g)).cloned() {
        let on = d.focused && {
            let l = crate::editor::line_of(&d.edit.text, d.edit.focus);
            l.contains(&g)
        };
        if !on || ev.mods().ctrl {
            let new = ev.mods().ctrl != s.set.new_tab;
            s.follow(p, &id, new, tx);
            return true;
        }
    }
    false
}

fn backlinks(a: &App, n: &Arc<Note>, p: &str) -> El {
    let th = &a.th;
    let Some(id) = a.ix.ids.get(p) else { return el() };
    let mut by: Vec<(u32, Vec<u32>)> = Vec::new();
    for (f, l) in &a.ix.back[*id as usize] {
        match by.iter_mut().find(|b| b.0 == *f) {
            Some(b) => b.1.push(*l),
            None => by.push((*f, vec![*l])),
        }
    }
    let c = col().w_full().pb(90.0).gap(2.0).child(el().w_full().h(1.0).fill(th.line)).child(text(match by.len() {
        0 => tr("No notes link here yet").to_string(),
        1 => tr("Linked from 1 note").into(),
        x => trf("Linked from {} notes", &[&x]),
    }).font(SMALL_M).color(th.faint).pt(16.0).pb(6.0));
    let mut c = c;
    for (f, ls) in by.iter().take(60) {
        let s = &a.ix.notes[*f as usize];
        let at = s.links[ls[0] as usize].at.start;
        let l = md::plain(s.line_at(at).trim_start_matches(['-', '#', '>', ' ', '*'])).replace("[ ] ", "").replace("[x] ", "");
        c = c.child(note_row(a, *f, &l, "bl"));
    }
    let name = a.name_of(n);
    if name.len() > 3 {
        let k = format!("men{p}");
        let open = a.panel == Some("mentions");
        c = c.child(row().key(k).role("button").label(tr("Unlinked mentions")).h(34.0).gap(8.0).pt(8.0).center_y().cursor(Cursor::Pointer).child(th.icm(if open { "down" } else { "right" }, 12.0, th.faint)).child(text(tr("Mentions without a link")).font(SMALL_M).color(th.faint)).on_press(|s: &mut App| s.panel = if s.panel == Some("mentions") { None } else { Some("mentions") }));
        if open {
            let ix = a.ix.clone();
            let mut any = false;
            for (f, at) in crate::find::search(&ix, &format!("\"{name}\""), 200).into_iter().filter(|f| f.id != *id).filter_map(|f| crate::find::mention(&ix.notes[f.id as usize], &name).map(|at| (f, at))).take(20) {
                let s = &ix.notes[f.id as usize];
                any = true;
                let (sp, to, len) = (s.path.clone(), ix.link_name(p), name.len());
                c = c.child(row().w_full().center_y().child(note_row(a, f.id, &md::plain(s.line_at(at)), "mn").grow(1.0).min_w(0.0)).child(button(a, &format!("lk{}", s.path), tr("Link"), false).h(30.0).on_press(move |s: &mut App, tx: &mut Tx| {
                    s.change_text(&sp, |t| {
                        let w = &t[at..at + len];
                        let l = if w == to { format!("[[{to}]]") } else { format!("[[{to}|{w}]]") };
                        format!("{}{l}{}", &t[..at], &t[at + len..])
                    }, tx);
                })));
            }
            if !any {
                c = c.child(text(tr("None found")).font(SMALL).color(th.faint));
            }
        }
    }
    c
}

fn outline(a: &App, p: &str) -> El {
    let th = &a.th;
    let d = &a.docs[p];
    let hs: Vec<(u8, usize, String)> = d.sheet.blocks.iter().filter_map(|b| if let Kind::Head(n) = b.kind { Some((n, b.at.start, md::plain(&d.edit.text[b.mark.min(b.at.end)..b.at.end]))) } else { None }).collect();
    if hs.len() < 2 {
        return el();
    }
    let read = d.mode == Mode::Read;
    let open = a.panel == Some("outline");
    let mut c = col().key("outline").right_frac(0.008).top_frac(0.06).padding(8.0).radius(14.0).on_hover_change(|s: &mut App, on, _| {
        if on || s.panel == Some("outline") {
            s.panel = on.then_some("outline");
        }
    });
    if open {
        c = c.fill(th.float).border(1.0, th.strong).w(250.0).max_h(420.0).scroll(ScrollSpec::default());
    } else {
        c = c.gap(9.0).role("button").label(tr("Outline")).cursor(Cursor::Pointer).on_press(|s: &mut App| s.panel = Some("outline"));
    }
    for (n, at, t) in hs.iter().take(80) {
        if open {
            let (q, at) = (p.to_string(), *at);
            c = c.child(row().key(format!("ol{at}")).role("link").label(t.clone()).w_full().h(32.0).pl(10.0 + (*n as f32 - 1.0) * 12.0).pr(10.0).radius(9.0).center_y().hover_fill(th.sel).cursor(Cursor::Pointer).child(text(t.clone()).font(UI_R).color(if *n < 3 { th.text } else { th.mut_ }).truncate()).on_press(move |s: &mut App, tx: &mut Tx| {
                if read { tx.scroll_into_view(format!("h{at}")) } else { s.jump_to(&q, at, tx) }
            }));
        } else {
            c = c.child(row().w(26.0).justify_end().child(el().size(if *n == 1 { 20.0 } else if *n == 2 { 14.0 } else { 9.0 }, 2.0).radius(1.0).fill(th.strong)));
        }
    }
    c
}

pub fn cell_done(s: &mut App, tx: &mut Tx) {
    if let Some(c) = s.cell.take() {
        let v = c.edit.text.trim().replace('|', "\\|").replace('\n', "<br>");
        s.change_text(&c.path, |t| if c.at.end <= t.len() && t.is_char_boundary(c.at.start) && t.is_char_boundary(c.at.end) { let pad = if c.at.is_empty() { " " } else { "" }; format!("{}{pad}{v}{pad}{}", &t[..c.at.start], &t[c.at.end..]) } else { t.to_string() }, tx);
    }
}

pub fn cell_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Escape => s.cell = None,
        Key::Enter => cell_done(s, tx),
        Key::Tab => {
            let Some(c) = &s.cell else { return false };
            let (p, at) = (c.path.clone(), c.at.start);
            cell_done(s, tx);
            let Some(d) = s.docs.get(&p) else { return true };
            let Some(b) = d.sheet.blocks.iter().find(|b| b.kind == Kind::Table && b.at.contains(&at)) else { return true };
            let t = &d.edit.text;
            let mut all = Vec::new();
            let mut i = b.at.start;
            for (n, l) in t[b.at.clone()].split_inclusive('\n').enumerate() {
                if n != 1 {
                    all.extend(md::cells(l.trim_end_matches('\n')).into_iter().map(|r| r.start + i..r.end + i));
                }
                i += l.len();
            }
            let j = all.iter().rposition(|r| r.start <= at).unwrap_or(0);
            let j = if ev.mods.shift { j.checked_sub(1) } else { Some(j + 1) };
            if let Some(r) = j.and_then(|j| all.get(j)) {
                let mut edit = TextEdit::new(t[r.clone()].replace("\\|", "|"));
                edit.set_selection(0, edit.text.len());
                s.cell = Some(crate::app::Cell { path: p, at: r.clone(), edit });
                tx.focus_when_shown("cell", false);
            }
        }
        _ => return false,
    }
    true
}

fn file_page(a: &App, f: &str) -> El {
    let th = &a.th;
    let p = f.to_string();
    let bar = row().gap(8.0).pt(14.0).child(button(a, "fopen", tr("Open in its app"), true).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("open-file:{p}"), tx)));
    let p = f.to_string();
    let bar = bar.child(button(a, "freveal", tr("Show in file manager"), false).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("reveal:{p}"), tx)));
    if block::is_image(f)
        && let Some(i) = a.image(f)
    {
        return col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).px(24.0).pb(24.0).center().child(el().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).pixels_fit(i.pixels(), SurfaceFit::Fit)).child(row().center().child(bar));
    }
    el().w_full().grow(1.0).center().child(col().center().child(th.ic(block::file_icon(f), 48.0)).child(text(stem(f).to_string()).font(ts(17.0, 26.0, 600.0)).color(th.text).pt(12.0)).child(bar))
}

pub fn heading(a: &App, t: &str, sub: &str) -> El {
        let mut c = col().w_full().gap(4.0).pb(16.0).child(text(t.to_string()).font(ts(28.0, 36.0, 600.0).tracking(-0.6)).color(a.th.text));
    if !sub.is_empty() {
        c = c.child(text(sub.to_string()).font(UI_R).color(a.th.mut_).wrap());
    }
    c
}

fn open_row(a: &App, f: &Arc<str>) -> El {
    let th = &a.th;
    let (p, q) = (f.to_string(), f.to_string());
    let kind = if f.ends_with(".canvas") { tr("Canvas") } else if f.ends_with(".base") { tr("Database") } else if crate::pad::is_pad(f) { tr("Drawing") } else { tr("Table") };
    let name = crate::pad::title(f).to_string();
    row().key(format!("of:{f}")).role("button").label(name.clone()).w_full().min_h(52.0).px(10.0).gap(11.0).radius(10.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(th.ic(block::file_icon(f), 20.0)).child(col().grow(1.0).min_w(0.0).child(text(name).font(UI).color(th.text).truncate()).child(text(kind).font(SMALL).color(th.mut_)))
        .on_press(move |s: &mut App, tx: &mut Tx| s.open(View::File(p.clone()), false, tx))
        .on_middle_press(move |s: &mut App, tx: &mut Tx| s.open(View::File(q.clone()), true, tx))
}

fn list(a: &App, t: &str, sub: &str, ids: Vec<u32>, files: Vec<Arc<str>>, none: &str) -> El {
    if ids.is_empty() && files.is_empty() {
        return empty(a, if t.starts_with('#') { "tags" } else if t == tr("Inbox") { "inbox" } else { "star" }, &trf("{} is empty", &[&t]), none);
    }
    let n = ids.len();
    let sub = if sub.is_empty() { trn(n, "{} note", "{} notes") } else { sub.to_string() };
    let ids: Arc<[u32]> = ids.into();
    let ids2 = ids.clone();
    let files: Arc<[Arc<str>]> = files.into();
    let files2 = files.clone();
    col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).px(24.0).pt(10.0).center_y().child(heading(a, t, &sub).max_w(760.0)).child(
        scroller(&format!("list{t}")).grow(1.0).flex_basis(0.0).min_h(0.0).child(col().key("rows").w_full().virtual_rows::<App>(n + files.len(), 52.0, move |s, i| Cow::Owned(if i >= n { files[i - n].to_string() } else { s.ix.notes.get(ids[i] as usize).map_or(String::new(), |n| n.path.to_string()) }), move |s, i| {
            if i >= n {
                return row().w_full().justify_center().child(open_row(s, &files2[i - n]).max_w(760.0));
            }
            let Some(n) = s.ix.notes.get(ids2[i] as usize) else { return el() };
            let first = md::plain(n.body().lines().find(|l| !l.trim().is_empty() && !l.starts_with('#')).unwrap_or(""));
            row().w_full().justify_center().child(note_row(s, ids2[i], if first.is_empty() { tr("Empty note") } else { &first }, "ls").max_w(760.0))
        })),
    )
}

fn task_row(a: &App, n: &Note, t: &Task) -> El {
    let th = &a.th;
    let (p, at) = (n.path.clone(), t.at);
    let (q, at2) = (n.path.to_string(), t.at);
    let mut r = row().w_full().min_h(44.0).px(8.0).gap(12.0).radius(10.0).center_y().hover_fill(th.sunk).child(check(th, t.state).key(format!("tk{}{at}", n.path)).role("checkbox").label(t.text.to_string()).checked(t.done()).cursor(Cursor::Pointer).on_press(move |s: &mut App, tx: &mut Tx| s.toggle_task(&p, at, tx))).child(
        col().key(format!("tt{}{at}", n.path)).role("link").label(t.text.to_string()).grow(1.0).min_w(0.0).py(6.0).cursor(Cursor::Pointer).child(text(md::plain(&t.text)).font(UI_R).color(if t.done() { th.faint } else { th.text }).truncate()).child(text(a.name_of(n)).font(SMALL).color(th.faint).truncate()).on_press(move |s: &mut App, tx: &mut Tx| {
            s.open(View::Note(q.clone()), false, tx);
            s.jump_to(&q, at2, tx);
        }),
    );
    if let Some(at) = t.remind.filter(|_| !t.done()) {
        r = r.child(row().gap(6.0).center_y().child(th.ic("reminder", 15.0)).child(text(crate::remind::label(at)).font(SMALL_M).color(th.mut_)));
    }
    if !t.due.is_empty() {
        let d = &t.due;
        let late = !t.done() && **d < *today().to_string();
        let s = d.parse::<jiff::civil::Date>().map_or(d.to_string(), |d| date(&d.strftime("%-d %b").to_string()));
        r = r.child(row().gap(6.0).center_y().child(th.ic("date", 15.0)).child(text(s).font(SMALL_M).color(if late { th.vivid(3) } else { th.mut_ })));
    }
    r
}

fn tasks(a: &App) -> El {
    let th = &a.th;
    let (t, week) = (today().to_string(), today().saturating_add(jiff::Span::new().days(7)).to_string());
    let mut g: [(&str, Vec<(&Note, &Task)>); 5] = [(tr("Late"), vec![]), (tr("Today"), vec![]), (tr("Next 7 days"), vec![]), (tr("Later"), vec![]), (tr("No date"), vec![])];
    let mut done = 0;
    for n in a.ix.notes.iter().filter(|n| !a.is_tmpl(&n.path)) {
        for k in &n.tasks {
            if k.done() {
                done += 1;
                continue;
            }
            let i = match &*k.due {
                "" => 4,
                d if *d < *t => 0,
                d if *d == *t => 1,
                d if *d <= *week => 2,
                _ => 3,
            };
            g[i].1.push((n, k));
        }
    }
    let open: usize = g.iter().map(|x| x.1.len()).sum();
    if open == 0 {
        return col().child(heading(a, tr("Tasks"), if done > 0 { tr("Everything is done.") } else { tr("Write \"- [ ] \" in any note to make a task.") }));
    }
    let mut c = col().w_full().child(heading(a, tr("Tasks"), &format!("{}, {}", trn(open, "{} open", "{} open in all"), trn(done, "{} done", "{} done in all"))));
    for (name, mut v) in g {
        if v.is_empty() {
            continue;
        }
        v.sort_by(|x, y| x.1.due.cmp(&y.1.due).then(y.1.rank.cmp(&x.1.rank)));
        c = c.child(row().pt(14.0).pb(4.0).pl(8.0).gap(8.0).child(text(name).font(SMALL_M).color(if name == tr("Late") { th.vivid(3) } else { th.mut_ })).child(text(v.len().to_string()).font(SMALL).color(th.faint)));
        for (n, k) in v.into_iter().take(300) {
            c = c.child(task_row(a, n, k));
        }
    }
    c
}

fn search(a: &App) -> El {
    let th = &a.th;
    let q = &a.search.text;
    let mut c = col().w_full().gap(4.0).child(heading(a, tr("Search"), "")).child(row().w_full().h(42.0).px(12.0).gap(10.0).radius(10.0).center_y().fill(th.sunk).border(1.0, th.line).child(th.ic("search", 18.0)).child(field(a, &a.search, "search", tr("Words, \"exact phrase\", tag:, path:, task:, -without")).grow(1.0).on_edit(|s: &mut App| &mut s.search).on_input_change(|s: &mut App, _| {
        let q = s.search.text.clone();
        let i = s.cur;
        if let View::Search(v) = &mut s.tabs[i].view {
            *v = q;
        }
        s.run_search();
    })));
    if q.trim().is_empty() {
        let v: Vec<_> = a.vs().stars.into_iter().filter_map(|s| s.strip_prefix('?').map(str::to_string)).collect();
        if !v.is_empty() {
            c = c.child(text(tr("Saved searches")).font(SMALL).color(th.faint).pt(14.0));
        }
        for s in v {
            c = c.child(saved_search(a, &s));
        }
        return c;
    }
    let on = a.set.vaults.get(&a.vkey()).is_some_and(|v| v.stars.iter().any(|s| s.strip_prefix('?') == Some(q.trim())));
    let mut bar = row().w_full().pt(8.0).gap(8.0).center_y();
    if let Some(w) = &a.swap {
        let v = a.swap_in();
        let n: usize = v.iter().map(|x| x.1).sum();
        let k = v.len();
        bar = bar.child(row().h(34.0).px(10.0).radius(9.0).fill(th.sunk).center_y().grow(1.0).child(field(a, w, "swap", tr("Replace with")).grow(1.0).on_edit_opt(|s: &mut App| s.swap.as_mut())));
        bar = bar.child(button(a, "swap-go", &trf("Replace {} in {}", &[&n, &trn(k, "{} note", "{} notes")]), true).h(34.0).on_press(move |s: &mut App, _: &mut Tx| {
            if n > 0 {
                let (f, w) = (s.search.text.trim().to_string(), s.swap.as_ref().map_or(String::new(), |w| w.text.clone()));
                s.ask = Some(Ask::Sure { title: trn(n, "Replace {} match?", "Replace {} matches?"), body: trf("\"{}\" becomes \"{}\" in {}. The older text stays in each note's version history.", &[&f, &w, &trn(k, "{} note", "{} notes")]), yes: tr("Replace").into(), act: "swap-now".into() });
            }
        }));
        bar = bar.child(icon_btn(a, "close", tr("Stop replacing"), "swapx").on_press(|s: &mut App| s.swap = None));
    } else {
        bar = bar.child(button(a, "swap-open", tr("Replace"), false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| {
            s.swap = Some(TextEdit::new(""));
            tx.focus_when_shown("swap", false);
        })).child(button(a, "keep-search", if on { tr("Forget this search") } else { tr("Save this search") }, false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| s.act("star-search", tx)));
        if a.set.ai.meaning() {
            bar = bar.child(button(a, "by-meaning", tr("Search by meaning"), false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| s.act("ai-meaning", tx)));
        }
    }
    c = c.child(bar);
    c = c.child(text(match a.hits.len() {
        0 if a.pdf_hits.is_empty() => tr("Nothing found").into(),
        500 => tr("First 500 matches").into(),
        n => trn(n + a.pdf_hits.len(), "{} found", "{} found in all"),
    }).font(SMALL).color(th.faint).py(10.0));
    let word = q.split_whitespace().find(|w| !w.contains(':') && !w.starts_with('-')).unwrap_or("").trim_matches('"');
    for h in a.hits.iter().take(200) {
        let Some(n) = a.ix.notes.get(h.id as usize) else { continue };
        let p = n.path.to_string();
        let at = h.at;
        let mut x = col().grow(1.0).min_w(0.0).child(marked(a, &a.name_of(n), word, UI));
        if let Some(i) = at {
            x = x.child(marked(a, &md::plain(n.line_at(i as usize)), word, SMALL).color(th.mut_));
        }
        c = c.child(row().key(format!("sr{p}")).role("link").label(a.name_of(n)).w_full().min_h(52.0).px(10.0).gap(12.0).radius(10.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(note_icon(a, &a.icon_of(n), 20.0)).child(x).on_press(move |s: &mut App, tx: &mut Tx| {
            s.open(View::Note(p.clone()), false, tx);
            if let Some(i) = at {
                s.jump_to(&p, i as usize, tx);
            }
        }));
    }
    for (f, page, found) in &a.pdf_hits {
        let name = f.rsplit('/').next().unwrap_or(f);
        let x = col().grow(1.0).min_w(0.0).child(marked(a, name, word, UI)).child(marked(a, found, word, SMALL).color(th.mut_).truncate());
        let (f1, page) = (f.clone(), *page);
        c = c.child(row().key(format!("sp{f}:{page}")).role("link").label(if block::is_image(f) { name.to_string() } else { trf("{}, page {}", &[&name, &page]) }).w_full().min_h(52.0).px(10.0).gap(12.0).radius(10.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(th.ic(block::file_icon(f), 20.0)).child(x).child(text(if block::is_image(f) { String::new() } else { trf("Page {}", &[&page]) }).font(SMALL).color(th.faint)).on_press(move |s: &mut App, tx: &mut Tx| {
            s.open(View::File(f1.to_string()), false, tx);
            s.reader.jump(&f1, page);
        }));
    }
    c
}

fn starred(a: &App, ids: Vec<u32>) -> El {
    let found: Vec<String> = a.vs().stars.into_iter().filter_map(|s| s.strip_prefix('?').map(str::to_string)).collect();
    if found.is_empty() {
        return list(a, tr("Starred"), "", ids, vec![], tr("Star a note from its top bar to keep it here."));
    }
    let mut c = col().w_full().child(heading(a, tr("Starred"), ""));
    for s in found {
        c = c.child(saved_search(a, &s));
    }
    for i in ids {
        c = c.child(block::note_row(a, i, dir(&a.ix.notes[i as usize].path), "st"));
    }
    page("starred-page", c)
}

fn saved_search(a: &App, q: &str) -> El {
    let t = q.to_string();
    row().key(format!("ss{q}")).role("link").label(q.to_string()).w_full().h(40.0).px(10.0).gap(12.0).radius(10.0).center_y().hover_fill(a.th.sunk).cursor(Cursor::Pointer).child(a.th.ic("search", 18.0)).child(text(q.to_string()).font(UI).color(a.th.text).truncate()).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("search:{t}"), tx))
}

fn tags(a: &App) -> El {
    let th = &a.th;
    let VaultSet { tag_pins: pins, tag_looks: looks, .. } = a.vs();
    let mut v: Vec<(&Box<str>, &u32)> = a.ix.tags.iter().collect();
    v.sort_by_key(|t| (!pins.iter().any(|p| **p == **t.0), t.0.to_lowercase()));
    let mut c = col().w_full().child(heading(a, tr("Tags"), if v.is_empty() { tr("Type # and a word in any note to make a tag.") } else { "" }));
    for (t, n) in v {
        let (t1, t2) = (t.to_string(), t.to_string());
        let name = t.rsplit('/').next().unwrap_or(t).to_string();
        let icon = looks.get(&**t).map_or("tags", |i| i.as_str());
        let icon = match a.colour_of(&format!("#{t}")) {
            Some((_, fg)) if icons::ICONS.iter().any(|i| i.0 == icon) => th.icm(icon, 18.0, fg),
            _ => note_icon(a, icon, 18.0),
        };
        let pinned = pins.iter().any(|p| **p == **t);
        c = c.child(row().key(format!("tg{t}")).role("link").label(format!("#{t}")).w_full().h(40.0).pl(10.0 + t.matches('/').count() as f32 * 22.0).pr(10.0).gap(12.0).radius(10.0).center_y().hover_fill(th.sunk).cursor(Cursor::Pointer).child(icon).child(text(name).font(UI).color(th.text).grow(1.0)).child(if pinned { th.icm("pin", 14.0, th.faint) } else { el() }).child(text(n.to_string()).font(SMALL).color(th.faint)).on_press(move |s: &mut App, tx: &mut Tx| s.open(View::Tag(t1.clone()), false, tx)).on_secondary_press(move |s: &mut App, p, _| s.menu = Some(Menu { key: None, at: [p.x, p.y, 1.0, 1.0], items: vec![mi("swap-icon", tr("Change icon"), format!("icon:#{t2}")), mi("highlight", tr("Label colour"), format!("colour:#{t2}")), mi("rename", tr("Rename everywhere"), format!("tag-rename:{t2}")), mi("pin", tr("Pin or unpin"), format!("tag-pin:{t2}"))], sel: 0 })));
    }
    c
}

fn props_page(a: &App) -> El {
    let th = &a.th;
    let mut m: std::collections::BTreeMap<&str, usize> = Default::default();
    for n in &a.ix.notes {
        for (k, _) in &n.props {
            *m.entry(k).or_default() += 1;
        }
    }
    let mut c = col().w_full().child(heading(a, tr("Properties"), if m.is_empty() { tr("Add a property under any note title.") } else { tr("Change the type, rename or remove a property in every note at once.") }));
    for (k, n) in m {
        let (k1, k2, k3) = (k.to_string(), k.to_string(), k.to_string());
        c = c.child(row().w_full().h(44.0).px(10.0).gap(12.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(th.ic(prop_icon(k, None), 18.0)).child(text(k.to_string()).font(UI).color(th.text).grow(1.0)).child(text(trn(n, "{} note", "{} notes")).font(SMALL).color(th.faint)).child(icon_btn(a, "edit-value", tr("Change type"), &format!("pt{k}")).on_press(move |s: &mut App| {
            let items = [("Text", tr("Text")), ("Number", tr("Number")), ("Checkbox", tr("Checkbox")), ("List", tr("List"))].iter().map(|(x, shown)| mi("", *shown, format!("prop-type:{x}:{k3}"))).collect();
            s.menu = Some(Menu { key: Some(format!("pt{k3}")), at: [0.0; 4], items, sel: 0 });
        })).child(icon_btn(a, "rename", tr("Rename"), &format!("pr{k}")).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("prop-rename:{k1}"), tx))).child(icon_btn(a, "remove", tr("Remove"), &format!("pd{k}")).on_press(move |s: &mut App| {
            s.ask = Some(Ask::Sure { title: trf("Remove \"{}\" from every note?", &[&k2]), body: trn(n, "{} note will change. Version history keeps the old text.", "{} notes will change. Version history keeps the old text."), yes: tr("Remove").into(), act: format!("prop-drop:{k2}") });
        })));
    }
    c
}

fn loose(a: &App) -> El {
    let th = &a.th;
    let ix = &a.ix;
    let alone: Vec<u32> = (0..ix.notes.len() as u32).filter(|i| !a.is_tmpl(&ix.notes[*i as usize].path) && ix.back[*i as usize].is_empty() && !ix.notes[*i as usize].links.iter().any(|l| ix.resolve(&ix.notes[*i as usize].path, l).is_some())).collect();
    let mut used = vec![false; ix.files.len()];
    let mut broken: Vec<(u32, String)> = Vec::new();
    for (i, n) in ix.notes.iter().enumerate() {
        for l in &n.links {
            match ix.resolve(&n.path, l) {
                Some(Hit::File(f)) => used[f as usize] = true,
                Some(_) => {}
                None => broken.push((i as u32, l.target.to_string())),
            }
        }
    }
    let sect = |t: String| text(t).font(SMALL_M).color(th.mut_).pt(18.0).pb(6.0);
    let mut c = col().w_full().child(heading(a, tr("Loose ends"), tr("Broken links, notes with no links, and files no note uses.")));
    if !broken.is_empty() {
        c = c.child(sect(trf("Broken links, {}", &[&broken.len()])));
        for (i, t) in broken.iter().take(200) {
            c = c.child(note_row(a, *i, &trf("Links to \"{}\", which does not exist", &[&t]), &format!("br{t}")));
        }
    }
    c = c.child(sect(trf("Notes with no links, {}", &[&alone.len()])));
    for i in alone.iter().take(200) {
        c = c.child(note_row(a, *i, "", "al"));
    }
    let un: Vec<_> = ix.files.iter().zip(&used).filter(|x| !x.1).map(|x| x.0).collect();
    c = c.child(sect(trf("Files no note uses, {}", &[&un.len()])));
    for f in un.into_iter().take(100) {
        c = c.child(el().w_full().pb(6.0).child(block::file_row(a, f)));
    }
    c
}

fn trash(a: &App) -> El {
    let th = &a.th;
    let mut c = col().w_full().child(heading(a, tr("Trash"), if a.trash.is_empty() { tr("Nothing here. Deleted notes go to your computer's trash.") } else { tr("These notes are in your computer's trash.") }));
    for g in &a.trash {
        let id = g.id.clone();
        c = c.child(row().w_full().h(56.0).px(10.0).gap(12.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(th.ic("note", 20.0)).child(col().grow(1.0).min_w(0.0).child(text(stem(&g.name).to_string()).font(UI).color(th.text).truncate()).child(text(format!("{}{}", if dir(&g.from).is_empty() { String::new() } else { format!("{}, ", dir(&g.from)) }, ago(g.time))).font(SMALL).color(th.faint).truncate())).child(button(a, &format!("un{}", g.id.display()), tr("Put back"), false).h(32.0).on_press(move |s: &mut App| s.send(vault::Cmd::Untrash(id.clone())))));
    }
    c
}

pub fn ago(t: i64) -> String {
    let d = (vault::now() - t).max(0) / 1000;
    let one = |n: i64, one: &str, many: &str| trn(n as usize, one, many);
    match d {
        0..60 => tr("just now").into(),
        60..3600 => one(d / 60, "{} minute ago", "{} minutes ago"),
        3600..86400 => one(d / 3600, "{} hour ago", "{} hours ago"),
        86400..2592000 => one(d / 86400, "{} day ago", "{} days ago"),
        _ => jiff::Timestamp::from_millisecond(t).map_or(String::new(), |z| date(&z.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%-d %b %Y").to_string())),
    }
}

fn graph(a: &App) -> El {
    let g = &a.graph;
    let th = &a.th;
    let mut sh = rune::Shape::new();
    let near = |i: u32| g.over.is_none_or(|o| o == i || g.edges.iter().any(|e| (e.0 == o && e.1 == i) || (e.1 == o && e.0 == i)));
    for (x, y) in &g.edges {
        let hot = g.over.is_some_and(|o| o == *x || o == *y);
        let (p, q) = (g.screen(g.at[*x as usize]), g.screen(g.at[*y as usize]));
        sh = sh.line(p, q, if hot { 1.6 } else { 1.0 }, rune::LineCap::Butt, if hot { th.icon } else { th.line });
    }
    let few = g.nodes.len() <= 400;
    let near_set: Vec<bool> = (0..g.nodes.len() as u32).map(|i| if few || g.over.is_some() { near(i) } else { true }).collect();
    for (i, p) in g.at.iter().enumerate() {
        let c = th.vivid((vault::hash(dir(&g.nodes[i])) % 8) as u8);
        let (s, r) = (g.screen(*p), g.radius(i));
        sh = sh.rounded_rect_corners([s[0] - r, s[1] - r, r * 2.0, r * 2.0], [r; 4], if near_set[i] { c } else { th.strong });
    }
    let mut b = el().key("graph").w_full().grow(1.0).flex_basis(0.0).min_h(0.0).clip_rounded(0.0).child(rune::canvas(sh).absolute(0.0, 0.0).w_full().h_full());
    let mut order: Vec<usize> = (0..g.at.len()).filter(|&i| g.over == Some(i as u32) || (g.over.is_some() && near_set[i]) || (g.over.is_none() && (g.zoom > 1.3 || g.nodes.len() < 60 || g.deg[i] > 7))).collect();
    order.sort_by_key(|&i| (g.over != Some(i as u32), std::cmp::Reverse(g.deg[i])));
    order.retain(|&i| {
        let s = g.screen(g.at[i]);
        s[0] > -80.0 && s[1] > -20.0 && s[0] < g.size[0] + 80.0 && s[1] < g.size[1] + 20.0
    });
    let mut taken: Vec<[f32; 4]> = order.iter().map(|&i| {
        let (s, r) = (g.screen(g.at[i]), g.radius(i));
        [s[0] - r, s[1] - r, r * 2.0, r * 2.0]
    }).collect();
    for i in order {
        let n = a.ix.get(&g.nodes[i]).map_or(String::new(), |n| a.name_of(n));
        let (s, wide) = (g.screen(g.at[i]), (n.chars().count() as f32 * 6.6).min(160.0));
        let top = s[1] + g.radius(i) + 3.0;
        if crate::graph::claim(&mut taken, [s[0] - wide / 2.0, top, wide, 15.0]) || g.over == Some(i as u32) {
            b = b.child(row().absolute(s[0] - 80.0, top).w(160.0).justify_center().inert().child(text(n).font(SMALL).color(th.mut_).truncate()));
        }
    }
    let mut bar = row().w_full().h(44.0).px(16.0).center_y().child(text(trf("{} notes, {} links", &[&g.nodes.len(), &g.edges.len()])).font(SMALL).color(th.faint).grow(1.0));
    if let Some(n) = g.note.as_deref().and_then(|p| a.ix.get(p)) {
        let name = trf("Around {}", &[&a.name_of(n)]);
        bar = bar.child(seg(a, &[(tr("All notes"), !g.around), (&name, g.around)], |s: &mut App, i, _| {
            s.graph.around = i == 1;
            s.graph.build(&s.ix.clone());
        }, "gmode"));
    }
    let b = b.on_layout(|s: &mut App, r| s.graph.size = [r[2], r[3]]).on_pointer_move_local(|s: &mut App, p, _| {
        s.graph.over = s.graph.hit(p.x, p.y);
    })
    .on_wheel(|s: &mut App, w, _| {
        s.graph.wheel(w.x, w.y, (w.dy * 0.0025).exp());
        true
    })
    .on_drag(|s: &mut App, d, tx| graph_drag(s, d, tx));
    col().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).child(bar).child(b)
}

fn graph_drag(s: &mut App, d: &mut rune::Drag, tx: &mut Tx) {
    use rune::Phase::*;
    let last = std::mem::replace(&mut s.graph.last, [d.dx, d.dy]);
    let (dx, dy) = (d.dx - last[0], d.dy - last[1]);
    match d.phase {
        Down => {
            s.graph.last = [0.0; 2];
            s.graph.hold = s.graph.hit(d.x, d.y);
        }
        Move => match s.graph.hold {
            Some(i) => {
                let z = s.graph.zoom;
                s.graph.at[i as usize][0] += dx / z;
                s.graph.at[i as usize][1] += dy / z;
                s.graph.heat = s.graph.heat.max(0.35);
                tx.request_poll();
            }
            None => {
                s.graph.pan[0] += dx;
                s.graph.pan[1] += dy;
            }
        },
        _ => {
            if let Some(i) = s.graph.hold.take().filter(|_| (d.x - d.start_x).hypot(d.y - d.start_y) < 4.0) {
                let p = s.graph.nodes[i as usize].to_string();
                s.open(View::Note(p), false, tx);
            }
        }
    }
}

pub fn setting(a: &App, t: &str, sub: &str, e: El) -> El {
        row().w_full().min_h(58.0).py(8.0).gap(20.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], a.th.line).child(col().grow(1.0).min_w(0.0).child(text(t.to_string()).font(UI).color(a.th.text)).child(if sub.is_empty() { el() } else { text(sub.to_string()).font(SMALL).color(a.th.mut_).wrap() })).child(e)
}

pub fn switch(a: &App, key: &str, on: bool, f: fn(&mut App)) -> El {
    let th = &a.th;
    el().key(key.to_string()).role("switch").checked(on).label(key.to_string()).size(40.0, 24.0).radius(12.0).fill(if on { th.acc } else { th.strong }).cursor(Cursor::Pointer).child(el().size(18.0, 18.0).radius(9.0).fill(if on { th.onacc } else { th.raise }).absolute(if on { 19.0 } else { 3.0 }, 3.0)).on_press(move |s: &mut App, tx: &mut Tx| {
        f(s);
        s.fonts_changed(tx);
    })
}

pub const FONT_FIELDS: [&str; 4] = ["Interface", "Headings", "Notes", "Code"];

fn settings(a: &App) -> El {
    let th = &a.th;
    let s = &a.set;
    let sect = |name: &str| text(name.to_string()).font(ts(16.0, 24.0, 600.0)).color(th.text).pt(26.0).pb(4.0);
    let step = |key: &'static str, v: String, f: fn(&mut App, f32)| {
        let b = |ic: &str, d: f32| icon_btn(a, ic, if d > 0.0 { tr("More") } else { tr("Less") }, &format!("{key}{d}")).on_press(move |s: &mut App, tx: &mut Tx| {
            f(s, d);
            s.fonts_changed(tx);
        });
        row().h(36.0).radius(10.0).border(1.0, th.line).center_y().child(b("minus", -1.0)).child(text(v).font(UI).color(th.text).min_w(52.0).align(Align::Center)).child(b("add", 1.0))
    };
    let mut acc = row().gap(8.0);
    for (i, (n, _)) in ACCENTS.iter().enumerate() {
        let c = if th.dark { crate::theme::dark() } else { crate::theme::light() }.with_accent(i).acc;
        acc = acc.child(el().key(format!("acc{i}")).role("radio").checked(s.accent == i).label(tr(n).to_string()).help(tr(n).to_string()).size(28.0, 28.0).radius(14.0).center().cursor(Cursor::Pointer).border(1.5, if s.accent == i { th.text } else { th.panel }).child(el().size(20.0, 20.0).radius(10.0).fill(c)).on_press(move |s: &mut App| {
            s.set.accent = i;
            s.look();
            s.store();
        }));
    }
    let font = |i: usize, v: &str| {
        let v = v.to_string();
        row().key(format!("font{i}")).role("button").label(tr(FONT_FIELDS[i])).h(36.0).min_w(200.0).px(12.0).gap(8.0).radius(10.0).border(1.0, th.line).center_y().cursor(Cursor::Pointer).hover_fill(th.sunk).child(text(if v.is_empty() { tr("Same as interface").into() } else { v.replace(" VF", "") }).font(UI).color(th.text).grow(1.0).truncate()).child(th.icm("down", 12.0, th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| {
            s.load_fonts();
            s.ask = Some(Ask::Text { title: trf("{} font", &[&tr(FONT_FIELDS[i])]), label: tr("Search your fonts").into(), edit: TextEdit::new(""), act: format!("font:{i}") });
            tx.focus_when_shown("ask", false);
        })
    };
    let choice = |key: &str, v: String, act: &'static str| {
        row().key(key.to_string()).role("button").label(v.clone()).h(36.0).min_w(200.0).max_w(300.0).px(12.0).gap(8.0).radius(10.0).border(1.0, th.line).center_y().cursor(Cursor::Pointer).hover_fill(th.sunk).child(text(v).font(UI).color(th.text).grow(1.0).truncate()).child(th.icm("down", 12.0, th.mut_)).on_press(move |s: &mut App, tx: &mut Tx| s.act(act, tx))
    };
    let mut c = col()
        .w_full()
        .child(heading(a, tr("Settings"), ""))
        .child(sect(tr("Look")))
        .child(setting(a, tr("Language"), "", seg(a, &std::array::from_fn::<_, 5, _>(|i| (crate::lang::NAMES[i], s.language == i)), |s, i, tx| {
            s.set.language = i;
            s.fonts_changed(tx);
        }, "language")))
        .child(setting(a, tr("Theme"), "", seg(a, &[(tr("System"), s.mode == 0), (tr("Light"), s.mode == 1), (tr("Dark"), s.mode == 2)], |s, i, _| {
            s.set.mode = i as u8;
            s.look();
            s.store();
        }, "theme")))
        .child(setting(a, tr("Accent"), "", acc));
    for r in crate::skin::rows(a) {
        c = c.child(r);
    }
    c = c
        .child(sect(tr("Fonts")))
        .child(setting(a, tr("Interface"), "", font(0, &s.ui_font)))
        .child(setting(a, tr("Headings"), "", font(1, &s.head_font)))
        .child(setting(a, tr("Notes"), "", font(2, &s.note_font)))
        .child(setting(a, tr("Code"), "", font(3, &s.code_font)))
        .child(setting(a, tr("Your own font"), tr("A .ttf or .otf file"), button(a, "add-font", tr("Add a font file"), false).on_press(|s: &mut App, tx: &mut Tx| s.act("add-font", tx))))
        .child(setting(a, tr("Text size"), "", step("size", format!("{}", s.size), |s, d| s.set.size = (s.set.size + d).clamp(12.0, 28.0))))
        .child(setting(a, tr("Line height"), "", step("lead", format!("{:.2}", s.leading), |s, d| s.set.leading = (s.set.leading + d * 0.05).clamp(1.2, 2.2))))
        .child(setting(a, tr("Note width"), "", step("width", format!("{}", s.width), |s, d| s.set.width = (s.set.width + d * 40.0).clamp(480.0, 1200.0))))
        .child(sect(tr("Writing")))
        .child(setting(a, tr("Check spelling"), "", switch(a, tr("Check spelling"), s.spell, |s| s.set.spell = !s.set.spell)))
        .child(setting(a, tr("Typewriter mode"), tr("Keeps the line you are writing in the middle of the window."), switch(a, tr("Typewriter mode"), s.typewriter, |s| s.set.typewriter = !s.set.typewriter)))
        .child(setting(a, tr("Vim keys"), tr("Normal, insert and visual modes in the note editor."), switch(a, tr("Vim keys"), s.vim, |s| {
            s.set.vim = !s.set.vim;
            s.vim.rest();
        })))
        .child(setting(a, tr("Show titles in lists"), tr("Uses the title inside a note instead of its file name."), switch(a, tr("Show titles in lists"), s.titles, |s| {
            s.set.titles = !s.set.titles;
            s.tree();
        })))
        .child(setting(a, tr("Open links in a new tab"), "", switch(a, tr("Open links in a new tab"), s.new_tab, |s| s.set.new_tab = !s.set.new_tab)))
        .child(setting(a, tr("Quick capture adds to"), tr("Press Ctrl Shift Space anywhere to jot something down."), seg(a, &[(tr("Today"), !s.capture_inbox), (tr("Inbox note"), s.capture_inbox)], |s, i, _| {
            s.set.capture_inbox = i == 1;
            s.store();
        }, "capture-to")))
        .child(sect(tr("Notes and files")))
        .child(setting(a, tr("New notes go in"), "", choice("dir-new", a.place(&s.new_dir), "pick-dir:new")))
        .child(setting(a, tr("Attachments go in"), tr("Pictures and files you add to a note are copied here."), choice("dir-files", if s.attach_dir.is_empty() { tr("Top of the vault").into() } else { a.place(&s.attach_dir) }, "pick-dir:files")))
        .child(setting(a, tr("Template for new notes"), tr("A folder can have its own. Right click the folder to set it."), choice("pick-template", if s.template.is_empty() { tr("None").into() } else { stem(&s.template).to_string() }, "pick-template")))
        .child(setting(a, tr("Import notes"), tr("Notion, Evernote, Google Keep, Bear, Word files from OneNote, or a folder of Markdown, text and web pages."), row().gap(8.0).child(button(a, "impfile", tr("File"), false).on_press(|s: &mut App, tx: &mut Tx| s.act("import-file", tx))).child(button(a, "impdir", tr("Folder"), false).on_press(|s: &mut App, tx: &mut Tx| s.act("import-folder", tx)))))
        .child(sect(tr("Sync")))
        .child(setting(a, tr("Keep devices in step"), tr("Through a shared folder or your own Git repository."), choice("sync-open", [tr("Off"), tr("Shared folder"), "Git"][a.sync_config().mode as usize].into(), "sync-page")))
        .child(sect("AI"))
        .child(setting(a, tr("Help from a model"), tr("Off until you set it up."), choice("ai-open", [tr("Off"), tr("This computer"), "Anthropic", "OpenAI"][a.set.ai.provider as usize].into(), "ai-page")))
        .child(sect(tr("Internet")))
        .child(setting(a, tr("Web previews"), tr("Mike visits a link when you rest on it or make a card from it. Turn this off to stay fully offline."), switch(a, tr("Web previews"), s.web, |s| {
            s.set.web = !s.set.web;
            s.cards.clear();
        })))
        .child(setting(a, tr("Check for updates"), tr("Once a day, asks GitHub for the newest version and sends nothing about you. Mike never replaces itself; you download it."), switch(a, tr("Check for updates"), s.updates, |s| {
            s.set.updates = !s.set.updates;
            s.set.checked = 0;
            if let Some(me) = &s.me {
                me.update(App::check_update);
            }
        })))
        .child(sect(tr("Other apps")))
        .child(setting(a, tr("Local API"), a.api_error.as_deref().unwrap_or(tr("Programs on this computer that have the key can read and change your notes.")), switch(a, tr("Local API"), s.api, |s| {
            s.set.api = !s.set.api;
            s.api_sync();
        })))
        .child(setting(a, tr("Key"), tr("Give it only to programs you trust."), button(a, "apikey", tr("Copy key"), false).on_press(|s: &mut App, tx: &mut Tx| match server::key() {
            Ok(k) => {
                tx.copy(k);
                s.say(tr("Key copied"), tx);
            }
            Err(e) => s.say(e, tx),
        })))
        .child(setting(a, tr("Web clipper"), tr("Add this as a bookmark in your browser, then click it to save the page you are on. Needs links from other apps."), button(a, "bookmarklet", tr("Copy bookmark"), false).on_press(|s: &mut App, tx: &mut Tx| {
            tx.copy("javascript:location.href='mike://clip?url='+encodeURIComponent(location.href)".to_string());
            s.say(tr("Bookmark address copied"), tx);
        })))
        .child(setting(a, tr("Links from other apps"), "Makes links that start with mike:// open in this app.", button(a, "uselinks", tr("Set up"), false).on_press(|s: &mut App| s.set_up_links())))
        .child(sect(tr("Plugins")))
        .child(setting(a, tr("Plugins"), tr("Small scripts that run in a sandbox. Each one asks before it reads or changes your notes."), button(a, "plugfolder", tr("Open folder"), false).on_press(|s: &mut App, tx: &mut Tx| s.act("plugin-folder", tx))))
        .child(setting(a, tr("Permissions"), tr("Make every plugin ask again."), button(a, "plugforget", tr("Forget"), false).on_press(|s: &mut App, tx: &mut Tx| {
            s.set.grants.clear();
            s.store();
            s.say(tr("Plugins will ask again"), tx);
        })))
        .child(sect(tr("Shortcuts")));
    for (id, name, ..) in ACTIONS {
        let k = a.keys_for(id);
        let i = id.to_string();
        let wait = matches!(&a.ask, Some(Ask::Keys { id: x }) if x == id);
        c = c.child(row().w_full().h(42.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(text(tr(name).to_string()).font(UI_R).color(th.text).grow(1.0)).child(row().key(format!("key{id}")).role("button").label(trf("Change shortcut for {}", &[&name])).h(28.0).px(10.0).radius(8.0).center().border(1.0, if wait { th.strong } else { th.line }).cursor(Cursor::Pointer).hover_fill(th.sunk).child(text(if wait { tr("Press keys").into() } else if k.is_empty() { tr("Add").into() } else { pretty(&k) }).font(SMALL_M).color(if k.is_empty() { th.faint } else { th.mut_ })).on_press(move |s: &mut App| s.ask = Some(Ask::Keys { id: i.clone() }))));
    }
    c
}

pub fn pretty(k: &str) -> String {
    k.split('+').map(cap).collect::<Vec<_>>().join(" ")
}

pub fn overlay(a: &App, w: f32, h: f32, width: f32, top: f32, c: El, close: impl Fn(&mut App) + Clone + 'static) -> El {
    let th = &a.th;
    let f = close.clone();
    let width = width.min(w - 24.0);
    el().absolute(0.0, 0.0).w_full().h_full().raise().child(el().key("scrim").absolute(0.0, 0.0).w_full().h_full().fill(th.frame.alpha(0.55)).on_press(move |s: &mut App| f(s))).child(
        col().absolute((w - width) / 2.0, top).w(width).max_h(h - top - 16.0).radius(14.0).fill(th.float).border(1.0, th.strong).clip_rounded(14.0).no_focus_ring().modal(false, close).child(c),
    )
}

fn zoom_diagram(s: &mut App, by: f32) {
    if let Some(Ask::Zoom { k, .. }) = &mut s.ask {
        *k = (*k * by).clamp(0.25, 8.0);
    }
}

fn palette_top(h: f32) -> f32 {
    (h * 0.1).max(16.0)
}

fn finder(a: &App, w: f32, h: f32) -> El {
    let th = &a.th;
    let f = a.find.as_ref().unwrap();
    let hint = if f.link_for.is_some() { tr("Merge into which note?") } else if f.commands { tr("What do you want to do?") } else { tr("Find or create") };
    let head = row().w_full().h(54.0).px(18.0).gap(12.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(th.ic("find", 20.0)).child(text_input(&f.edit, ts(16.0, 24.0, 400.0)).key("finder").label(hint).single_line().placeholder(hint, th.faint).color(th.text).grow(1.0).on_edit_opt(|s: &mut App| s.find.as_mut().map(|f| &mut f.edit)).on_input_change(|s: &mut App, _| {
        let q = s.find.as_ref().map(|f| f.edit.text.clone()).unwrap_or_default();
        s.finder_query(&q);
    }).on_input_key(|s: &mut App, ev, tx| s.finder_key(ev, tx)));
    let q = f.edit.text.trim();
    let word = q.split_whitespace().next().unwrap_or("");
    let mut l = col().w_full().padding(8.0);
    let mut i = 0;
    let sect = |name: &str| row().h(28.0).px(10.0).center_y().child(text(name.to_string()).font(SMALL).color(th.faint));
    let line = |i: usize, icon: El, body: El, end: El| {
        let on = i == f.sel;
        row().key(format!("hit:{i}")).role("option").checked(on).w_full().min_h(40.0).px(10.0).py(5.0).gap(12.0).radius(10.0).center_y().cursor(Cursor::Pointer).fill(if on { th.sel } else { th.float }).child(icon).child(body.grow(1.0).min_w(0.0)).child(end).on_press(move |s: &mut App, tx: &mut Tx| s.finder_pick(i, false, tx)).on_hover(move |s: &mut App| {
            if let Some(f) = &mut s.find {
                f.sel = i;
            }
        })
    };
    let notes = [(if q.is_empty() { tr("Recent") } else { tr("Notes") }, &f.names), (tr("Inside notes"), &f.inside)];
    for (t, v) in notes {
        if !v.is_empty() {
            l = l.child(sect(t));
        }
        for x in v.iter() {
            let Some(n) = a.ix.notes.get(x.id as usize) else { continue };
            let name = marked(a, &a.name_of(n), word, UI).color(th.text);
            let body = match x.at {
                Some(at) => col().child(name).child(marked(a, &md::plain(n.line_at(at as usize)), word, SMALL).color(th.mut_)),
                None => col().child(name),
            };
            l = l.child(line(i, note_icon(a, &a.icon_of(n), 20.0), body.label(a.name_of(n)), text(dir(&n.path).to_string()).font(SMALL).color(th.faint).truncate().max_w(150.0)));
            i += 1;
        }
        if t != "Inside notes" && !f.files.is_empty() {
            l = l.child(sect(tr("Boards and databases")));
            for p in &f.files {
                l = l.child(line(i, th.ic(block::file_icon(p), 20.0), col().child(marked(a, crate::pad::title(p), word, UI).color(th.text)), text(dir(p).to_string()).font(SMALL).color(th.faint).truncate().max_w(150.0)));
                i += 1;
            }
        }
    }
    if !f.pdfs.is_empty() {
        l = l.child(sect(tr("Inside PDFs and pictures")));
    }
    for (p, page, found) in &f.pdfs {
        let name = p.rsplit('/').next().unwrap_or(p);
        l = l.child(line(i, th.ic(block::file_icon(p), 20.0), col().child(text(name.to_string()).font(UI).color(th.text).truncate()).child(marked(a, found, word, SMALL).color(th.mut_).truncate()), text(if block::is_image(p) { String::new() } else { trf("Page {}", &[&page]) }).font(SMALL).color(th.faint)));
        i += 1;
    }
    if !f.acts.is_empty() && !f.commands {
        l = l.child(sect(tr("Actions")));
    }
    for x in &f.acts {
        let (id, name, icon, _) = ACTIONS[*x];
        let k = a.keys_for(id);
        l = l.child(line(i, th.ic(icon, 20.0), col().child(marked(a, tr(name), word, UI).color(th.text)), text(pretty(&k)).font(SMALL).color(th.faint)));
        i += 1;
    }
    if !f.commands && f.link_for.is_none() && !q.is_empty() {
        l = l.child(line(i, th.ic("newnote", 20.0), col().child(text(trf("Create \"{}\"", &[&q])).font(UI).color(th.text).truncate()), text("Shift Enter").font(SMALL).color(th.faint)));
    }
    let list = el().key("results").flex_basis(0.0).grow(5.0).min_w(0.0).h_full().scroll(ScrollSpec::default()).child(l);
    let mut body = row().w_full().h((h * 0.62).min(520.0)).child(list);
    let pick = f.names.get(f.sel).or_else(|| f.inside.get(f.sel.checked_sub(f.names.len() + f.files.len())?)).and_then(|x| a.ix.notes.get(x.id as usize).map(|n| (n, x.at)));
    if w > 820.0 && !f.commands {
        let mut p = el().key("peek").flex_basis(0.0).grow(4.0).min_w(0.0).h_full().border_sides([0.0, 0.0, 0.0, 1.0], th.line).scroll(ScrollSpec::default());
        if let Some((n, at)) = pick {
            p = p.child(preview(a, n, at.map(|x| x as usize)).padding(22.0));
        }
        body = body.child(p);
    }
    overlay(a, w, h, 900.0, palette_top(h), col().w_full().child(head).child(body), |s| s.find = None)
}

fn preview(a: &App, n: &Arc<Note>, at: Option<usize>) -> El {
    let from = at.map_or(n.body, |i| n.text[..i].rfind("\n\n").map_or(n.body, |x| x + 2).max(n.body));
    let mut to = (from + 1600).min(n.text.len());
    while !n.text.is_char_boundary(to) {
        to -= 1;
    }
    let to = if to < n.text.len() { n.text[from..to].rfind("\n\n").map_or(to, |x| from + x) } else { to };
    if crate::lock::sealed(&n.text) {
        return col().w_full().gap(8.0).child(text(a.name_of(n)).font(ts(20.0, 28.0, 600.0).tracking(-0.2).family(a.fonts.head)).color(a.th.text).wrap()).child(text(tr("This note is locked.")).font(SMALL).color(a.th.mut_));
    }
    let src = Src { path: n.path.clone(), map: [(0, from)].into(), depth: 2, key: vault::hash(&n.path) };
    let n = n.clone();
    col().w_full().gap(8.0).child(text(a.name_of(&n)).font(ts(20.0, 28.0, 600.0).tracking(-0.2).family(a.fonts.head)).color(a.th.text).wrap()).child(block::blocks(a, &n.text[from..to], &src, &[]))
}

fn hover_card(a: &App) -> El {
    let Some(h) = a.hover.as_ref().filter(|h| h.shown) else { return el() };
    let th = &a.th;
    let card = |w: f32, c: El| {
        el().key("hovercard").anchored_rect(h.rect, Side::Bottom, Align::Start, 8.0).w(w).max_h(380.0).radius(14.0).fill(th.float).border(1.0, th.strong).raise().on_hover_change(|s: &mut App, on, tx| {
            if let Some(h) = &mut s.hover {
                h.inside = on;
            }
            if !on {
                let f = s.hover.as_ref().map(|h| h.from.clone()).unwrap_or_default();
                s.point(&f, None, None, tx);
            }
        }).scroll(ScrollSpec::default()).child(c)
    };
    let (k, v) = h.id.split_once(':').unwrap_or(("", &h.id));
    match k {
        "u" => {
            if !a.set.web || !v.starts_with("http") {
                return card(320.0, text(v.to_string()).font(SMALL).color(th.mut_).wrap().padding(14.0));
            }
            let Some(Some(c)) = a.cards.get(v) else { return card(320.0, row().padding(14.0).gap(10.0).center_y().child(th.ic("globe", 18.0)).child(text(crate::web::site(v)).font(UI).color(th.mut_))) };
            let mut e = col().w_full();
            if let Some(i) = c.image.as_ref().and_then(|i| a.image(i)).filter(|i| i.is_ready()) {
                e = e.child(el().w_full().h(170.0).corners([13.0, 13.0, 0.0, 0.0]).pixels_fit(i.pixels(), SurfaceFit::Fill));
            }
            let mut t = col().w_full().padding(16.0).gap(4.0).child(text(c.title.clone()).font(UI.wt(600.0)).color(th.text).wrap().max_lines(2));
            if !c.text.is_empty() {
                t = t.child(text(c.text.clone()).font(SMALL).color(th.mut_).wrap().max_lines(3));
            }
            card(340.0, e.child(t.child(row().gap(6.0).pt(4.0).center_y().child(th.ic("globe", 14.0)).child(text(c.site.clone()).font(SMALL).color(th.faint)))))
        }
        "t" => {
            let ids: Vec<u32> = (0..a.ix.notes.len() as u32).filter(|i| a.ix.notes[*i as usize].has_tag(v)).collect();
            let mut c = col().w_full().padding(8.0).child(row().h(30.0).px(10.0).gap(8.0).center_y().child(th.ic("tags", 16.0)).child(text(format!("#{v}, {}", trn(ids.len(), "{} note", "{} notes"))).font(SMALL_M).color(th.mut_)));
            for i in ids.iter().take(8) {
                c = c.child(note_row(a, *i, "", "hv"));
            }
            card(320.0, c)
        }
        "f" => {
            let t = a.docs.get(&h.from).map(|d| d.text()).unwrap_or("");
            let key = format!("[^{v}]:");
            let s = t.find(&key).map_or(tr("This footnote has no text yet"), |i| t[i + key.len()..].split("\n\n").next().unwrap_or("").trim());
            card(340.0, el().padding(16.0).child(block::line(a, s, UI_R.lh(22.0), &Src::at(h.from.clone(), 0))))
        }
        _ => {
            let (t, sub) = v.split_once('#').unwrap_or((v, ""));
            let t = if k == "m" { crate::note::unesc(t) } else { t.to_string() };
            match a.ix.find(&h.from, &t, k == "m") {
                Some(Hit::Note(i)) => {
                    let n = &a.ix.notes[i as usize];
                    let at = if sub.is_empty() { None } else { md::section(&n.text, sub).map(|r| r.start) };
                    card(440.0, preview(a, n, at).padding(20.0))
                }
                Some(Hit::File(i)) => {
                    let f = &a.ix.files[i as usize];
                    match a.image(f).filter(|_| block::is_image(f)) {
                        Some(i) => card(360.0, el().padding(8.0).child(block::image_el(a, &i, Some(344.0), "hvimg"))),
                        None => card(320.0, text(f.to_string()).font(SMALL).color(th.mut_).padding(14.0).wrap()),
                    }
                }
                None => card(300.0, row().padding(14.0).gap(10.0).center_y().child(th.ic("newnote", 18.0)).child(text(trf("Click to create \"{}\"", &[&t])).font(UI_R).color(th.mut_).wrap())),
            }
        }
    }
}

fn menu_box(a: &App) -> El {
    col().radius(14.0).fill(a.th.float).border(1.0, a.th.strong).padding(6.0).raise()
}

fn menu_row(a: &App, key: String, icon: El, title: &str, end: &str, on: bool) -> El {
    let th = &a.th;
    let mut r = row().key(key).role("menuitem").label(title.to_string()).w_full().h(34.0).px(9.0).gap(11.0).radius(9.0).center_y().cursor(Cursor::Pointer).fill(if on { th.sel } else { th.float }).child(icon).child(text(title.to_string()).font(UI_R).color(th.text).truncate().grow(1.0));
    if !end.is_empty() {
        r = r.child(text(end.to_string()).font(SMALL).color(th.faint));
    }
    r
}

pub fn suggestions(a: &App, cx: &mut Cx<App>) -> El {
    let (Some(s), Some(p)) = (&a.sug, a.note_path()) else { return el() };
    let Some(r) = cx.caret(&format!("edit:{p}")) else { return el() };
    let from = [s.spot.map_or(r[0], |x| x[0]), r[1], 1.0, r[3]];
    let m = menu_box(a).key("sug").anchored_rect(from, Side::Bottom, Align::Start, 4.0).w(if s.kind == SugKind::Slash { 260.0 } else { 340.0 });
    let mut l = col().w_full().max_h(318.0).scroll(ScrollSpec::default());
    for (i, (ic, t, _)) in s.items.iter().enumerate() {
        l = l.child(menu_row(a, format!("sug:{i}"), note_icon(a, ic, 18.0), t, "", i == s.sel).on_press(move |s: &mut App, tx: &mut Tx| s.take_sug(i, tx)));
    }
    m.child(l)
}

fn menu(a: &App, h: f32) -> El {
    let Some(m) = &a.menu else { return el() };
    let long = m.items.iter().map(|x| x.title.chars().count() + if x.keys.is_empty() { 0 } else { x.keys.chars().count() + 2 }).max().unwrap_or(0);
    let icons = m.items.iter().any(|x| !x.icon.is_empty());
    let b = menu_box(a).key("menu").role("menu").w((long as f32 * 7.6 + if icons { 70.0 } else { 52.0 }).clamp(120.0, 300.0));
    let b = match &m.key {
        Some(k) if k.starts_with("rail") => b.anchored(k.clone(), Side::Right, Align::Start, 14.0),
        Some(k) if k == PALETTE => b.anchored(k.clone(), Side::Bottom, Align::Center, 0.0),
        Some(k) => b.anchored(k.clone(), Side::Bottom, Align::Start, 6.0),
        None => {
            let tall = (m.items.len() as f32 * 34.0 + 12.0).min(638.0);
            let mut at = m.at;
            at[1] = at[1].min(h - tall - 10.0).max(8.0);
            b.anchored_rect(at, Side::Bottom, Align::Start, 2.0)
        }
    };
    let mut l = col().w_full().max_h(626.0_f32.min(h - 28.0)).scroll(ScrollSpec::default());
    for (i, x) in m.items.iter().enumerate() {
        let act = x.act.clone();
        l = l.child(menu_row(a, format!("menu:{i}"), if !icons { el() } else if x.icon.is_empty() { el().size(18.0, 18.0) } else { note_icon(a, &x.icon, 18.0) }, &x.title, &x.keys, i == m.sel).on_press(move |s: &mut App, tx: &mut Tx| {
            s.menu = None;
            s.act(&act, tx);
        }).on_hover(move |s: &mut App| {
            if let Some(m) = &mut s.menu {
                m.sel = i;
            }
        }));
    }
    el().absolute(0.0, 0.0).w_full().h_full().raise().child(el().key("menuscrim").absolute(0.0, 0.0).w_full().h_full().on_press(|s: &mut App| s.menu = None)).child(b.child(l))
}

fn swatches(a: &App, clear: &str, now: Option<&str>, f: impl Fn(&mut App, Option<&'static str>, &mut Tx) + Clone + 'static) -> El {
    let mut g = row().w_full().gap(8.0).flex_wrap();
    for c in crate::theme::LABELS {
        let (bg, fg) = a.th.label(c);
        let on = now == Some(c);
        let f = f.clone();
        g = g.child(el().key(format!("col-{c}")).role("button").label(tr(&cap(c)).to_string()).help(tr(&cap(c)).to_string()).checked(on).size(40.0, 40.0).radius(12.0).center().fill(bg).border(1.0, if on { fg } else { bg }).cursor(Cursor::Pointer).child(el().size(14.0, 14.0).radius(7.0).fill(fg)).on_press(move |s: &mut App, tx: &mut Tx| f(s, Some(c), tx)));
    }
    let none = button(a, "nocolour", clear, false).on_press(move |s: &mut App, tx: &mut Tx| f(s, None, tx));
    col().w_full().gap(14.0).child(g).child(row().w_full().child(spacer()).child(none))
}

fn toast(a: &App) -> El {
    let Some((t, act)) = &a.toast else { return el() };
    let th = &a.th;
    let mut r = row().key("toast").role("status").label(t.clone()).max_w(560.0).min_h(44.0).pl(16.0).pr(8.0).py(7.0).gap(12.0).radius(12.0).center_y().fill(th.float).border(1.0, th.strong).child(text(t.clone()).font(UI_R).color(th.text).wrap().shrink());
    let go = |key: &str, label: &str, id: String| {
        button(a, key, label, false).h(30.0).on_press(move |s: &mut App, tx: &mut Tx| {
            s.toast = None;
            s.act(&id, tx);
        })
    };
    if act == "release-notes" {
        r = r.child(go("toast-go", tr("What is new"), act.clone())).child(go("toast-get", tr("Download"), "release-open".into()));
    } else if !act.is_empty() {
        r = r.child(go("toast-go", tr("Open"), act.clone()));
    }
    r = r.child(icon_btn(a, "close", tr("Dismiss"), "toastx").on_press(|s: &mut App| s.toast = None));
    row().left_frac(0.0).right_frac(0.0).bottom_frac(0.03).justify_center().raise().child(r)
}

fn changes(a: &App, old: &str, new: &str) -> El {
    let th = &a.th;
    let mut c = col().w_full().gap(1.0);
    let v = crate::merge::lines(old, new);
    if v.iter().all(|x| x.0 == ' ') {
        return c.child(text(tr("This version is the same as the note now.")).font(UI_R).color(th.mut_));
    }
    let near = |i: usize| v[i.saturating_sub(2)..(i + 3).min(v.len())].iter().any(|x| x.0 != ' ');
    let mut gap = false;
    for (i, (k, l)) in v.iter().enumerate() {
        if !near(i) {
            if !std::mem::replace(&mut gap, true) {
                c = c.child(el().w_full().h(1.0).my(8.0).fill(th.line));
            }
            continue;
        }
        gap = false;
        let (bg, fg) = match k {
            '+' => th.label("green"),
            '-' => th.label("red"),
            _ => (th.float, th.mut_),
        };
        c = c.child(row().w_full().px(10.0).py(3.0).gap(10.0).radius(6.0).fill(bg).child(text(k.to_string()).font(UI_R).color(fg).w(10.0)).child(text(if l.is_empty() { " ".to_string() } else { l.to_string() }).font(UI_R).color(fg).wrap().grow(1.0).min_w(0.0)));
    }
    c
}

fn ask(a: &App, w: f32, h: f32) -> El {
    let th = &a.th;
    let title = |name: &str| text(name.to_string()).font(ts(17.0, 24.0, 600.0)).color(th.text);
    let foot = |yes: &str| row().w_full().justify_end().gap(8.0).pt(6.0).child(button(a, "no", tr("Cancel"), false).on_press(|s: &mut App| s.ask = None)).child(button(a, "yes", yes, true).on_press(|s: &mut App, tx: &mut Tx| s.answer(tx)));
    let input = |e: &TextEdit, hint: &str| row().w_full().h(40.0).px(12.0).radius(10.0).fill(th.sunk).border(1.0, th.line).center_y().child(field(a, e, "ask", hint).grow(1.0).on_edit_opt(|s: &mut App| match &mut s.ask {
        Some(Ask::Text { edit, .. } | Ask::Move { edit, .. } | Ask::Icon { edit, .. } | Ask::Relate { edit, .. }) => Some(edit),
        _ => None,
    }).on_submit(|s: &mut App, tx: &mut Tx| s.answer(tx)));
    let pad = |c: El| c.w_full().padding(20.0).gap(14.0);
    let top = (h * 0.16).max(16.0);
    let close = |s: &mut App| s.ask = None;
    match a.ask.as_ref().unwrap() {
        Ask::Keys { .. } => el(),
        Ask::Missed(list) => overlay(a, w, h, 440.0, top, pad(col()).child(title(tr("Missed reminders"))).child(crate::remind::missed(a, list)).child(row().w_full().justify_end().child(button(a, "no", tr("Close"), false).on_press(|s: &mut App| s.ask = None))), close),
        Ask::Password { change, one, two, wrong, .. } => overlay(a, w, h, 440.0, top, pad(col()).child(title(if *change { tr("Change password") } else { tr("Lock with a password") })).child(crate::lock::form(a, *change, one, two, wrong)).child(foot(if *change { tr("Change password") } else { tr("Lock note") })), close),
        Ask::Rules => {
            let mut l = col().w_full();
            if let Some(m) = crate::grid::def_of(a) {
                for (i, r) in crate::rules::list(&m.def).iter().enumerate() {
                    let remove = icon_btn(a, "remove", tr("Remove rule"), &format!("rule{i}")).on_press(move |s: &mut App, tx: &mut Tx| crate::rules::remove(s, tx, &i.to_string()));
                    l = l.child(row().w_full().min_h(44.0).py(6.0).gap(10.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(text(crate::rules::say(&m.def, r)).font(UI_R).color(th.text).wrap().grow(1.0).min_w(0.0)).child(remove));
                }
                if crate::rules::list(&m.def).is_empty() {
                    l = l.child(text(tr("A rule fills in a property when another one changes.")).font(UI_R).color(th.mut_).wrap());
                }
            }
            let new = button(a, "ruleadd", tr("Add rule"), false).on_press(|s: &mut App, tx: &mut Tx| crate::grid::act(s, "rwhen", tx));
            let foot = row().w_full().pt(6.0).child(new).child(spacer()).child(button(a, "yes", tr("Done"), true).on_press(|s: &mut App| s.ask = None));
            overlay(a, w, h, 460.0, top, pad(col()).child(title(tr("Rules"))).child(l).child(foot), close)
        }
        Ask::Relate { path, key, from, edit } => {
            let mut l = col().w_full().gap(2.0);
            for (to, on) in crate::rel::found(a, path, key, from, &edit.text) {
                let Some(n) = a.ix.get(&to) else { continue };
                let (p, k) = (path.clone(), key.clone());
                let row = menu_row(a, format!("rel:{to}"), note_icon(a, &a.icon_of(n), 18.0), &a.name_of(n), "", false).hover_fill(th.sel).checked(on);
                l = l.child(if on { row.child(th.ic("tick", 16.0)) } else { row }.on_press(move |s: &mut App, tx: &mut Tx| crate::rel::toggle(s, &p, &k, &to, tx)));
            }
            let done = row().w_full().justify_end().child(button(a, "yes", tr("Done"), true).on_press(|s: &mut App| s.ask = None));
            overlay(a, w, h, 460.0, top, pad(col()).child(title(&crate::app::cap(key))).child(input(edit, tr("Search notes"))).child(el().key("rellist").w_full().max_h(320.0).scroll(ScrollSpec::default()).child(l)).child(done), close)
        }
        Ask::Text { title: t, label, edit, act } if act.starts_with("font:") => {
            let i: usize = act[5..].parse().unwrap_or(0);
            let mut l = col().w_full();
            let pick = |name: &str, shown: String, st: rune::TextStyle| {
                let n = name.to_string();
                row().key(format!("f:{name}")).role("option").label(shown.clone()).w_full().h(44.0).px(12.0).radius(10.0).center_y().gap(12.0).hover_fill(th.sel).cursor(Cursor::Pointer).child(text(shown).font(st).color(th.text).truncate().grow(1.0)).children(crate::app::BUILT_IN.contains(&name).then(|| text(tr("Built in")).font(SMALL).color(th.faint))).on_press(move |s: &mut App, tx: &mut Tx| s.pick_font(i, &n, tx))
            };
            if i == 1 || i == 2 {
                l = l.child(pick("", tr("Same as interface").into(), UI));
            }
            for f in a.font_list.iter().filter(|f| crate::find::has(f, &edit.text)).take(80) {
                l = l.child(pick(f, f.replace(" VF", ""), ts(17.0, 24.0, 400.0).family(rune::tok::Family::intern(f))));
            }
            overlay(a, w, h, 460.0, top, pad(col()).child(title(t)).child(input(edit, label)).child(el().key("fontlist").w_full().h(360.0).scroll(ScrollSpec::default()).child(l)), close)
        }
        Ask::Text { title: t, label, edit, .. } => overlay(a, w, h, 440.0, top, pad(col()).child(title(t)).child(input(edit, label)).child(foot(tr("Done"))), close),
        Ask::Sure { title: t, body, yes, .. } => overlay(a, w, h, 440.0, top, pad(col()).child(title(t)).child(text(body.clone()).font(UI_R).color(th.mut_).wrap()).child(foot(yes)), close),
        Ask::Move { from, edit } => {
            let mut l = col().w_full();
            for d in a.dirs_like(&edit.text) {
                let (f, to) = (from.clone(), join(&d, from.rsplit('/').next().unwrap_or(from)));
                l = l.child(menu_row(a, format!("mv:{d}"), note_icon(a, &if d.is_empty() { "inbox".into() } else { a.dir_icon(&d) }, 18.0), if d.is_empty() { tr("Inbox") } else { &d }, "", false).hover_fill(th.sel).on_press(move |s: &mut App| {
                    s.ask = None;
                    s.move_to(&f, &to);
                }));
            }
            overlay(a, w, h, 460.0, top, pad(col()).child(title(&trf("Move \"{}\"", &[&stem(from)]))).child(input(edit, tr("Folder"))).child(el().key("dirs").w_full().max_h(320.0).scroll(ScrollSpec::default()).child(l)), close)
        }
        Ask::Icon { path, edit } => {
            let mut g = row().w_full().flex_wrap().gap(6.0);
            let q = &edit.text;
            let is_dir = !vault::is_note(path) && !path.starts_with('#');
            for (i, n) in a.pics().into_iter().enumerate().filter(|(_, n)| crate::find::has(n, q)) {
                let p = path.clone();
                g = g.child(el().key(format!("pic{i}")).role("button").label(stem(&n).to_string()).help(stem(&n).to_string()).size(48.0, 48.0).radius(12.0).center().hover_fill(th.sel).cursor(Cursor::Pointer).child(note_icon(a, &n, 26.0)).on_press(move |s: &mut App, tx: &mut Tx| {
                    s.ask = None;
                    s.set_icon(&p, Some(&n), tx);
                }));
            }
            for (n, ..) in icons::ICONS.iter().filter(|i| i.0.starts_with("p-") || (is_dir && i.0.starts_with("f-")) || matches!(i.0, "note" | "people" | "person" | "date" | "chart" | "code" | "image" | "audio" | "video" | "globe" | "table" | "board" | "star" | "tasks" | "callout" | "heading")).filter(|i| crate::find::has(i.0, q)) {
                let (p, v) = (path.clone(), n.to_string());
                g = g.child(el().key(format!("ic{n}")).role("button").label(n.trim_start_matches("p-").trim_start_matches("f-").to_string()).help(cap(n.trim_start_matches("p-").trim_start_matches("f-"))).size(48.0, 48.0).radius(12.0).center().hover_fill(th.sel).cursor(Cursor::Pointer).child(th.ic(n, 26.0)).on_press(move |s: &mut App, tx: &mut Tx| {
                    s.ask = None;
                    s.set_icon(&p, Some(&v), tx);
                }));
            }
            let (p, p2) = (path.clone(), path.clone());
            let e = q.trim().to_string();
            let p3 = path.clone();
            let mut f = row().w_full().gap(8.0).child(button(a, "upload", tr("Upload a picture"), false).on_press(move |s: &mut App, tx: &mut Tx| s.upload_icon(p3.to_string(), tx))).child(spacer());
            if !e.is_empty() && !e.is_ascii() {
                f = f.child(button(a, "emoji", &trf("Use {}", &[&e]), true).on_press(move |s: &mut App, tx: &mut Tx| {
                    s.ask = None;
                    s.set_icon(&p, Some(&e), tx);
                }));
            }
            f = f.child(button(a, "noicon", tr("Remove icon"), false).on_press(move |s: &mut App, tx: &mut Tx| {
                s.ask = None;
                s.set_icon(&p2, None, tx);
            }));
            overlay(a, w, h, 480.0, top, pad(col()).child(title(tr("Icon"))).child(input(edit, tr("Search, or paste an emoji"))).child(g).child(f), close)
        }
        Ask::Versions { path, list, sel, text: t } => {
            let mut l = col().w(210.0).h_full().padding(8.0).gap(2.0).border_sides([0.0, 1.0, 0.0, 0.0], th.line).key("vers").scroll(ScrollSpec::default());
            for (i, v) in list.iter().enumerate() {
                l = l.child(menu_row(a, format!("v{i}"), th.ic("history", 16.0), &ago(v.time), "", i == *sel).on_press(move |s: &mut App| {
                    if let Some(Ask::Versions { list, sel, text, .. }) = &mut s.ask {
                        *sel = i;
                        *text = std::fs::read_to_string(&list[i].file).unwrap_or_default();
                    }
                }));
            }
            let src = Src { path: path.clone(), map: [(0, 0)].into(), depth: 1, key: *sel as u64 };
            let body = &t[md::front(t)..];
            let now = a.docs.get(path).map(|d| d.edit.text.clone()).or_else(|| a.ix.get(path).map(|n| n.text.to_string())).unwrap_or_default();
            let inner = if a.diff { changes(a, t, &now) } else { block::blocks(a, body, &src, &[]) };
            let r = el().key("vtext").grow(1.0).min_w(0.0).h_full().scroll(ScrollSpec::default()).child(inner.padding(24.0));
            let how = seg(a, &[(tr("Text"), !a.diff), (tr("Changes since"), a.diff)], |s: &mut App, i, _| s.diff = i == 1, "vdiff");
            overlay(a, w, h, 900.0, (h * 0.08).max(16.0), col().w_full().child(row().w_full().h(58.0).px(18.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(title(&trf("Older versions of \"{}\"", &[&stem(path)])).truncate().grow(1.0)).child(how).child(el().w(8.0)).child(button(a, "restore", tr("Restore this version"), true).on_press(|s: &mut App, tx: &mut Tx| s.act("restore", tx)))).child(row().w_full().h((h * 0.66).min(560.0)).child(l).child(r)), close)
        }
        Ask::Face { path } => {
            let now = a.ix.get(path).map(|n| crate::face::of(n)).unwrap_or_default();
            let set = |p: &Arc<str>, k: &'static str, v: Option<Val>| {
                let p = p.clone();
                move |s: &mut App, tx: &mut Tx| s.set_prop(&p, k, v.clone(), tx)
            };
            let mut fonts = row().w_full().gap(8.0).flex_wrap().child(button(a, "font-default", tr("Default"), now.family.is_none()).on_press(set(path, "font", None)));
            for name in crate::app::BUILT_IN {
                fonts = fonts.child(button(a, &format!("font-{name}"), name, now.family == Some(rune::tok::Family::intern(name))).on_press(set(path, "font", Some(Val::Text(name.into())))));
            }
            let choose = |key: &'static str, all: &'static [(&'static str, Option<f32>)], now: Option<f32>| {
                let p = path.clone();
                let items: Vec<(&str, bool)> = all.iter().map(|x| (tr(x.0), x.1 == now)).collect();
                seg(a, &items, move |s, i, tx| s.set_prop(&p, key, all[i].1.map(|v| Val::parse(&v.to_string())), tx), key)
            };
            let label = |t: &str| text(t.to_string()).font(SMALL_M).color(th.mut_);
            overlay(a, w, h, 520.0, top, pad(col()).child(title(tr("This note"))).child(label(tr("Font"))).child(fonts).child(label(tr("Size"))).child(row().child(choose("size", &crate::face::SIZES, now.size))).child(label(tr("Width"))).child(row().child(choose("width", &crate::face::WIDTHS, now.width))), close)
        }
        Ask::Colour { key } => {
            let now = a.set.vaults.get(&a.vkey()).and_then(|v| v.colours.get(key)).cloned();
            let k = key.clone();
            let body = swatches(a, tr("No colour"), now.as_deref(), move |s, c, tx| s.set_colour(&k, c, tx));
            overlay(a, w, h, 420.0, top, pad(col()).child(title(&trf("Colour of \"{}\"", &[&key]))).child(body), close)
        }
        Ask::Tint { back } => {
            let back = *back;
            let body = swatches(a, tr("None"), None, move |s, c, tx| s.tint(back, c, tx));
            overlay(a, w, h, 420.0, top, pad(col()).child(title(if back { tr("Background colour") } else { tr("Text colour") })).child(body), close)
        }
        Ask::Zoom { src, k, pan, .. } => {
            let (s, s2, s3) = (src.clone(), src.clone(), src.clone());
            let (width, height) = ((w - 80.0).min(w - 24.0), h - 150.0);
            let shown = block::drawing(a, src).map_or_else(
                || text(tr("This diagram cannot be shown")).font(UI_R),
                |(d, [dw, dh])| {
                    let fit = ((width - 60.0) / dw).min((height - 60.0) / dh);
                    el().absolute((width - dw) / 2.0 + pan[0], (height - dh) / 2.0 + pan[1]).size(dw, dh).child(d).scale(fit * k)
                },
            );
            let view = el().key("zoomed").w_full().h(height).clip_rounded(0.0).cursor(Cursor::Grab).child(shown).on_wheel(|s: &mut App, w, _| {
                zoom_diagram(s, (w.dy * 0.0025).exp());
                true
            }).on_drag(|s: &mut App, d, _| {
                if let Some(Ask::Zoom { pan, last, .. }) = &mut s.ask {
                    *pan = [pan[0] + d.dx - last[0], pan[1] + d.dy - last[1]];
                    *last = if d.phase == rune::Phase::Up { [0.0; 2] } else { [d.dx, d.dy] };
                }
            });
            let step = |icon: &str, label: &str, by: f32| icon_btn(a, icon, label, label).on_press(move |s: &mut App| zoom_diagram(s, by));
            overlay(a, w, h, width, 32.0, col().w_full().child(row().w_full().h(54.0).px(14.0).gap(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], th.line).child(th.ic("diagram", 18.0)).child(text(tr("Diagram")).font(UI).color(th.text).grow(1.0)).child(step("minus", tr("Zoom out"), 0.8)).child(row().w(44.0).justify_center().child(text(format!("{:.0}%", k * 100.0)).font(SMALL).color(th.mut_))).child(step("add", tr("Zoom in"), 1.25)).child(button(a, "copypic", tr("Copy as picture"), false).h(32.0).on_press(move |s: &mut App, tx: &mut Tx| s.copy_picture(&s3, tx))).child(button(a, "savesvg", tr("Save as SVG"), false).h(32.0).on_press(move |s: &mut App, tx: &mut Tx| s.save_svg(&s2, tx))).child(block::copy_btn(a, 99, s)).child(icon_btn(a, "close", tr("Close"), "zx").on_press(|s: &mut App| s.ask = None))).child(view), close)
        }
    }
}
