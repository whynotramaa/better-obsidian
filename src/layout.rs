use rune::{Cx, El, SharedWindowSpec, TextEdit, Tx, col};
use serde::{Deserialize, Serialize};

use crate::lang::{tr, trf};
use crate::app::{App, Ask, Menu, SavedTab, Tab, View, mi};
use crate::note::stem;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub name: String,
    pub tabs: Vec<SavedTab>,
    pub cur: usize,
    pub side: Option<View>,
    pub peek: bool,
    pub sidebar: bool,
}

const POPPED: &str = "tab:";

pub fn popped(tx: &Tx) -> bool {
    tx.window_key().is_some_and(|k| k.starts_with(POPPED))
}

impl App {
    fn keep_layout(&mut self, name: &str, tx: &mut Tx) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let l = Layout { name: name.clone(), tabs: self.tabs.iter().map(|t| SavedTab { view: t.view.clone(), pin: t.pin }).collect(), cur: self.cur, side: self.side.clone(), peek: self.peek, sidebar: self.sidebar };
        let all = &mut self.vs_mut().layouts;
        all.retain(|x| x.name != name);
        all.push(l);
        self.store();
        self.say(trf("Layout \"{}\" saved", &[&name]), tx);
    }

    fn use_layout(&mut self, name: &str, tx: &mut Tx) {
        let Some(l) = self.vs().layouts.into_iter().find(|x| x.name == name) else { return };
        self.settle();
        self.tabs = l.tabs.into_iter().map(|t| Tab { view: t.view, back: vec![], fwd: vec![], pin: t.pin }).collect();
        if self.tabs.is_empty() {
            self.tabs.push(Tab { view: View::Home, back: vec![], fwd: vec![], pin: false });
        }
        self.cur = l.cur.min(self.tabs.len() - 1);
        (self.side, self.peek, self.sidebar) = (l.side, l.peek, l.sidebar);
        self.shown(tx);
        self.store();
    }

    fn pop_out(&mut self, i: usize, tx: &mut Tx) {
        let Some(View::Note(p)) = self.tabs.get(i).map(|t| t.view.clone()) else { return self.say(tr("Only a note can move to its own window"), tx) };
        if !self.ensure(&p) {
            return self.say(tr("Unlock the note first"), tx);
        }
        self.settle();
        if !self.popped.contains(&p) {
            self.popped.push(p.clone());
        }
        let key = format!("{POPPED}{p}");
        tx.open_shared_window(SharedWindowSpec::new(key.clone(), stem(&p), (760.0, 640.0), window).min_size((380.0, 320.0)));
        tx.focus_window(key);
        self.tabs[i].pin = false;
        self.close_tab(i, tx);
    }

    pub fn peek(&mut self, note: &str, tx: &mut Tx) {
        self.side = Some(View::Note(note.into()));
        self.peek = true;
        self.shown(tx);
    }
}

fn window(a: &App, cx: &mut Cx<App>) -> El {
    let th = &a.th;
    let path = cx.window_key().and_then(|k| k.strip_prefix(POPPED)).unwrap_or_default().to_string();
    let page = crate::ui::note_page(a, cx, &path);
    col().key(format!("popped:{path}")).w_full().h_full().fill(th.panel).child(page).child(crate::ui::suggestions(a, cx))
}

pub fn act(a: &mut App, id: &str, arg: &str, tx: &mut Tx) {
    match id {
        "layout-save" if arg.is_empty() => {
            a.ask = Some(Ask::Text { title: tr("Save this window layout").into(), label: tr("Layout name").into(), edit: TextEdit::new(""), act: "layout-name:".into() });
            tx.focus_when_shown("ask", false);
        }
        "layout-save" => a.keep_layout(arg, tx),
        "layout-menu" => {
            let saved = a.vs().layouts;
            let mut items = vec![mi("add", tr("Save this layout"), "layout-save")];
            items.extend(saved.iter().map(|l| mi("window", &l.name, format!("layout-use:{}", l.name))));
            items.extend(saved.iter().map(|l| mi("remove", &trf("Forget {}", &[&l.name]), format!("layout-drop:{}", l.name))));
            let size = a.mouse;
            a.menu = Some(Menu { key: None, at: [size[0], size[1], 1.0, 1.0], items, sel: 0 });
        }
        "layout-use" => a.use_layout(arg, tx),
        "layout-drop" => {
            a.vs_mut().layouts.retain(|l| l.name != arg);
            a.store();
        }
        "pop-out" => a.pop_out(arg.parse().unwrap_or(a.cur), tx),
        _ => {}
    }
}
