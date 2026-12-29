use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use rune::tok::Family;
use rune::{AppHandle, ClipboardContent, FileDialogOptions, Image, ImageCache, Key, KeyEvent, Mark, MarkRange, TextEdit, Tx};
use serde::{Deserialize, Serialize};

use crate::lang::{date, tr, trf, trn};
use crate::vim;
use crate::{api, import, plugin, server};
use crate::face::Face;
use crate::editor::{self, Fonts, Look, Sheet};
use crate::find::{self, Found};
use crate::lock::{self, Secret};
use crate::md::{self, Kind, R};
use crate::note::{self, Hit, Index, Note, Val, dir, join, stem};
use crate::theme::{self, Theme};
use crate::vault::{self, Cmd, Event, Gone, Version};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    pub damaged: bool,
    pub mode: u8,
    pub accent: usize,
    pub ui_font: String,
    pub head_font: String,
    pub note_font: String,
    pub code_font: String,
    pub size: f32,
    pub leading: f32,
    pub width: f32,
    pub recents: Vec<PathBuf>,
    pub keys: HashMap<String, String>,
    pub new_tab: bool,
    pub web: bool,
    pub spell: bool,
    pub typewriter: bool,
    pub vim: bool,
    pub api: bool,
    pub grants: plugin::Grants,
    pub titles: bool,
    pub sort: String,
    pub slim: bool,
    pub new_dir: String,
    pub attach_dir: String,
    pub template: String,
    pub capture_inbox: bool,
    pub language: usize,
    pub theme: String,
    pub snippets: bool,
    pub updates: bool,
    pub checked: i64,
    pub ai: crate::ai::Config,
    pub vaults: HashMap<String, VaultSet>,
    pub win: Option<[f32; 2]>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultSet {
    pub tabs: Vec<SavedTab>,
    pub cur: usize,
    pub stars: Vec<String>,
    pub open: Vec<String>,
    pub spots: HashMap<String, (f32, usize)>,
    pub recent: Vec<String>,
    pub tag_pins: Vec<String>,
    pub tag_looks: HashMap<String, String>,
    pub colours: HashMap<String, String>,
    pub dir_looks: HashMap<String, String>,
    pub dir_tmpl: HashMap<String, String>,
    pub told: Vec<String>,
    pub sync: crate::sync::Config,
    pub layouts: Vec<crate::layout::Layout>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedTab {
    pub view: View,
    pub pin: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            damaged: false,
            mode: 0,
            accent: 0,
            ui_font: "Matter VF".into(),
            head_font: String::new(),
            note_font: String::new(),
            code_font: "Geist Mono".into(),
            size: 17.0,
            leading: 28.0 / 17.0,
            width: 700.0,
            recents: Vec::new(),
            keys: HashMap::new(),
            new_tab: false,
            web: true,
            spell: true,
            typewriter: false,
            vim: false,
            api: false,
            grants: Default::default(),
            titles: true,
            sort: "name".into(),
            slim: false,
            new_dir: String::new(),
            attach_dir: "Attachments".into(),
            template: String::new(),
            capture_inbox: false,
            language: 0,
            theme: String::new(),
            snippets: true,
            updates: false,
            checked: 0,
            ai: Default::default(),
            vaults: HashMap::new(),
            win: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Home,
    Note(String),
    File(String),
    Inbox,
    Tasks,
    Calendar,
    Cards,
    Graph,
    Starred,
    Tag(String),
    Tags,
    Search(String),
    Props,
    Loose,
    Trash,
    Settings,
    Sync,
    Ai,
}

pub struct Tab {
    pub view: View,
    pub back: Vec<View>,
    pub fwd: Vec<View>,
    pub pin: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Write,
    Read,
    Source,
}

pub struct Doc {
    pub path: Arc<str>,
    pub edit: TextEdit,
    pub title: TextEdit,
    pub saved: Arc<str>,
    pub dirty: bool,
    pub saving: bool,
    pub mode: Mode,
    pub sheet: Rc<Sheet>,
    pub folded: Vec<usize>,
    pub finds: Vec<R>,
    pub head: Option<(usize, String)>,
    pub focused: bool,
    pub placed: bool,
    pub only: Option<usize>,
    pub lock: bool,
    pub secret: Option<Arc<Secret>>,
}

impl Doc {
    pub fn text(&self) -> &str {
        &self.edit.text
    }

    pub fn body(&self) -> usize {
        if self.mode == Mode::Source { 0 } else { md::front(&self.edit.text) }
    }
}

pub struct Finder {
    pub edit: TextEdit,
    pub names: Vec<Found>,
    pub files: Vec<Arc<str>>,
    pub inside: Vec<Found>,
    pub pdfs: Vec<(Arc<str>, usize, String)>,
    pub acts: Vec<usize>,
    pub sel: usize,
    pub commands: bool,
    pub link_for: Option<Arc<str>>,
    pub seq: u64,
}

#[derive(Clone, PartialEq)]
pub enum SugKind {
    Link,
    Tag,
    Slash,
    Mention,
}

pub struct Sug {
    pub kind: SugKind,
    pub at: R,
    pub spot: Option<[f32; 4]>,
    pub items: Vec<(String, String, String)>,
    pub sel: usize,
}

pub struct Menu {
    pub key: Option<String>,
    pub at: [f32; 4],
    pub items: Vec<MenuItem>,
    pub sel: usize,
}

#[derive(Clone)]
pub struct MenuItem {
    pub icon: Cow<'static, str>,
    pub title: String,
    pub keys: String,
    pub act: String,
}

pub fn mi(icon: impl Into<Cow<'static, str>>, title: &str, act: impl Into<String>) -> MenuItem {
    MenuItem { icon: icon.into(), title: title.into(), keys: String::new(), act: act.into() }
}

pub enum Ask {
    Text { title: String, label: String, edit: TextEdit, act: String },
    Sure { title: String, body: String, yes: String, act: String },
    Versions { path: Arc<str>, list: Vec<Version>, sel: usize, text: String },
    Colour { key: String },
    Tint { back: bool },
    Face { path: Arc<str> },
    Zoom { src: String, k: f32, pan: [f32; 2], last: [f32; 2] },
    Icon { path: Arc<str>, edit: TextEdit },
    Move { from: String, edit: TextEdit },
    Keys { id: String },
    Missed(Vec<(String, String, String)>),
    Password { path: String, change: bool, one: TextEdit, two: TextEdit, wrong: &'static str },
    Relate { path: Arc<str>, key: String, from: String, edit: TextEdit },
    Rules,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub title: String,
    pub text: String,
    pub image: Option<String>,
    pub site: String,
}

pub struct Hover {
    pub id: String,
    pub from: Arc<str>,
    pub rect: [f32; 4],
    pub shown: bool,
    pub inside: bool,
}

pub struct Cell {
    pub path: Arc<str>,
    pub at: R,
    pub edit: TextEdit,
}

#[derive(Clone)]
pub struct Row {
    pub path: Arc<str>,
    pub depth: u16,
    pub dir: bool,
    pub count: u32,
    pub note: Option<u32>,
}

pub struct FindBar {
    pub edit: TextEdit,
    pub with: TextEdit,
    pub cur: usize,
    pub open: bool,
}

type Later = Box<dyn FnOnce(&mut App, &mut Tx)>;

pub struct App {
    pub release: Option<crate::update::Release>,
    pub timers: Vec<(f64, bool, Later)>,
    pub me: Option<AppHandle<App>>,
    pub tx: Sender<Cmd>,
    pub root: Option<PathBuf>,
    pub ix: Arc<Index>,
    pub set: Settings,
    pub dark_sys: bool,
    pub th: Theme,
    pub fonts: Fonts,
    pub docs: HashMap<Arc<str>, Doc>,
    pub tabs: Vec<Tab>,
    pub cur: usize,
    pub side: Option<View>,
    pub open_dirs: HashSet<String>,
    pub rows: Vec<Row>,
    pub auto_icons: HashMap<Arc<str>, &'static str>,
    pub dir_icons: HashMap<Arc<str>, &'static str>,
    pub sidebar: bool,
    pub drawer: bool,
    pub resize: Option<(u64, f32, f32)>,
    pub tops: HashMap<usize, f32>,
    pub inline: Option<(Arc<str>, usize, String, TextEdit)>,
    pub grab: Option<(usize, usize, i32)>,
    pub face: std::cell::Cell<Face>,
    pub added_fonts: Vec<String>,
    pub cover_width: Rc<std::cell::Cell<f32>>,
    pub narrow: std::cell::Cell<bool>,
    pub tall: std::cell::Cell<f32>,
    pub focus_mode: bool,
    pub panel: Option<&'static str>,
    pub find: Option<Finder>,
    pub bar: Option<FindBar>,
    pub sug: Option<Sug>,
    pub menu: Option<Menu>,
    pub ask: Option<Ask>,
    pub hover: Option<Hover>,
    pub cards: HashMap<String, Option<Card>>,
    pub cell: Option<Cell>,
    pub toast: Option<(String, String)>,
    pub copied: Option<u64>,
    pub trash: Vec<Gone>,
    pub images: Option<ImageCache>,
    pub pad: Option<crate::pad::Pad>,
    pub pads: std::cell::RefCell<HashMap<String, (u64, Option<Rc<serde_json::Value>>)>>,
    pub big: std::cell::Cell<f32>,
    pub slides: Option<(Arc<str>, usize)>,
    pub deck: Vec<crate::more::Card>,
    pub flip: bool,
    pub db_text: std::cell::RefCell<HashMap<String, String>>,
    pub db_defs: std::cell::RefCell<HashMap<u64, Option<Rc<crate::base::Def>>>>,
    pub db_rows: std::cell::RefCell<HashMap<(u64, usize), (u64, crate::base::Groups)>>,
    pub db_cur: HashMap<String, usize>,
    pub db_sel: std::collections::BTreeSet<Arc<str>>,
    pub db_on: String,
    pub db_month: i32,
    pub image_map: std::cell::RefCell<HashMap<String, Image>>,
    pub maths: std::cell::RefCell<HashMap<String, Option<Option<crate::tex::Pic>>>>,
    pub undo: Vec<(String, String)>,
    pub code_view: HashSet<u64>,
    pub folds: HashSet<u64>,
    pub db_fold: HashSet<Arc<str>>,
    pub vim: vim::Vim,
    api: Option<(u16, Arc<AtomicBool>)>,
    pub api_error: Option<String>,
    pub pending_link: Option<String>,
    pub asking: Option<(String, plugin::Grant)>,
    pub form: HashMap<String, TextEdit>,
    pub form_tried: bool,
    pub save_due: bool,
    pub gate: lock::Gate,
    pub remarks: Option<crate::comment::Side>,
    pub armed: Option<i64>,
    pub sync: crate::sync::State,
    pub ai: crate::ai::State,
    pub peek: bool,
    pub popped: HashMap<String, String>,
    pub front: Option<String>,
    pub skin: crate::skin::State,
    pub pdf_hits: Vec<(Arc<str>, usize, String)>,
    pub capture: TextEdit,
    pub media: crate::media::Media,
    pub reader: crate::reader::Reader,
    pub prop_edit: Option<(Arc<str>, String, TextEdit)>,
    pub loading: bool,
    pub toast_seq: u64,
    pub hover_seq: u64,
    pub mouse: [f32; 2],
    pub tmpl_dir: String,
    pub due: usize,
    pub unfiled: usize,
    pub font_list: Vec<String>,
    pub search: TextEdit,
    pub hits: Vec<Found>,
    pub swap: Option<TextEdit>,
    pub diff: bool,
    pub graph: crate::graph::Graph,
}

pub const PALETTE: &str = "palette-spot";

fn control(c: char) -> vim::Key {
    match c {
        'd' => vim::Key::Page(true),
        'u' => vim::Key::Page(false),
        _ => vim::Key::Redo,
    }
}

pub const ACTIONS: &[(&str, &str, &str, &str)] = &[
    ("find", "Find or create a note", "find", "ctrl+o"),
    ("commands", "Show all actions", "commands", "ctrl+p"),
    ("new", "New note", "newnote", "ctrl+n"),
    ("new-base", "New database", "database", ""),
    ("new-canvas", "New canvas", "canvas", ""),
    ("new-drawing", "New drawing", "drawing", ""),
    ("new-folder", "New folder", "newfolder", ""),
    ("today", "Open today's note", "today", "ctrl+shift+d"),
    ("search", "Search inside notes", "search", "ctrl+shift+f"),
    ("replace-all", "Replace in every note", "search", "ctrl+shift+h"),
    ("find-in", "Find in this note", "find-in", "ctrl+f"),
    ("mode", "Switch between writing and reading", "preview", "ctrl+e"),
    ("source", "Show plain Markdown", "source", "ctrl+shift+e"),
    ("close-tab", "Close tab", "close", "ctrl+w"),
    ("next-tab", "Next tab", "next-tab", "ctrl+tab"),
    ("prev-tab", "Previous tab", "prev-tab", "ctrl+shift+tab"),
    ("reopen", "Reopen closed tab", "reopen", "ctrl+shift+t"),
    ("pin", "Pin or unpin tab", "pin", ""),
    ("back", "Back", "back", "alt+left"),
    ("forward", "Forward", "forward", "alt+right"),
    ("save", "Save now", "save", "ctrl+s"),
    ("sidebar", "Show or hide sidebar", "sidebar", "ctrl+\\"),
    ("focus", "Focus mode", "focus", "ctrl+shift+enter"),
    ("typewriter", "Typewriter mode", "typewriter", ""),
    ("split", "Split view with this note", "beside", ""),
    ("pop-out", "Move tab to its own window", "window", ""),
    ("layout-menu", "Window layouts", "window", ""),
    ("star", "Star or unstar", "star", ""),
    ("record", "Record audio into this note", "record", ""),
    ("sync-page", "Sync settings", "settings", ""),
    ("sync-now", "Sync now", "export", ""),
    ("ai-ask", "Ask your notes", "p-bulb", "ctrl+shift+a"),
    ("ai-links", "Suggest links and tags", "p-bulb", ""),
    ("ai-summarise", "Summarise selection", "p-bulb", ""),
    ("ai-rewrite", "Rewrite selection", "p-bulb", ""),
    ("ai-translate", "Translate selection", "p-bulb", ""),
    ("ai-prop", "Fill a property from the note", "p-bulb", ""),
    ("ai-page", "AI settings", "settings", ""),
    ("capture", "Quick capture", "add", ""),
    ("remind", "Set a reminder", "reminder", ""),
    ("comments", "Show or hide comments", "comment", "ctrl+shift+m"),
    ("comment", "Comment on this line", "comment", "ctrl+alt+m"),
    ("cover", "Cover picture", "image", ""),
    ("outline", "Outline", "toc", ""),
    ("face", "Font, width and size of this note", "text", ""),
    ("lock", "Lock or unlock editing", "lock", ""),
    ("encrypt", "Lock note with a password", "lock", ""),
    ("lock-now", "Lock now", "lock", ""),
    ("password", "Change note password", "lock", ""),
    ("decrypt", "Remove note password", "unlock", ""),
    ("rename", "Rename note", "rename", "f2"),
    ("move", "Move note", "moveto", ""),
    ("divider", "Insert divider", "minus", "ctrl+shift+r"),
    ("duplicate", "Duplicate note", "duplicate", ""),
    ("merge", "Merge into another note", "merge", ""),
    ("split-note", "Move selection to a new note", "split-note", ""),
    ("delete", "Move note to trash", "to-trash", ""),
    ("undo-move", "Undo last move or rename", "undo", ""),
    ("versions", "Version history", "history", ""),
    ("copy-md", "Copy note as Markdown", "copy-md", ""),
    ("copy-rich", "Copy note as rich text", "copy-rich", ""),
    ("copy-plain", "Copy note as plain text", "copy-plain", ""),
    ("copy-link", "Copy link to this note", "copy-link", ""),
    ("app-link", "Copy link for other apps", "copy-link", ""),
    ("clip", "Clip a web page", "globe", ""),
    ("plugins", "Run a plugin", "commands", ""),
    ("add-font", "Add a font file", "fontfile", ""),
    ("import-file", "Import notes from a file", "note", ""),
    ("import-folder", "Import notes from a folder", "note", ""),
    ("reveal", "Show in file manager", "reveal", ""),
    ("template", "Insert template", "template", ""),
    ("random", "Open a random note", "random", ""),
    ("inbox", "Open Inbox", "inbox", ""),
    ("tasks", "Open Tasks", "tasks", ""),
    ("calendar", "Open Calendar", "calendar", ""),
    ("weekly", "Open this week's note", "weekly", ""),
    ("cards", "Study flashcards", "cards", ""),
    ("slides", "Show note as slides", "slides", ""),
    ("export-pdf", "Save note as PDF", "file", ""),
    ("export-docx", "Save note as a Word document", "note", ""),
    ("export-html", "Save note as a web page", "export-html", ""),
    ("publish", "Publish as a website", "export-html", ""),
    ("graph", "Open Graph", "graph", "ctrl+g"),
    ("starred", "Open Starred", "star", ""),
    ("tags", "Open Tags", "tags", ""),
    ("props", "Open Properties", "props", ""),
    ("loose", "Find notes with no links", "attach", ""),
    ("trash", "Open Trash", "trash", ""),
    ("settings", "Open Settings", "settings", "ctrl+,"),
    ("vault", "Open another folder", "folder-open", ""),
    ("window", "Open this vault in a new window", "window", ""),
    ("theme", "Switch light and dark", "theme", ""),
    ("bold", "Bold", "bold", "ctrl+b"),
    ("italic", "Italic", "italic", "ctrl+i"),
    ("strike", "Strikethrough", "strike", "ctrl+shift+x"),
    ("highlight", "Highlight", "highlight", "ctrl+shift+h"),
    ("tint:text", "Text colour", "highlight", ""),
    ("tint:back", "Background colour", "highlight", ""),
    ("inline-code", "Inline code", "inline-code", "ctrl+`"),
    ("link", "Make a link", "link", "ctrl+k"),
    ("tick", "Tick or untick task", "tick", "ctrl+enter"),
    ("line-up", "Move line up", "line-up", "alt+up"),
    ("line-down", "Move line down", "line-down", "alt+down"),
    ("next-match", "Select next match too", "next-match", "ctrl+d"),
    ("fold", "Fold or unfold", "fold", "ctrl+."),
    ("zoom-here", "Focus on this heading or item", "focus", ""),
];

pub const SLASH: &[(&str, &str, &str, &str)] = &[
    ("h1", "Heading 1", "# ", "turn"),
    ("h2", "Heading 2", "## ", "turn"),
    ("h3", "Heading 3", "### ", "turn"),
    ("tasks", "Task", "- [ ] ", "turn"),
    ("bullets", "Bulleted list", "- ", "turn"),
    ("numbers", "Numbered list", "1. ", "turn"),
    ("quote", "Quote", "> ", "turn"),
    ("callout", "Callout", "> [!note] ", "text"),
    ("toggle", "Toggle", "> [!toggle]- Title\n> ", "text"),
    ("code", "Code", "```\n@\n```", "text"),
    ("diagram", "Mermaid diagram", "```mermaid\nflowchart LR\n  A[Start@] --> B[End]\n```", "text"),
    ("ascii", "ASCII drawing", "```ascii\n@\n```", "text"),
    ("table", "Table", "| Name@ | Notes |\n| --- | --- |\n|  |  |\n", "text"),
    ("database", "Database", "```base\nviews:\n  - type: table\n    name: Table\n@```\n", "text"),
    ("columns", "Columns", "> [!columns]\n> Left@\n> ---\n> Right\n", "text"),
    ("math", "Math", "$$\n@\n$$", "text"),
    ("colour", "Text colour", "", "tint:text"),
    ("background", "Background colour", "", "tint:back"),
    ("image", "Image or file", "", "image"),
    ("link", "Link to a note", "[[", "text"),
    ("webcard", "Web card", "```card\n@\n```", "text"),
    ("toc", "Table of contents", "```toc\n```\n", "text"),
    ("results", "Search results", "```query\n@\n```", "text"),
    ("date", "Today's date", "", "date"),
    ("reminder", "Reminder", "", "remind"),
    ("record", "Record audio", "", "record"),
    ("divider", "Divider", "---\n", "text"),
    ("template", "Template", "", "template"),
];

pub const BUILT_IN: [&str; 10] = ["Atkinson Hyperlegible Next", "Geist", "Geist Mono", "Hanken Grotesk", "Inter", "JetBrains Mono", "Literata", "Newsreader", "Schibsted Grotesk", "Source Serif 4"];

pub fn settings_file() -> PathBuf {
    vault::data_dir().join("settings.json")
}

pub fn load_settings() -> Settings {
    read_settings(&settings_file())
}

fn read_settings(f: &Path) -> Settings {
    let Ok(b) = std::fs::read(f) else { return Settings::default() };
    serde_json::from_slice(&b).unwrap_or_else(|_| Settings { damaged: std::fs::rename(f, f.with_extension("json.damaged")).is_ok(), ..Default::default() })
}

fn families(s: &str) -> Family {
    if s.is_empty() { Family::Sans } else { Family::intern(s) }
}

pub fn today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

impl App {
    pub fn new(tx: Sender<Cmd>, set: Settings) -> Self {
        let th = theme::light();
        let mut a = Self {
            timers: Vec::new(),
            release: None,
            me: None,
            tx,
            root: None,
            ix: Arc::default(),
            dark_sys: false,
            th,
            fonts: Fonts { head: Family::Sans, size: 17.0 },
            docs: HashMap::new(),
            tabs: vec![Tab { view: View::Home, back: vec![], fwd: vec![], pin: false }],
            cur: 0,
            side: None,
            open_dirs: HashSet::new(),
            rows: Vec::new(),
            auto_icons: HashMap::new(),
            dir_icons: HashMap::new(),
            sidebar: !set.slim,
            drawer: false,
            resize: None,
            tops: HashMap::new(),
            inline: None,
            grab: None,
            face: Default::default(),
            added_fonts: Vec::new(),
            cover_width: Rc::new(std::cell::Cell::new(700.0)),
            narrow: Default::default(),
            tall: Default::default(),
            focus_mode: false,
            panel: None,
            find: None,
            bar: None,
            sug: None,
            menu: None,
            ask: None,
            hover: None,
            cards: HashMap::new(),
            cell: None,
            toast: None,
            copied: None,
            trash: Vec::new(),
            images: None,
            pad: None,
            pads: Default::default(),
            big: std::cell::Cell::new(1.0),
            slides: None,
            deck: Vec::new(),
            flip: false,
            db_text: Default::default(),
            db_defs: Default::default(),
            db_rows: Default::default(),
            db_cur: HashMap::new(),
            db_sel: Default::default(),
            db_on: String::new(),
            db_month: 0,
            image_map: Default::default(),
            maths: Default::default(),
            undo: Vec::new(),
            code_view: HashSet::new(),
            folds: HashSet::new(),
            db_fold: HashSet::new(),
            vim: vim::Vim::default(),
            api: None,
            api_error: None,
            pending_link: None,
            asking: None,
            form: HashMap::new(),
            form_tried: false,
            save_due: false,
            gate: Default::default(),
            remarks: None,
            armed: None,
            sync: Default::default(),
            peek: false,
            popped: HashMap::new(),
            front: None,
            skin: Default::default(),
            ai: Default::default(),
            pdf_hits: Vec::new(),
            capture: Default::default(),
            media: Default::default(),
            reader: Default::default(),
            prop_edit: None,
            loading: false,
            toast_seq: 0,
            hover_seq: 0,
            mouse: [0.0; 2],
            tmpl_dir: String::new(),
            due: 0,
            unfiled: 0,
            font_list: Vec::new(),
            search: TextEdit::new(""),
            hits: Vec::new(),
            swap: None,
            diff: false,
            graph: Default::default(),
            set,
        };
        a.look();
        a
    }

    pub fn look(&mut self) {
        crate::lang::set(self.set.language);
        let dark = match self.set.mode {
            1 => false,
            2 => true,
            _ => self.dark_sys,
        };
        self.th = self.paint(if dark { theme::dark() } else { theme::light() }.with_accent(self.set.accent));
        self.fonts = Fonts { head: families(self.font(1)), size: self.set.size };
        let ps: Vec<_> = self.docs.keys().cloned().collect();
        ps.iter().for_each(|p| self.restyle(p));
    }

    pub fn fonts_changed(&mut self, tx: &mut Tx) {
        tx.set_font_families(format!("{}, Schibsted Grotesk", self.font(0)), format!("{}, Geist Mono", self.font(3)));
        self.look();
        self.store();
    }

    pub fn note_family(&self) -> Family {
        self.face.get().family.unwrap_or_else(|| families(self.font(2)))
    }

    pub fn width(&self) -> f32 {
        self.face.get().width.unwrap_or(self.set.width)
    }

    pub fn vkey(&self) -> String {
        self.root.as_ref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn colour_of(&self, key: &str) -> Option<(rune::Color, rune::Color)> {
        self.set.vaults.get(&self.vkey())?.colours.get(&key.to_lowercase()).map(|c| self.th.label(c))
    }

    pub fn vs(&self) -> VaultSet {
        self.set.vaults.get(&self.vkey()).cloned().unwrap_or_default()
    }

    pub fn vs_mut(&mut self) -> &mut VaultSet {
        let k = self.vkey();
        self.set.vaults.entry(k).or_default()
    }

    pub fn store(&mut self) {
        if rune::is_headless() && std::env::var_os("MIKE_DATA").is_none() {
            return;
        }
        if self.root.is_some() {
            let tabs = self.tabs.iter().map(|t| SavedTab { view: t.view.clone(), pin: t.pin }).collect();
            let (cur, mut open) = (self.cur, self.open_dirs.iter().cloned().collect::<Vec<_>>());
            open.sort();
            let v = self.vs_mut();
            v.tabs = tabs;
            v.cur = cur;
            v.open = open;
            let k = self.vkey();
            let mine = self.set.vaults.get(&k).cloned();
            let disk = load_settings();
            for (p, v) in disk.vaults {
                if p != k {
                    self.set.vaults.insert(p, v);
                }
            }
            if let Some(m) = mine {
                self.set.vaults.insert(k, m);
            }
        }
        let f = settings_file();
        if let (Some(d), Ok(b)) = (f.parent(), serde_json::to_vec_pretty(&self.set)) {
            let _ = std::fs::create_dir_all(d);
            let _ = vault::write_atomic(&f, &b, true);
        }
    }

    pub fn picked(&mut self, r: rune::FileDialogResult, tx: &mut Tx) -> Option<PathBuf> {
        r.unwrap_or_else(|_| {
            self.say(tr("This desktop has no file picker (XDG portal)"), tx);
            None
        })
    }

    pub fn say(&mut self, s: impl Into<String>, tx: &mut Tx) {
        self.say_with(s, "", tx);
    }

    pub fn say_with(&mut self, s: impl Into<String>, act: &str, tx: &mut Tx) {
        self.toast = Some((s.into(), act.into()));
        self.toast_seq += 1;
        let n = self.toast_seq;
        self.later(5.0, tx, move |s, _| {
            if s.toast_seq == n {
                s.toast = None;
            }
        });
    }

    pub fn later(&mut self, secs: f64, tx: &mut Tx, f: impl FnOnce(&mut App, &mut Tx) + 'static) {
        self.timers.push((secs, false, Box::new(f)));
        tx.request_poll();
    }

    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut ran = false;
        let mut i = 0;
        while i < self.timers.len() {
            let t = &mut self.timers[i];
            if !t.1 {
                *t = (now + t.0, true, std::mem::replace(&mut t.2, Box::new(|_, _| {})));
            }
            if t.0 <= now + 0.001 {
                let t = self.timers.swap_remove(i);
                (t.2)(self, tx);
                ran = true;
            } else {
                i += 1;
            }
        }
        if let Some(d) = self.timers.iter().map(|t| if t.1 { t.0 - now } else { t.0 }).min_by(f64::total_cmp) {
            tx.wake_after(Duration::from_secs_f64(d.max(0.001)));
        }
        ran
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn view(&self) -> &View {
        self.tabs.get(self.cur).map_or(&View::Home, |t| &t.view)
    }

    pub fn note_path(&self) -> Option<Arc<str>> {
        if let Some(p) = self.front.as_ref().and_then(|k| self.popped.get(k)) {
            return Some(p.as_str().into());
        }
        match self.view() {
            View::Note(p) => Some(p.as_str().into()),
            _ => None,
        }
    }

    pub fn doc(&self) -> Option<&Doc> {
        self.note_path().and_then(|p| self.docs.get(&p))
    }

    pub fn doc_mut(&mut self) -> Option<&mut Doc> {
        let p = self.note_path()?;
        self.docs.get_mut(&p)
    }

    pub fn px(&self) -> f32 {
        self.face.get().size.unwrap_or(self.set.size) * self.big.get()
    }

    pub fn name_of(&self, n: &Note) -> String {
        if crate::pad::is_pad(&n.path) {
            return crate::pad::title(&n.path).to_string();
        }
        if self.set.titles && !n.title.contains("{{") { n.title.to_string() } else { stem(&n.path).to_string() }
    }

    pub fn icon_of(&self, n: &Note) -> String {
        if lock::sealed(&n.text) {
            return "lock".into();
        }
        let i = n.icon();
        if !i.is_empty() {
            return i;
        }
        self.auto_icons.get(&*n.path).copied().unwrap_or("note").into()
    }

    pub fn event(&mut self, e: Event, tx: &mut Tx) {
        match e {
            Event::Index(x) => {
                let first = self.ix.notes.is_empty();
                let same = Arc::ptr_eq(&self.ix.ids, &x.ids);
                let icons = !same || self.ix.notes.iter().zip(&x.notes).any(|(a, b)| !Arc::ptr_eq(a, b) && a.icon() != b.icon());
                self.ix = x;
                self.sync_docs();
                self.tree();
                self.count();
                if icons {
                    self.auto_icon();
                }
                crate::pad::refresh(self);
                if !same {
                    let open: Vec<_> = self.docs.keys().map(|k| k.to_string()).collect();
                    open.iter().for_each(|p| self.restyle(p));
                }
                self.pdf_reindexed();
                self.pdf_index();
                if !self.loading && self.root.is_some() {
                    crate::remind::arm(self, false, tx);
                }
                if !first && let Some(f) = &self.find {
                    let q = f.edit.text.clone();
                    self.finder_query(&q);
                }
            }
            Event::Opened(p) => {
                self.flush();
                self.docs.clear();
                self.pad = None;
                self.pads.borrow_mut().clear();
                self.image_map.borrow_mut().clear();
                self.db_text.borrow_mut().clear();
                self.db_rows.borrow_mut().clear();
                self.db_cur.clear();
                self.db_sel.clear();
                self.form.clear();
                self.root = Some(p.clone());
                self.loading = false;
                self.reader.text = Default::default();
                self.pdf_index();
                self.sync_start();
                self.ai_close();
                self.skin_load();
                self.tmpl_dir = self.obsidian("templates.json")["folder"].as_str().unwrap_or("Templates").trim_matches('/').to_lowercase() + "/";
                self.count();
                self.set.recents.retain(|r| *r != p);
                self.set.recents.insert(0, p.clone());
                self.set.recents.truncate(12);
                let v = self.vs();
                self.open_dirs = v.open.iter().cloned().collect();
                self.tabs = v.tabs.iter().map(|t| Tab { view: t.view.clone(), back: vec![], fwd: vec![], pin: t.pin }).collect();
                let ix = self.ix.clone();
                self.tabs.retain(|t| !matches!(&t.view, View::Note(p) if ix.get(p).is_none()));
                if self.tabs.is_empty() {
                    let start = self.ix.notes.iter().filter(|n| !self.is_tmpl(&n.path)).max_by_key(|n| n.mtime).map_or(View::Home, |n| View::Note(n.path.to_string()));
                    self.tabs.push(Tab { view: start, back: vec![], fwd: vec![], pin: false });
                }
                self.cur = v.cur.min(self.tabs.len() - 1);
                self.graph = Default::default();
                self.tree();
                self.shown(tx);
                tx.set_title(format!("{} - Mike", p.file_name().unwrap_or_default().to_string_lossy()));
                self.store();
                if let Some(url) = self.pending_link.take() {
                    self.open_link(&url, tx);
                }
                self.armed = None;
                crate::remind::arm(self, true, tx);
            }
            Event::Synced(result) => self.synced(result, tx),
            Event::Resolved(clashes) => self.resolved(clashes),
            Event::Saved { path, text } => {
                if let Some(d) = self.docs.get_mut(&path) {
                    d.saving = false;
                    d.dirty = d.edit.text != *text;
                    d.saved = text;
                }
                self.gc();
            }
            Event::Lost { line, why } => {
                self.capture = TextEdit::new(line);
                self.say(trf("Could not save your note. {}", &[&why]), tx);
                crate::capture::open(self, tx);
            }
            Event::Failed { path, why } => {
                if let Some(d) = self.docs.get_mut(&path) {
                    d.saving = false;
                }
                self.say(trf("Could not save {}. {}", &[&stem(&path), &why]), tx);
            }
            Event::Conflict { copy } => self.say_with(trf("This note changed in another app. That version is in \"{}\"", &[&stem(&copy)]), &format!("open:{copy}"), tx),
            Event::Created(p) => {
                self.open(View::Note(p.clone()), false, tx);
                tx.focus_when_shown(if stem(&p).starts_with("Untitled") { format!("title:{p}") } else { format!("edit:{p}") }, false);
            }
            Event::Moved(v) => {
                for (a, b) in &v {
                    let fix = |w: &mut View| {
                        if matches!(w, View::Note(p) | View::File(p) if p == a) {
                            *w = if matches!(w, View::Note(_)) { View::Note(b.clone()) } else { View::File(b.clone()) };
                        }
                    };
                    for t in &mut self.tabs {
                        fix(&mut t.view);
                        t.back.iter_mut().chain(&mut t.fwd).for_each(fix);
                    }
                    if let Some(s) = &mut self.side {
                        fix(s);
                    }
                    let vs = self.vs_mut();
                    vs.dir_looks.values_mut().filter(|s| *s == a).for_each(|s| *s = b.clone());
                    vs.stars.iter_mut().filter(|s| *s == a).for_each(|s| *s = b.clone());
                    if let Some(x) = vs.dir_looks.remove(a) {
                        vs.dir_looks.insert(b.clone(), x);
                    }
                    if let Some(x) = vs.spots.remove(a) {
                        vs.spots.insert(b.clone(), x);
                    }
                    if let Some(mut d) = self.docs.remove(a.as_str()) {
                        d.path = b.as_str().into();
                        d.title = TextEdit::new(stem(b));
                        self.docs.insert(b.as_str().into(), d);
                    }
                }
                self.sync_docs();
                self.shown(tx);
                self.store();
            }
            Event::Trashed(p) => {
                let pre = format!("{p}/");
                let gone = |v: &View| matches!(v, View::Note(x) | View::File(x) if *x == p || x.starts_with(&pre));
                for t in &mut self.tabs {
                    if gone(&t.view) {
                        t.view = t.back.iter().rposition(|v| !gone(v)).map_or(View::Home, |i| t.back.remove(i));
                    }
                }
                self.docs.retain(|k, _| **k != *p && !k.starts_with(&pre));
                self.shown(tx);
                self.say_with(trf("Moved {} to trash", &[&stem(&p)]), "trash", tx);
            }
            Event::Trash(v) => self.trash = v,
            Event::Unlocked { path, text, secret } => {
                self.gate = Default::default();
                self.mount(&path, text.into(), Some(secret));
                tx.focus_when_shown(format!("edit:{path}"), false);
            }
            Event::Refused(path) => self.gate.refuse(&path),
            Event::Versions(path, list) => {
                if list.is_empty() {
                    self.say(tr("No older versions yet. Mike keeps one every five minutes while you edit."), tx);
                } else {
                    let text = std::fs::read_to_string(&list[0].file).unwrap_or_default();
                    self.ask = Some(Ask::Versions { path, list, sel: 0, text });
                }
            }
            Event::Changed { path, text } => {
                self.image_map.borrow_mut().remove(&path);
                self.pads.borrow_mut().remove(&path);
                self.db_text.borrow_mut().remove(&format!("c:{path}"));
                if let Some(t) = text {
                    if let Some(x) = self.db_text.borrow_mut().get_mut(&format!("f:{path}")) {
                        *x = t.clone();
                    }
                    crate::pad::renew(self, &path, &t);
                }
            }
            Event::Toast(s) => self.say(s, tx),
        }
    }

    fn sync_docs(&mut self) {
        let ps: Vec<_> = self.docs.keys().cloned().collect();
        for p in ps {
            let Some(n) = self.ix.get(&p).cloned() else { continue };
            let Some(d) = self.docs.get_mut(&p) else { continue };
            let clean = !d.dirty && !d.saving;
            if lock::sealed(&n.text) {
                if clean && d.secret.as_ref().is_none_or(|s| !s.holds(&n.text)) {
                    self.docs.remove(&p);
                    continue;
                }
            } else if clean && *d.edit.text != *n.text {
                let c = d.edit.focus.min(n.text.len());
                let c = (0..=c).rev().find(|i| n.text.is_char_boundary(*i)).unwrap_or(0);
                let focused = d.edit.focused;
                d.edit = TextEdit::new(&*n.text).allow_marks([]);
                d.edit.focused = focused;
                d.edit.set_caret(c);
                d.saved = n.text.clone();
            }
            self.restyle(&p);
        }
    }

    pub fn tree(&mut self) {
        let mut kids: HashMap<&str, (Vec<&Arc<str>>, Vec<u32>)> = HashMap::new();
        let ix = self.ix.clone();
        for d in ix.dirs.iter() {
            kids.entry(dir(d)).or_default().0.push(d);
        }
        for (i, n) in ix.notes.iter().enumerate() {
            kids.entry(dir(&n.path)).or_default().1.push(i as u32);
        }
        let mut rows = Vec::new();
        fn go(at: &str, depth: u16, kids: &HashMap<&str, (Vec<&Arc<str>>, Vec<u32>)>, a: &App, rows: &mut Vec<Row>) {
            let Some((ds, ns)) = kids.get(at) else { return };
            let mut ds = ds.clone();
            ds.sort_by_key(|d| d.to_lowercase());
            for d in ds {
                let count = kids.get(&**d).map_or(0, |k| k.1.len() as u32);
                rows.push(Row { path: d.clone(), depth, dir: true, count, note: None });
                if a.open_dirs.contains(&**d) {
                    go(d, depth + 1, kids, a, rows);
                }
            }
            let x = &a.ix.notes;
            let mut ns = ns.clone();
            match a.set.sort.as_str() {
                "edited" => ns.sort_by_key(|i| std::cmp::Reverse(x[*i as usize].mtime)),
                "created" => ns.sort_by_key(|i| std::cmp::Reverse(x[*i as usize].ctime)),
                "hand" => ns.sort_by_cached_key(|i| a.hand_key(&x[*i as usize])),
                _ => ns.sort_by_cached_key(|i| a.name_of(&x[*i as usize]).to_lowercase()),
            }
            if depth == 0 {
                return;
            }
            rows.extend(a.ix.files.iter().filter(|f| (f.ends_with(".base") || crate::pad::is_pad(f)) && dir(f) == at).map(|f| Row { path: f.clone(), depth, dir: false, count: 0, note: None }));
            rows.extend(ns.into_iter().map(|i| Row { path: x[i as usize].path.clone(), depth, dir: false, count: 0, note: Some(i) }));
        }
        go("", 0, &kids, self, &mut rows);
        self.rows = rows;
    }

    fn auto_icon(&mut self) {
        let word_of = |set: &'static [(&'static str, &'static [&'static str])]| {
            let mut m: HashMap<&str, usize> = HashMap::new();
            set.iter().enumerate().flat_map(|(i, x)| x.1.iter().map(move |w| (*w, i))).for_each(|(w, i)| {
                m.entry(w).or_insert(i);
            });
            move |l: &str| l.split(|c: char| !c.is_alphanumeric()).filter_map(|w| m.get(w).copied()).min()
        };
        let ix = self.ix.clone();
        let place: HashMap<&str, usize> = NOTE_ICONS.iter().enumerate().map(|(i, x)| (x.0, i)).collect();
        let mut used: HashMap<&str, (Vec<bool>, usize)> = HashMap::new();
        let own: Vec<String> = ix.notes.iter().map(|n| n.icon()).collect();
        let take = |u: &mut (Vec<bool>, usize), i: usize| u.1 += usize::from(!std::mem::replace(&mut u.0[i], true));
        let none = || (vec![false; NOTE_ICONS.len()], 0);
        for (n, icon) in ix.notes.iter().zip(&own) {
            if let Some(i) = place.get(icon.as_str()) {
                take(used.entry(dir(&n.path)).or_insert_with(none), *i);
            }
        }
        let find = word_of(NOTE_ICONS);
        self.auto_icons.clear();
        for (n, _) in ix.notes.iter().zip(&own).filter(|x| x.1.is_empty()) {
            let u = used.entry(dir(&n.path)).or_insert_with(none);
            let l = stem(&n.path).to_lowercase();
            let at = find(&l).unwrap_or(vault::hash(&l) as usize % NOTE_ICONS.len());
            let free = if u.1 < NOTE_ICONS.len() { (0..NOTE_ICONS.len()).map(|k| (at + k) % NOTE_ICONS.len()).find(|i| !u.0[*i]) } else { None };
            let pick = free.unwrap_or(at);
            take(u, pick);
            self.auto_icons.insert(n.path.clone(), NOTE_ICONS[pick].0);
        }
        let any: Vec<_> = DIR_ICONS.iter().filter(|i| i.1.is_empty()).map(|i| i.0).collect();
        let find = word_of(DIR_ICONS);
        let mut taken: HashMap<&str, (HashSet<&str>, Option<usize>)> = HashMap::new();
        self.dir_icons.clear();
        for d in ix.dirs.iter() {
            let l = stem(d).to_lowercase();
            let (taken, last) = taken.entry(dir(d)).or_default();
            let from = last.map_or(vault::hash(&l) as usize % any.len(), |i| i + 1);
            let known = find(&l).map(|i| DIR_ICONS[i].0).filter(|i| !taken.contains(i));
            let pick = known.or_else(|| (0..any.len()).map(|k| any[(from + k) % any.len()]).find(|i| !taken.contains(i))).unwrap_or(any[from % any.len()]);
            *last = any.iter().position(|i| *i == pick);
            taken.insert(pick);
            self.dir_icons.insert(d.clone(), pick);
        }
    }

    pub fn dir_icon(&self, d: &str) -> String {
        self.set.vaults.get(&self.vkey()).and_then(|v| v.dir_looks.get(d).cloned()).or_else(|| self.dir_icons.get(d).map(|s| s.to_string())).unwrap_or_else(|| "folder".into())
    }

    pub fn inbox(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.ix.notes.iter().enumerate().filter(|(_, n)| dir(&n.path).is_empty()).map(|(i, _)| i as u32).collect();
        v.sort_by_key(|i| std::cmp::Reverse(self.ix.notes[*i as usize].mtime));
        v
    }

    pub fn inbox_files(&self) -> Vec<Arc<str>> {
        self.ix.files.iter().filter(|f| dir(f).is_empty() && crate::block::opens(f)).cloned().collect()
    }

    pub fn ensure(&mut self, p: &str) -> bool {
        if self.docs.contains_key(p) {
            return true;
        }
        let Some(n) = self.ix.get(p).filter(|n| !lock::sealed(&n.text)) else { return false };
        self.mount(&n.path.clone(), n.text.clone(), None);
        true
    }

    fn mount(&mut self, p: &Arc<str>, text: Arc<str>, secret: Option<Arc<Secret>>) {
        let body = md::front(&text);
        let mut edit = TextEdit::new(&*text).allow_marks([]);
        let spot = self.vs().spots.get(&**p).copied().unwrap_or((0.0, body));
        let c = (0..=spot.1.clamp(body, text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        edit.set_caret(c);
        let lock = note::props(&text).iter().any(|x| x.0.eq_ignore_ascii_case("locked") && x.1 == Val::Bool(true));
        let d = Doc {
            path: p.clone(),
            edit,
            title: TextEdit::new(stem(p)),
            saved: text,
            dirty: false,
            saving: false,
            mode: if lock { Mode::Read } else { Mode::Write },
            sheet: Rc::default(),
            folded: Vec::new(),
            finds: Vec::new(),
            head: None,
            focused: false,
            placed: false,
            only: None,
            lock,
            secret,
        };
        self.docs.insert(p.clone(), d);
        self.restyle(p);
    }

    pub fn is_sealed(&self, p: &str) -> bool {
        self.ix.get(p).is_some_and(|n| lock::sealed(&n.text))
    }

    pub fn is_tmpl(&self, p: &str) -> bool {
        self.tmpl_dir.len() > 1 && p.get(..self.tmpl_dir.len()).is_some_and(|d| d.eq_ignore_ascii_case(&self.tmpl_dir))
    }

    fn count(&mut self) {
        let t = today().to_string();
        self.unfiled = self.ix.notes.iter().filter(|n| dir(&n.path).is_empty()).count() + self.inbox_files().len();
        self.due = self.ix.notes.iter().filter(|n| !self.is_tmpl(&n.path)).flat_map(|n| &n.tasks).filter(|k| !k.done() && !k.due.is_empty() && *k.due <= *t).count();
    }

    pub fn restyle(&mut self, p: &str) {
        let (th, mut fonts, ix, key) = (self.th, self.fonts.clone(), self.ix.clone(), self.vkey());
        if let Some(size) = self.ix.get(p).and_then(|n| crate::face::of(n).size) {
            fonts.size = size;
        }
        let Some(d) = self.docs.get_mut(p) else { return };
        let mut sel = d.edit.range();
        let body = d.body();
        sel = (sel.0.max(body), sel.1.max(body));
        let k = Look { th: &th, fonts: &fonts, source: d.mode == Mode::Source, folded: &d.folded, only: d.only.map(|at| editor::within(d.text(), at)), finds: &d.finds, focused: d.focused && d.mode != Mode::Read, found: &|d, m| ix.find(p, d, m).is_some(), colours: self.set.vaults.get(&key).map(|v| &v.colours) };
        d.sheet = Rc::new(editor::sheet(&d.edit.text, sel, &k));
        if !d.sheet.paint.math.is_empty() || !d.edit.marks().is_empty() {
            d.edit.set_marks(d.sheet.paint.math.iter().map(|(r, k)| MarkRange { start: r.start, end: r.end, mark: Mark::Pill(format!("{k}{}", &d.edit.text[r.clone()])) }).collect());
        }
    }

    pub fn shown(&mut self, tx: &mut Tx) {
        self.drawer = false;
        self.db_sel.clear();
        self.form_tried = false;
        self.vim.rest();
        self.prop_edit = None;
        self.db_month = 0;
        self.hover = None;
        self.sug = None;
        self.cell = None;
        self.bar = None;
        self.gate = Default::default();
        self.media.stop_all();
        self.reader.clear();
        if self.remarks.is_some() {
            self.remarks = Some(Default::default());
        }
        let v = self.view().clone();
        match &v {
            View::Note(p) | View::File(p) if crate::pad::is_pad(p) => crate::pad::show(self, p),
            _ => {
                crate::pad::done(self);
                self.pad = None;
            }
        }
        for v in [Some(v), self.side.clone()].into_iter().flatten() {
            if let View::Note(p) = &v {
                self.ensure(p);
                let vs = self.vs_mut();
                vs.recent.retain(|x| x != p);
                vs.recent.insert(0, p.clone());
                vs.recent.truncate(20);
                let y = vs.spots.get(p).map_or(0.0, |s| s.0);
                tx.scroll_to_instant(format!("page:{p}"), 0.0, y);
            }
        }
        match self.view() {
            View::Trash => self.send(Cmd::TrashList),
            View::Graph => self.graph.build(&self.ix),
            View::Search(q) => {
                let q = q.clone();
                self.swap = None;
                self.search = TextEdit::new(q.clone());
                self.run_search();
                tx.focus_when_shown("search", false);
            }
            View::File(p) if p.ends_with(".base") => crate::grid::opened(self, &p.clone(), tx),
            _ => {}
        }
        self.gc();
    }

    fn gc(&mut self) {
        let used: HashSet<String> = self
            .tabs
            .iter()
            .map(|t| &t.view)
            .chain(&self.side)
            .filter_map(|v| if let View::Note(p) = v { Some(p.clone()) } else { None })
            .chain(self.popped.values().cloned())
            .collect();
        self.docs.retain(|k, d| d.dirty || d.saving || used.contains(&**k));
    }

    pub fn open(&mut self, v: View, new: bool, tx: &mut Tx) {
        if *self.view() == v {
            return;
        }
        self.settle();
        if let Some(i) = self.tabs.iter().position(|t| t.view == v).filter(|_| new) {
            self.cur = i;
        } else if new || self.tabs.is_empty() || (self.tabs[self.cur].pin && self.tabs[self.cur].view != View::Home) {
            self.cur = (self.cur + 1).min(self.tabs.len());
            self.tabs.insert(self.cur, Tab { view: v, back: vec![], fwd: vec![], pin: false });
        } else {
            let t = &mut self.tabs[self.cur];
            let old = std::mem::replace(&mut t.view, v);
            if old != View::Home {
                t.back.push(old);
            }
            t.fwd.clear();
        }
        self.shown(tx);
        self.store();
    }

    pub fn close_tab(&mut self, i: usize, tx: &mut Tx) {
        if i >= self.tabs.len() || self.tabs[i].pin {
            return;
        }
        self.flush();
        let t = self.tabs.remove(i);
        CLOSED.with_borrow_mut(|c| c.push(t.view));
        if self.tabs.is_empty() {
            self.tabs.push(Tab { view: View::Home, back: vec![], fwd: vec![], pin: false });
        }
        if self.cur > i || self.cur >= self.tabs.len() {
            self.cur = self.cur.saturating_sub(1);
        }
        self.shown(tx);
        self.store();
    }

    pub fn link_note(&self, from: &str, id: &str) -> Option<String> {
        let (k, v) = id.split_once(':').filter(|l| matches!(l.0, "n" | "m"))?;
        let target = v.split_once('#').map_or(v, |x| x.0);
        let target = if k == "m" { note::unesc(target) } else { target.trim().to_string() };
        match self.ix.find(from, &target, k == "m") {
            Some(Hit::Note(i)) => Some(self.ix.notes[i as usize].path.to_string()),
            _ => None,
        }
    }

    pub fn hovered_note(&self) -> Option<String> {
        self.hover.as_ref().and_then(|h| self.link_note(&h.from, &h.id))
    }

    pub fn follow(&mut self, from: &str, id: &str, new: bool, tx: &mut Tx) {
        self.hover = None;
        let (k, v) = id.split_once(':').unwrap_or(("", id));
        match k {
            "u" => self.web(v, tx),
            "t" => self.open(View::Tag(v.into()), new, tx),
            "k" => crate::comment::show(self, from, v, tx),
            "f" | "b" => {
                let Some(d) = self.docs.get(from) else { return };
                let (t, mark) = (&d.edit.text, format!("[^{v}]"));
                let is_def = |i: usize| t[i + mark.len()..].starts_with(':');
                let Some(at) = t.match_indices(&mark).map(|x| x.0).find(|i| is_def(*i) == (k == "f")) else { return };
                if d.mode == Mode::Read {
                    tx.scroll_into_view(format!("at{}", crate::block::start_of(t, at)));
                } else {
                    self.jump_to(from, at, tx);
                }
            }
            "n" | "m" => {
                let (t, sub) = v.split_once('#').unwrap_or((v, ""));
                let t = if k == "m" { note::unesc(t) } else { t.trim().to_string() };
                let ix = self.ix.clone();
                match ix.find(from, &t, k == "m") {
                    Some(Hit::Note(i)) => {
                        let p = ix.notes[i as usize].path.to_string();
                        match self.front.clone() {
                            Some(k) => {
                                self.ensure(&p);
                                self.popped.insert(k, p.clone());
                            }
                            None => self.open(View::Note(p.clone()), new, tx),
                        }
                        if !sub.is_empty() {
                            self.jump(&p, sub, tx);
                        }
                    }
                    Some(Hit::File(i)) => {
                        let f = ix.files[i as usize].to_string();
                        self.open(View::File(f.clone()), new, tx);
                        if let Some(page) = crate::reader::page_of(sub) {
                            self.reader.jump(&f, page);
                        }
                    }
                    None => {
                        let d = if t.contains('/') { String::new() } else { self.new_dir(from) };
                        self.create(&join(&d, t.trim_end_matches(".md")), None, tx);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn web(&mut self, u: &str, tx: &mut Tx) {
        if ["http://", "https://", "mailto:"].iter().any(|p| u.starts_with(p)) {
            if tx.open_url(u).is_err() {
                self.say(tr("Could not open that link"), tx);
            }
        } else {
            self.say(tr("Mike opens only web and email links outside the app"), tx);
        }
    }

    pub fn jump(&mut self, p: &str, sub: &str, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p) else { return };
        if let Some(r) = md::section(&d.edit.text, &note::unesc(sub)) {
            self.jump_to(p, r.start, tx);
        }
    }

    pub fn jump_to(&mut self, p: &str, at: usize, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p) else { return };
        d.edit.set_caret(at.min(d.edit.text.len()));
        d.focused = true;
        self.restyle(p);
        let key = format!("edit:{p}");
        tx.focus_when_shown_and_reveal(key, false);
    }

    fn new_dir(&self, from: &str) -> String {
        match self.set.new_dir.as_str() {
            "" => String::new(),
            "." => dir(from).to_string(),
            d => d.trim_matches('/').to_string(),
        }
    }

    pub fn fill(&self, t: &str, title: &str) -> String {
        let z = jiff::ZonedDateTime::now();
        let mut o = t.replace("{{title}}", title);
        for (k, d) in [("date", "YYYY-MM-DD"), ("time", "HH:mm")] {
            o = o.replace(&format!("{{{{{k}}}}}"), &moment(&z, d));
            let open = format!("{{{{{k}:");
            while let Some(i) = o.find(&open) {
                let Some(e) = o[i..].find("}}") else { break };
                let f = moment(&z, &o[i + open.len()..i + e]);
                o.replace_range(i..i + e + 2, &f);
            }
        }
        o
    }

    pub fn create(&mut self, path: &str, text: Option<String>, _tx: &mut Tx) {
        let name = clean(stem(path));
        let d = dir(path);
        let p = join(d, &format!("{}.md", if name.is_empty() { "Untitled" } else { &name }));
        let text = text.unwrap_or_else(|| {
            self.template_for(d).and_then(|t| self.ix.get(&t)).map_or(String::new(), |t| self.fill(&t.text, &name))
        });
        self.settle();
        self.send(Cmd::Create { path: p, text, open: true });
    }

    pub fn template_for(&self, d: &str) -> Option<String> {
        let own = &self.set.vaults.get(&self.vkey())?.dir_tmpl;
        let mut at = d;
        while !at.is_empty() {
            if let Some(t) = own.get(at).filter(|t| self.ix.get(t).is_some()) {
                return Some(t.clone());
            }
            at = dir(at);
        }
        let t = self.set.template.trim_end_matches(".md");
        (!t.is_empty()).then(|| format!("{t}.md"))
    }

    pub fn attach_to(&self, f: &str) -> String {
        let d = match self.set.attach_dir.as_str() {
            "." => self.note_path().map_or(String::new(), |p| dir(&p).to_string()),
            d => d.trim_matches('/').to_string(),
        };
        join(&d, f)
    }

    pub fn place(&self, d: &str) -> String {
        match d {
            "" => tr("Inbox").into(),
            "." => tr("Next to the open note").into(),
            d => d.into(),
        }
    }

    pub fn obsidian(&self, f: &str) -> serde_json::Value {
        self.root.as_ref().and_then(|r| std::fs::read(r.join(".obsidian").join(f)).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn daily_path(&self, d: jiff::civil::Date) -> String {
        let c = self.obsidian("daily-notes.json");
        let f = c["format"].as_str().filter(|s| !s.is_empty()).unwrap_or("YYYY-MM-DD").to_string();
        let folder = c["folder"].as_str().map(|s| s.trim_matches('/').to_string()).unwrap_or_else(|| "Daily".into());
        let z = d.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap_or_else(|_| jiff::ZonedDateTime::now());
        join(&folder, &format!("{}.md", moment(&z, &f)))
    }

    pub fn daily(&mut self, d: jiff::civil::Date, tx: &mut Tx) {
        let p = self.daily_path(d);
        if self.ix.get(&p).is_some() {
            return self.open(View::Note(p), false, tx);
        }
        let text = self.daily_seed(&p);
        self.settle();
        self.send(Cmd::Create { path: p, text, open: true });
    }

    pub fn daily_seed(&self, p: &str) -> String {
        let t = self.obsidian("daily-notes.json")["template"].as_str().unwrap_or("").to_string();
        let body = (!t.is_empty()).then(|| self.ix.find("", &t, false)).flatten().and_then(|h| if let Hit::Note(i) = h { Some(self.ix.notes[i as usize].text.to_string()) } else { None });
        body.map(|b| self.fill(&b, stem(p))).unwrap_or_default()
    }

    pub fn templates(&self) -> Vec<Arc<Note>> {
        let f = self.obsidian("templates.json")["folder"].as_str().unwrap_or("Templates").trim_matches('/').to_lowercase();
        self.ix.notes.iter().filter(|n| n.path.to_lowercase().starts_with(&format!("{f}/"))).cloned().collect()
    }

    pub fn changed(&mut self, p: &str, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p) else { return };
        if d.edit.text == *d.saved && !d.dirty {
            self.restyle(p);
            return;
        }
        d.dirty = true;
        let (a, b) = d.edit.range();
        if a == b
            && !d.edit.has_extra_carets()
            && d.edit.text[..a].ends_with('=')
            && let Some(v) = editor::sum_before(&d.edit.text, a)
        {
            d.edit.insert(&v);
        }
        self.restyle(p);
        self.suggest(p, tx);
        self.centre(p, tx);
        if !std::mem::replace(&mut self.save_due, true) {
            self.later(0.8, tx, |s, _| {
                s.save_due = false;
                s.flush();
            });
        }
    }

    pub fn save(&mut self, p: &str) {
        let Some(d) = self.docs.get_mut(p) else { return };
        if !d.dirty {
            return;
        }
        d.saving = true;
        d.dirty = false;
        let base = std::mem::replace(&mut d.saved, d.edit.text.as_str().into());
        let (path, text) = (d.path.clone(), d.edit.text.clone());
        let c = match &d.secret {
            Some(s) => Cmd::Seal { path, text, secret: s.clone(), plain: false },
            None => Cmd::Save { path, text, base },
        };
        self.send(c);
    }

    pub fn flush(&mut self) {
        let ps: Vec<_> = self.docs.keys().cloned().collect();
        ps.iter().for_each(|p| self.save(p));
    }

    pub fn settle(&mut self) {
        crate::pad::done(self);
        self.end_head();
        self.flush();
        for (p, d) in &self.docs {
            let c = d.edit.focus;
            let k = self.root.as_ref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
            self.set.vaults.entry(k).or_default().spots.entry(p.to_string()).or_default().1 = c;
        }
    }

    pub fn finish(&mut self) {
        self.settle();
        self.store();
        let (a, b) = std::sync::mpsc::channel();
        self.send(Cmd::Flush(a));
        let _ = b.recv_timeout(Duration::from_secs(5));
    }

    fn end_head(&mut self) {
        let Some(p) = self.note_path() else { return };
        let Some(d) = self.docs.get_mut(&p) else { return };
        let Some((at, old)) = d.head.take() else { return };
        if at > d.edit.text.len() || !d.edit.text.is_char_boundary(at) {
            return;
        }
        let l = editor::line_of(&d.edit.text, at);
        let s = &d.edit.text[l];
        let new = md::plain(s.trim_start_matches('#').trim());
        if s.starts_with('#') && new != old && !new.is_empty() && !old.is_empty() && d.secret.is_none() {
            self.flush();
            self.send(Cmd::Head { path: p, old, new });
        }
    }

    pub fn moved(&mut self, p: &str, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p) else { return };
        d.placed |= d.edit.focus > d.body();
        let l = editor::line_of(&d.edit.text, d.edit.focus);
        let same = d.head.as_ref().is_some_and(|h| h.0 == l.start);
        if !same {
            let s = d.edit.text[l.clone()].to_string();
            self.end_head();
            if s.starts_with('#')
                && let Some(d) = self.docs.get_mut(p)
            {
                d.head = Some((l.start, md::plain(s.trim_start_matches('#').trim())));
            }
        }
        self.restyle(p);
        if self.sug.is_some() {
            self.suggest(p, tx);
        }
        self.centre(p, tx);
    }

    pub fn centre(&mut self, p: &str, tx: &mut Tx) {
        if self.set.typewriter {
            self.reveal(p, true, tx);
        }
    }

    fn reveal(&mut self, p: &str, always: bool, tx: &mut Tx) {
        let Some(d) = self.docs.get(p).filter(|d| d.edit.selected().is_empty()) else { return };
        let (at, k) = (d.edit.focus, p.to_string());
        tx.text_caret_geometry(format!("edit:{p}"), at, rune::text::Affinity::Downstream, move |s: &mut App, g, tx| {
            let Some(g) = g else { return };
            let y = s.vs().spots.get(&k).map_or(0.0, |v| v.0);
            let [_, top, _, h] = g.rect;
            if !always && top >= 80.0 && top + h <= s.tall.get() - 40.0 {
                return;
            }
            let mid = s.tall.get() * 0.46;
            tx.scroll_to(format!("page:{k}"), 0.0, (y + top + h / 2.0 - mid).max(0.0));
        });
    }

    pub fn suggest(&mut self, p: &str, tx: &mut Tx) {
        let was = self.sug.take();
        let Some(d) = self.docs.get(p) else { return };
        let (a, b) = d.edit.range();
        if a != b || d.mode == Mode::Read {
            return;
        }
        let t = &d.edit.text;
        let l = editor::line_of(t, a);
        let s = &t[l.start..a];
        if d.sheet.blocks.iter().any(|b| matches!(b.kind, Kind::Code | Kind::Math) && b.at.start < a && a <= b.at.end) {
            return;
        }
        let ix = self.ix.clone();
        let mut items: Vec<(String, String, String)> = Vec::new();
        let (kind, at) = if let Some(i) = s.rfind("[[").filter(|i| !s[*i..].contains("]]")) {
            let q = &s[i + 2..];
            if let Some((n, h)) = q.split_once('#') {
                let note = if n.is_empty() { ix.get(p).cloned() } else { ix.find(p, n, false).and_then(|h| if let Hit::Note(i) = h { Some(ix.notes[i as usize].clone()) } else { None }) };
                for x in note.iter().flat_map(|n| &n.heads).filter(|x| find::fuzzy(&x.text, h).is_some()).take(8) {
                    items.push(("heading".into(), x.text.to_string(), format!("[[{n}#{}]]", x.text)));
                }
            } else {
                for f in find::names(&ix, q, 8) {
                    let n = &ix.notes[f.id as usize];
                    let link = ix.link_name(&n.path);
                    let name = self.name_of(n);
                    let to = if name == link || link.contains('/') { format!("[[{link}]]") } else { format!("[[{link}|{name}]]") };
                    items.push((self.icon_of(n), name, to));
                }
                for f in ix.files.iter().filter(|f| !q.is_empty() && find::has(stem(f), q)).take(3) {
                    items.push(("image".into(), stem(f).into(), format!("[[{}]]", stem(f))));
                }
                if !q.is_empty() && items.iter().all(|i| !i.1.eq_ignore_ascii_case(q)) {
                    items.push(("newnote".into(), trf("New note \"{}\"", &[&q]), format!("[[{q}]]")));
                }
            }
            (SugKind::Link, l.start + i..a)
        } else if let Some(i) = s.rfind('#').filter(|i| (*i == 0 || s[..*i].ends_with(' ')) && !s[i + 1..].contains([' ', '#']) && s.len() > i + 1) {
            let q = &s[i + 1..];
            let mut v: Vec<_> = ix.tags.iter().filter(|t| !t.0.eq_ignore_ascii_case(q)).filter_map(|t| find::fuzzy(t.0, q).map(|s| (s, t))).collect();
            v.sort_by_key(|x| (std::cmp::Reverse(x.0), std::cmp::Reverse(*x.1.1)));
            items.extend(v.into_iter().take(8).map(|x| ("tags".into(), format!("#{}", x.1.0), format!("#{} ", x.1.0))));
            (SugKind::Tag, l.start + i..a)
        } else if let Some(i) = s.rfind('/').filter(|i| s[..*i].trim().is_empty() || (s[..*i].ends_with(' ') && !s[*i..].contains(' '))) {
            let q = &s[i + 1..];
            items.extend(SLASH.iter().filter(|x| q.is_empty() || find::fuzzy(tr(x.1), q).is_some_and(|s| s > 0)).map(|x| (x.0.into(), tr(x.1).into(), x.1.into())));
            (SugKind::Slash, l.start + i..a)
        } else if let Some(i) = s.rfind('@').filter(|i| (*i == 0 || s[..*i].ends_with(' ')) && !s[*i..].contains("  ") && s.len() - i < 24) {
            let q = &s[i + 1..];
            let t = today();
            for (n, d) in [(tr("Today"), t), (tr("Tomorrow"), t.saturating_add(jiff::Span::new().days(1))), (tr("Yesterday"), t.saturating_sub(jiff::Span::new().days(1))), (tr("Next week"), t.saturating_add(jiff::Span::new().days(7)))] {
                if find::fuzzy(n, q).is_some_and(|s| s >= 0) {
                    items.push(("date".into(), format!("{}, {}", tr(n), date(&d.strftime("%-d %B").to_string())), format!("[[{}]]", stem(&self.daily_path(d)))));
                }
            }
            let task = md::blocks(&d.edit.text[l.start..a], 0).first().is_some_and(|b| b.task.is_some());
            if task && let Some(at) = crate::remind::when(q, jiff::ZonedDateTime::now().datetime()) {
                items.push(("reminder".into(), trf("Remind me {}", &[&crate::remind::label(at)]), crate::remind::mark(at)));
            }
            for f in find::names(&ix, q, 6) {
                let n = &ix.notes[f.id as usize];
                let who = n.has_tag("person") || find::has(&n.path, "people/");
                items.push((if who { "person".into() } else { self.icon_of(n) }, self.name_of(n), format!("[[{}]]", ix.link_name(&n.path))));
            }
            (SugKind::Mention, l.start + i..a)
        } else {
            return;
        };
        if !items.is_empty() {
            let spot = was.filter(|s| s.at.start == at.start).and_then(|s| s.spot);
            let start = at.start;
            self.sug = Some(Sug { kind, at, spot, items, sel: 0 });
            tx.text_caret_geometry(format!("edit:{p}"), start, rune::text::Affinity::Downstream, move |s: &mut App, g, _| {
                if let (Some(g), Some(sug)) = (g, s.sug.as_mut().filter(|x| x.at.start == start)) {
                    sug.spot = Some(g.rect);
                }
            });
        }
    }

    pub fn take_sug(&mut self, i: usize, tx: &mut Tx) {
        let (Some(s), Some(p)) = (self.sug.take(), self.note_path()) else { return };
        let Some((_, _, text)) = s.items.get(i).cloned() else { return };
        let Some(d) = self.docs.get_mut(&p) else { return };
        let mut r = s.at;
        if s.kind == SugKind::Link && d.edit.text[r.end..].starts_with("]]") {
            r.end += 2;
        }
        if s.kind != SugKind::Slash {
            let c = r.start + text.len();
            editor::put(&mut d.edit, r, &text, c);
            return self.changed(&p, tx);
        }
        let Some((_, _, body, how)) = SLASH.iter().find(|x| x.1 == text) else { return };
        editor::put(&mut d.edit, r.clone(), "", r.start);
        match *how {
            "turn" => editor::turn(&mut d.edit, body),
            "date" => d.edit.insert(&today().to_string()),
            "text" => {
                let c = body.find('@');
                let b = body.replacen('@', "", 1);
                let at = r.start;
                d.edit.insert(&b);
                if let Some(c) = c {
                    d.edit.set_caret(at + c);
                }
            }
            "template" => self.act("template", tx),
            x if x.starts_with("tint:") => self.act(x, tx),
            "remind" => self.act("remind", tx),
            "record" => self.act("record", tx),
            "image" => self.pick_file(tx),
            _ => {}
        }
        self.changed(&p, tx);
    }

    fn pick_file(&mut self, tx: &mut Tx) {
        tx.open_file(FileDialogOptions { title: tr("Choose a file").into(), ..Default::default() }, |s: &mut App, r, tx| {
            if let Some(f) = s.picked(r, tx) {
                s.add_files(&[f], tx);
            }
        });
    }

    pub fn add_files(&mut self, fs: &[PathBuf], tx: &mut Tx) {
        let Some(p) = self.note_path() else { return };
        let mut out = String::new();
        for f in fs {
            let inside = self.root.as_ref().and_then(|r| f.strip_prefix(r).ok()).and_then(|x| x.to_str());
            let name = match inside {
                Some(x) => x.to_string(),
                None => {
                    let n = f.file_name().and_then(|x| x.to_str()).unwrap_or("file").to_string();
                    let to = self.free_name(&self.attach_to(&n));
                    self.send(Cmd::Import { from: f.clone(), to: to.clone() });
                    to
                }
            };
            out.push_str(&format!("![[{}]]\n", stem(&name)));
        }
        if let Some(d) = self.docs.get_mut(&p) {
            d.edit.insert(&out);
            self.changed(&p, tx);
        }
    }

    pub fn take_recording(&mut self, note: &str, file: PathBuf, tx: &mut Tx) {
        let name = file.file_name().and_then(|x| x.to_str()).unwrap_or(tr("Recording.wav"));
        let to = self.free_name(&self.attach_to(name));
        self.send(Cmd::Import { from: file, to: to.clone() });
        let link = format!("![[{}]]\n", stem(&to));
        self.change_text(note, |t| format!("{t}{}{link}", if t.is_empty() || t.ends_with('\n') { "" } else { "\n" }), tx);
    }

    pub fn free_name(&self, p: &str) -> String {
        let (b, e) = p.rsplit_once('.').unwrap_or((p, ""));
        let mut q = p.to_string();
        let mut n = 2;
        while self.root.as_ref().is_some_and(|r| r.join(&q).exists()) {
            q = format!("{b} {n}.{e}");
            n += 1;
        }
        q
    }

    pub fn paste(&mut self, p: &str, c: &ClipboardContent, tx: &mut Tx) -> bool {
        let text = c.text().to_string();
        let image = c.image().map(|i| i.png().to_vec());
        let files = c.files().to_vec();
        let html = c.html().map(str::to_string);
        if !files.is_empty() {
            self.add_files(&files, tx);
            return true;
        }
        if text.trim().is_empty()
            && let Some(b) = image
        {
            let to = self.free_name(&self.attach_to(&format!("Pasted {}.png", jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H.%M.%S"))));
            self.send(Cmd::Bytes { path: to.clone(), bytes: b });
            if let Some(d) = self.docs.get_mut(p) {
                d.edit.insert(&format!("![[{}]]\n", stem(&to)));
            }
            self.changed(p, tx);
            return true;
        }
        let Some(d) = self.docs.get_mut(p) else { return false };
        let (a, b) = d.edit.range();
        let in_code = d.mode == Mode::Source || d.sheet.blocks.iter().any(|x| matches!(x.kind, Kind::Code | Kind::Math) && x.at.start < a && a <= x.at.end);
        if in_code {
            return false;
        }
        let one = text.trim();
        let url = !one.contains(char::is_whitespace) && (one.starts_with("http://") || one.starts_with("https://"));
        let new = if a != b && url && !d.edit.text[a..b].contains('\n') {
            Some(format!("[{}]({one})", &d.edit.text[a..b]))
        } else if editor::is_mermaid(&text) {
            Some(block(&d.edit.text, a, &format!("```mermaid\n{}\n```", text.trim_end())))
        } else if editor::is_ascii_art(&text) {
            Some(block(&d.edit.text, a, &format!("```ascii\n{}\n```", text.trim_matches('\n'))))
        } else if let Some(t) = editor::tsv(&text) {
            Some(block(&d.edit.text, a, &t))
        } else {
            html.filter(|h| h.len() < 4_000_000 && !text.contains("](") && !text.contains("```")).and_then(|h| crate::html::to_md(&h)).filter(|m| m.trim() != text.trim())
        };
        let Some(n) = new else { return false };
        d.edit.insert(&n);
        self.changed(p, tx);
        true
    }

    pub fn finder(&mut self, commands: bool, link: Option<Arc<str>>, tx: &mut Tx) {
        self.menu = None;
        self.sug = None;
        self.find = Some(Finder { edit: TextEdit::new(""), names: vec![], files: vec![], inside: vec![], pdfs: vec![], acts: vec![], sel: 0, commands, link_for: link, seq: 0 });
        self.finder_query("");
        tx.focus_when_shown("finder", false);
    }

    pub fn finder_query(&mut self, q: &str) {
        let recent = self.vs().recent;
        let ix = self.ix.clone();
        let Some(f) = &mut self.find else { return };
        f.seq += 1;
        f.sel = 0;
        f.names.clear();
        f.files.clear();
        f.inside.clear();
        f.pdfs.clear();
        f.acts.clear();
        if !f.commands {
            if q.trim().is_empty() {
                f.names = recent.iter().filter_map(|p| ix.ids.get(p.as_str())).map(|i| Found { id: *i, at: None, score: 0 }).take(9).collect();
            } else {
                f.names = find::names(&ix, q, 6);
                if f.link_for.is_none() {
                    let mut v: Vec<_> = ix.files.iter().filter(|p| crate::block::opens(p)).filter_map(|p| find::fuzzy(crate::pad::title(p), q).map(|s| (std::cmp::Reverse(s), p))).collect();
                    v.sort();
                    f.files = v.into_iter().take(4).map(|x| x.1.clone()).collect();
                    let (seq, q, me, pdfs) = (f.seq, q.to_string(), self.me.clone(), self.reader.text.clone());
                    if q.len() > 1
                        && let Some(me) = me
                    {
                        std::thread::spawn(move || {
                            let v = find::search(&ix, &q, 30);
                            let pdfs = crate::reader::hits(&pdfs, &q, 12);
                            me.update(move |s, _| {
                                if let Some(f) = s.find.as_mut().filter(|f| f.seq == seq) {
                                    f.pdfs = pdfs;
                                    f.inside = v.into_iter().filter(|x| !f.names.iter().any(|n| n.id == x.id && x.at.is_none())).collect();
                                }
                            });
                        });
                    }
                }
            }
        }
        let Some(f) = &mut self.find else { return };
        if f.link_for.is_none() && (f.commands || !q.is_empty()) {
            let mut v: Vec<_> = ACTIONS.iter().enumerate().filter_map(|(i, a)| find::fuzzy(crate::lang::tr(a.1), q).map(|s| (s, i))).filter(|x| f.commands || x.0 > 900).collect();
            if !q.is_empty() {
                v.sort_by_key(|x| std::cmp::Reverse(x.0));
            }
            f.acts = v.into_iter().map(|x| x.1).take(if f.commands { 99 } else { 3 }).collect();
        }
    }

    pub fn finder_len(&self) -> usize {
        self.find.as_ref().map_or(0, |f| f.names.len() + f.files.len() + f.inside.len() + f.pdfs.len() + f.acts.len() + (!f.commands && f.link_for.is_none() && !f.edit.text.trim().is_empty()) as usize)
    }

    pub fn finder_pick(&mut self, i: usize, new: bool, tx: &mut Tx) {
        let Some(f) = self.find.take() else { return };
        let q = f.edit.text.trim().to_string();
        let n = f.names.len();
        if let Some(p) = i.checked_sub(n).and_then(|i| f.files.get(i)) {
            return self.open(View::File(p.to_string()), new, tx);
        }
        let i = if i < n { i } else { i - f.files.len() };
        let (a, b, c) = (n, f.inside.len(), f.acts.len());
        if let Some((p, page, _)) = i.checked_sub(a + b).and_then(|i| f.pdfs.get(i)) {
            self.open(View::File(p.to_string()), new, tx);
            return self.reader.jump(p, *page);
        }
        let i = if i < a + b { i } else { i - f.pdfs.len() };
        let ix = self.ix.clone();
        if i < a + b {
            let x = if i < a { &f.names[i] } else { &f.inside[i - a] };
            let p = ix.notes[x.id as usize].path.to_string();
            if let Some(from) = f.link_for {
                self.settle();
                self.send(Cmd::Merge { from: from.to_string(), into: p });
                return;
            }
            self.open(View::Note(p.clone()), new, tx);
            if let Some(at) = x.at {
                self.jump_to(&p, at as usize, tx);
            } else {
                tx.focus_when_shown(format!("edit:{p}"), false);
            }
        } else if i < a + b + c {
            let id = ACTIONS[f.acts[i - a - b]].0;
            self.act(id, tx);
        } else if !q.is_empty() && !f.commands {
            let d = self.new_dir(self.note_path().as_deref().unwrap_or(""));
            self.create(&join(&d, &q), None, tx);
        }
    }

    pub fn finder_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let n = self.finder_len().max(1);
        let Some(f) = &mut self.find else { return false };
        match ev.key {
            Key::Down => f.sel = (f.sel + 1) % n,
            Key::Up => f.sel = (f.sel + n - 1) % n,
            Key::Enter => {
                let i = if ev.mods.shift { n - 1 } else { f.sel };
                self.finder_pick(i, ev.mods.ctrl, tx);
            }
            Key::Escape => self.find = None,
            _ => return false,
        }
        let s = self.find.as_ref().map(|f| f.sel);
        if let Some(s) = s {
            tx.scroll_into_view(format!("hit:{s}"));
        }
        true
    }

    pub fn swap_in(&self) -> Vec<(Arc<Note>, usize)> {
        let q = self.search.text.trim();
        if q.is_empty() {
            return Vec::new();
        }
        self.ix.notes.iter().filter(|n| n.prop("locked") != Some(&Val::Bool(true)) && !lock::sealed(&n.text)).filter_map(|n| Some((n.clone(), find::all(&n.text, q).count())).filter(|x| x.1 > 0)).collect()
    }

    pub fn run_search(&mut self) {
        let q = self.search.text.clone();
        self.hits.clear();
        let plain = !q.split_whitespace().any(|w| w.contains(':') || w.starts_with('-'));
        self.pdf_hits = if plain { crate::reader::hits(&self.reader.text, q.trim_matches('"'), 100) } else { Vec::new() };
        let (ix, me) = (self.ix.clone(), self.me.clone());
        let Some(me) = me else { return };
        std::thread::spawn(move || {
            let v = find::search(&ix, &q, 500);
            me.update(move |s, _| {
                if s.search.text == q {
                    s.hits = v;
                }
            });
        });
    }

    pub fn vim_key(&mut self, p: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let insert = self.vim.mode == vim::Mode::Insert;
        let chord = ev.mods.ctrl || ev.mods.cmd || ev.mods.alt;
        let keys: Vec<vim::Key> = match &ev.key {
            Key::Escape if self.sug.is_none() => vec![vim::Key::Esc],
            _ if insert => return false,
            Key::Command(c) if matches!(c, 'r' | 'd' | 'u') => vec![control(*c)],
            Key::Text(s) if ev.mods.ctrl && matches!(s.to_lowercase().as_str(), "r" | "d" | "u") => s.to_lowercase().chars().map(control).collect(),
            Key::Text(s) if !chord => s.chars().map(vim::Key::Ch).collect(),
            Key::Enter if !chord => vec![vim::Key::Enter],
            Key::Backspace if !chord => vec![vim::Key::Back],
            _ => return false,
        };
        for k in keys {
            self.vim_press(p, k, tx);
        }
        true
    }

    fn vim_press(&mut self, p: &str, key: vim::Key, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p) else { return };
        let body = d.body();
        let sel = (d.edit.anchor.saturating_sub(body), d.edit.focus.saturating_sub(body));
        let old = d.edit.text.clone();
        let out = vim::press(&mut self.vim, &old[body..], sel, key);
        match out.act {
            Some(vim::Act::Undo) => d.edit.undo(),
            Some(vim::Act::Redo) => d.edit.redo(),
            None => d.edit.undo_group(|e| {
                let (was, new) = (&old[body..], out.text.as_str());
                if was != new {
                    let head: usize = was.chars().zip(new.chars()).take_while(|x| x.0 == x.1).map(|x| x.0.len_utf8()).sum();
                    let tail: usize = was[head..].chars().rev().zip(new[head..].chars().rev()).take_while(|x| x.0 == x.1).map(|x| x.0.len_utf8()).sum();
                    e.set_selection(body + head, old.len() - tail);
                    e.insert(&new[head..new.len() - tail]);
                }
                e.set_selection(body + out.anchor, body + out.focus);
            }),
        }
        if d.edit.text == old {
            self.restyle(p);
        } else {
            self.changed(p, tx);
        }
        if self.vim.mode != vim::Mode::Insert {
            self.sug = None;
        }
        self.reveal(p, self.set.typewriter, tx);
    }

    pub fn edit_key(&mut self, p: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        self.hover = None;
        self.hover_seq += 1;
        if self.menu.is_some() && matches!(ev.key, Key::Down | Key::Up | Key::Enter | Key::Escape) {
            return self.key(ev, tx);
        }
        if let Some(s) = &mut self.sug
            && matches!(ev.key, Key::Down | Key::Up | Key::Enter | Key::Tab | Key::Escape)
        {
            let n = s.items.len();
            match ev.key {
                Key::Down => s.sel = (s.sel + 1) % n,
                Key::Up => s.sel = (s.sel + n - 1) % n,
                Key::Enter | Key::Tab => {
                    let i = s.sel;
                    self.take_sug(i, tx);
                }
                _ => self.sug = None,
            }
            if let Some(s) = &self.sug {
                tx.scroll_into_view(format!("sug:{}", s.sel));
            }
            return true;
        }
        let Some(d) = self.docs.get_mut(p) else { return false };
        if d.edit.has_extra_carets() && !ev.mods.alt {
            if ev.key == Key::Escape {
                d.edit.clear_extra_carets();
                self.restyle(p);
                return true;
            }
            return false;
        }
        let plain = !ev.mods.ctrl && !ev.mods.alt && !ev.mods.cmd;
        if plain && d.mode != Mode::Read && !self.set.vim && self.bar.is_none() && !self.focus_mode {
            let (a, b) = d.edit.range();
            let to = match ev.key {
                Key::Escape => editor::unit_at(&d.edit.text, d.edit.focus).map(|u| (u.at.start, u.at.end)),
                Key::Up | Key::Down if ev.mods.shift && a != b && editor::units(&d.edit.text).iter().any(|u| u.at.start == a) && editor::units(&d.edit.text).iter().any(|u| u.at.end == b) => editor::grow(&d.edit.text, a, b, d.edit.focus, ev.key == Key::Down),
                _ => None,
            };
            if let Some((from, to)) = to {
                d.edit.set_selection(from, to);
                self.restyle(p);
                return true;
            }
        }
        let raw = d.sheet.blocks.iter().any(|b| b.kind == Kind::Code && b.at.start < d.edit.focus && d.edit.focus <= b.at.end);
        let done = match &ev.key {
            Key::Enter if plain && !ev.mods.shift && !raw && d.mode == Mode::Write => editor::enter(&mut d.edit),
            Key::Up | Key::Down if ev.mods.alt && !ev.mods.ctrl && !ev.mods.shift && d.mode != Mode::Read => {
                editor::move_block(&mut d.edit, ev.key == Key::Up);
                true
            }
            Key::Tab if plain && ev.mods.shift => editor::outdent(&mut d.edit),
            Key::Tab if plain => {
                if !editor::indent(&mut d.edit) {
                    d.edit.insert("    ");
                }
                true
            }
            Key::Text(s) if plain && !raw => {
                let (a, b) = d.edit.range();
                let next = d.edit.text[b..].chars().next();
                match s.as_str() {
                    ")" | "]" | "`" | "\"" if a == b && next == s.chars().next() => {
                        d.edit.set_caret(a + 1);
                        return true;
                    }
                    "(" | "[" | "*" | "_" | "`" | "=" | "~" | "\"" if a != b => {
                        let e = match s.as_str() {
                            "(" => ")",
                            "[" => "]",
                            x => x,
                        };
                        editor::wrap(&mut d.edit, s, e);
                        true
                    }
                    "(" | "[" if a == b && next.is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']')) => {
                        d.edit.insert(if s == "(" { "()" } else { "[]" });
                        d.edit.set_caret(a + 1);
                        true
                    }
                    _ => false,
                }
            }
            Key::Backspace if plain => {
                let (a, b) = d.edit.range();
                let pair = a == b && a > 0 && ["()", "[]"].iter().any(|x| d.edit.text[a - 1..].starts_with(x)) && d.edit.text.is_char_boundary(a - 1);
                if pair {
                    editor::put(&mut d.edit, a - 1..a + 1, "", a - 1);
                }
                pair
            }
            _ => false,
        };
        if done {
            self.changed(p, tx);
        }
        done
    }

    pub fn keys_for(&self, id: &str) -> String {
        self.set.keys.get(id).cloned().unwrap_or_else(|| ACTIONS.iter().find(|a| a.0 == id).map_or(String::new(), |a| a.3.into()))
    }

    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(Ask::Keys { id }) = &self.ask {
            let id = id.clone();
            if ev.key == Key::Escape {
                self.ask = None;
            } else if let Some(c) = chord(ev) {
                self.set.keys.retain(|_, v| *v != c);
                self.set.keys.insert(id, c);
                self.ask = None;
                self.store();
            }
            return true;
        }
        if self.slides.is_some() {
            return crate::more::slide_key(self, ev);
        }
        if *self.view() == View::Cards && self.menu.is_none() && self.find.is_none() && self.ask.is_none() && crate::more::deck_key(self, ev, tx) {
            return true;
        }
        if self.pad.is_some() && self.menu.is_none() && self.find.is_none() && self.ask.is_none() && crate::pad::key(self, ev, tx) {
            return true;
        }
        if ev.key == Key::Escape {
            if self.menu.take().is_some() || self.find.take().is_some() || self.ask.take().is_some() || self.sug.take().is_some() || self.hover.take().is_some() {
                return true;
            }
            if self.bar.take().is_some() {
                self.set_finds("");
                if let Some(p) = self.note_path() {
                    tx.focus(format!("edit:{p}"), false);
                }
                return true;
            }
            if std::mem::take(&mut self.focus_mode) {
                return true;
            }
            return false;
        }
        if let Some(m) = &mut self.menu {
            let n = m.items.len().max(1);
            match ev.key {
                Key::Down => m.sel = (m.sel + 1) % n,
                Key::Up => m.sel = (m.sel + n - 1) % n,
                Key::Enter => {
                    let a = m.items.get(m.sel).map(|i| i.act.clone());
                    self.menu = None;
                    if let Some(a) = a {
                        self.act(&a, tx);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if self.ask.is_some() {
            let go = ev.key == Key::Enter && matches!(self.ask, Some(Ask::Sure { .. }));
            if go {
                self.answer(tx);
            }
            return go;
        }
        let Some(c) = chord(ev) else { return false };
        if let Some(n) = c.strip_prefix("ctrl+").and_then(|x| x.parse::<usize>().ok()).filter(|n| *n > 0) {
            let i = if n == 9 { self.tabs.len() - 1 } else { n - 1 };
            if i < self.tabs.len() {
                self.settle();
                self.cur = i;
                self.shown(tx);
            }
            return true;
        }
        let Some(id) = ACTIONS.iter().map(|a| a.0).find(|id| self.keys_for(id) == c) else { return false };
        self.act(id, tx);
        true
    }

    pub fn act(&mut self, id: &str, tx: &mut Tx) {
        self.menu = None;
        let (id, arg) = id.split_once(':').unwrap_or((id, ""));
        let path = if arg.is_empty() { self.note_path().map(|p| p.to_string()) } else { Some(arg.to_string()) };
        let me = path.clone().unwrap_or_default();
        match id {
            "find" => self.finder(false, None, tx),
            "commands" => self.finder(true, None, tx),
            "new" => {
                let d = if arg.is_empty() { self.new_dir(&me) } else { arg.trim_end_matches('/').to_string() };
                self.create(&join(&d, "Untitled"), None, tx);
            }
            "db" => crate::grid::act(self, arg, tx),
            "pad" => crate::pad::act(self, arg, tx),
            "new-canvas" => crate::pad::fresh(self, arg, false, tx),
            "new-drawing" => crate::pad::fresh(self, arg, true, tx),
            "new-base" => crate::grid::fresh(self, arg, tx),
            "new-root" => self.create("Untitled", None, tx),
            "new-folder" => self.input(tr("New folder"), tr("Name"), "", &format!("mkdir:{arg}"), tx),
            "publish" => self.input(tr("Publish as a website"), tr("Your domain (optional)"), "", &format!("publish-to:{arg}"), tx),
            "today" => self.daily(today(), tx),
            "search" => self.open(View::Search(arg.into()), false, tx),
            "replace-all" => {
                self.open(View::Search(String::new()), false, tx);
                self.swap = Some(TextEdit::new(""));
            }
            "swap-now" => {
                let (Some(w), f) = (self.swap.take(), self.search.text.trim().to_string()) else { return };
                self.settle();
                let paths = self.swap_in().iter().map(|n| n.0.path.clone()).collect();
                self.send(Cmd::Replace { find: f, with: w.text.clone(), paths });
                self.later(0.5, tx, |s, _| s.run_search());
            }
            "star-search" => {
                let k = format!("?{}", self.search.text.trim());
                let v = self.vs_mut();
                if let Some(i) = v.stars.iter().position(|s| *s == k) {
                    v.stars.remove(i);
                } else {
                    v.stars.push(k);
                }
                self.store();
            }
            "pick-dir" => {
                let on = if arg == "new" { &self.set.new_dir } else { &self.set.attach_dir };
                let tick = |d: &str, ic: String| if on == d { "tick".to_string() } else { ic };
                let mut items = vec![mi(tick("", "inbox".into()), if arg == "new" { tr("Inbox") } else { tr("Top of the vault") }, format!("dir-is:{arg}=")), mi(tick(".", "note".into()), tr("Next to the open note"), format!("dir-is:{arg}=."))];
                items.extend(self.ix.dirs.iter().map(|d| mi(tick(d, self.dir_icon(d)), d, format!("dir-is:{arg}={d}"))));
                items.push(mi("newfolder", tr("Another folder"), format!("dir-ask:{arg}")));
                self.menu = Some(Menu { key: Some(format!("dir-{arg}")), at: [0.0; 4], items, sel: 0 });
            }
            "dir-ask" => self.input(tr("Folder"), tr("Name, such as Files/Pictures"), "", &format!("dir-is:{arg}"), tx),
            "dir-is" => {
                let Some((k, d)) = arg.split_once('=') else { return };
                if k == "new" { self.set.new_dir = d.into() } else { self.set.attach_dir = d.into() }
                self.store();
            }
            "pick-template" => {
                let now = if arg.is_empty() { self.set.template.clone() } else { self.vs().dir_tmpl.get(arg).cloned().unwrap_or_default() };
                let now = now.trim_end_matches(".md").to_string();
                let v = self.templates();
                if v.is_empty() {
                    return self.say(tr("Add notes to a folder called Templates first"), tx);
                }
                let mut items = vec![mi(if now.is_empty() { "tick" } else { "" }, if arg.is_empty() { tr("None") } else { tr("Same as other folders") }, format!("template-is:{arg}="))];
                items.extend(v.iter().map(|n| mi(if n.path.trim_end_matches(".md") == now { "tick" } else { "" }, &self.name_of(n), format!("template-is:{arg}={}", n.path))));
                self.menu = Some(Menu { key: arg.is_empty().then(|| "pick-template".into()), at: [self.mouse[0], self.mouse[1], 1.0, 1.0], items, sel: 0 });
            }
            "template-is" => {
                let Some((d, t)) = arg.rsplit_once('=') else { return };
                if d.is_empty() {
                    self.set.template = t.into();
                } else if t.is_empty() {
                    self.vs_mut().dir_tmpl.remove(d);
                } else {
                    self.vs_mut().dir_tmpl.insert(d.into(), t.into());
                }
                self.store();
            }
            "comments" => {
                self.remarks = match self.remarks {
                    Some(_) => None,
                    None => Some(Default::default()),
                }
            }
            "comment" => crate::comment::on_line(self, tx),
            "capture" => crate::capture::open(self, tx),
            "record" => crate::media::record(self, tx),
            "remind" if !me.is_empty() => self.input(tr("Set a reminder"), tr("When, such as tomorrow 9am"), "", &format!("remind-at:{me}"), tx),
            "find-in" => {
                if self.doc().is_some() {
                    let sel = self.doc().map(|d| d.edit.selected().to_string()).filter(|s| !s.contains('\n')).unwrap_or_default();
                    self.bar = Some(FindBar { edit: TextEdit::new(sel.clone()), with: TextEdit::new(""), cur: 0, open: false });
                    self.set_finds(&sel);
                    tx.focus_when_shown("find-in", false);
                }
            }
            "mode" | "source" | "write" | "read" => {
                if let Some(p) = self.note_path()
                    && let Some(d) = self.docs.get_mut(&p)
                {
                    let to = match id {
                        "source" => Mode::Source,
                        "read" => Mode::Read,
                        "write" => Mode::Write,
                        _ if d.mode == Mode::Read => Mode::Write,
                        _ => Mode::Read,
                    };
                    d.mode = if d.mode == to { Mode::Write } else { to };
                    if d.lock {
                        d.mode = Mode::Read;
                    }
                    self.restyle(&p);
                }
            }
            "close-tab" => self.close_tab(if arg.is_empty() { self.cur } else { arg.parse().unwrap_or(0) }, tx),
            "close-others" => {
                self.settle();
                let keep = arg.parse().unwrap_or(self.cur);
                let mut i = 0;
                self.tabs.retain(|t| {
                    i += 1;
                    t.pin || i - 1 == keep
                });
                self.cur = self.cur.min(self.tabs.len() - 1);
                self.shown(tx);
            }
            "next-tab" | "prev-tab" => {
                self.settle();
                let n = self.tabs.len();
                self.cur = (self.cur + if id == "next-tab" { 1 } else { n - 1 }) % n;
                self.shown(tx);
            }
            "reopen" => {
                if let Some(v) = CLOSED.with_borrow_mut(Vec::pop) {
                    self.open(v, true, tx);
                }
            }
            "pin" => {
                let i = arg.parse().unwrap_or(self.cur);
                self.tabs[i].pin = !self.tabs[i].pin;
                self.store();
            }
            "back" | "forward" => {
                self.settle();
                let t = &mut self.tabs[self.cur];
                let (from, to) = if id == "back" { (&mut t.back, &mut t.fwd) } else { (&mut t.fwd, &mut t.back) };
                if let Some(v) = from.pop() {
                    to.push(std::mem::replace(&mut t.view, v));
                    self.shown(tx);
                }
            }
            "save" => self.flush(),
            "sidebar" if self.narrow.get() => self.drawer = !self.drawer,
            "sidebar" => {
                self.sidebar = !self.sidebar;
                self.set.slim = !self.sidebar;
                self.store();
            }
            "peek" => {
                let mut items = vec![];
                if let Some((up, _)) = arg.rsplit_once('/') {
                    items.push(mi(self.dir_icon(up), stem(up), format!("peek:{up}")));
                }
                items.extend(self.ix.dirs.iter().filter(|d| dir(d) == arg).map(|d| mi(self.dir_icon(d), stem(d), format!("peek:{d}"))));
                items.extend(self.ix.notes.iter().filter(|n| dir(&n.path) == arg).map(|n| mi(self.icon_of(n), &self.name_of(n), format!("open:{}", n.path))));
                if items.is_empty() {
                    items.push(mi("newnote", tr("New note here"), format!("new:{arg}/")));
                }
                self.menu = Some(Menu { key: Some(format!("rail{}", arg.split('/').next().unwrap_or(arg))), at: [0.0; 4], items, sel: 0 });
            }
            "focus" => self.focus_mode = !self.focus_mode,
            "typewriter" => {
                self.set.typewriter = !self.set.typewriter;
                self.store();
            }
            "layout-menu" | "layout-save" | "layout-use" | "layout-drop" | "pop-out" => crate::layout::act(self, id, arg, tx),
            "split" => {
                self.peek = false;
                self.side = if self.side.is_some() && arg.is_empty() { None } else { Some(if arg.is_empty() { self.view().clone() } else { View::Note(arg.into()) }) };
                self.shown(tx);
            }
            "unsplit" => self.side = None,
            "star" => {
                let v = self.vs_mut();
                if let Some(i) = v.stars.iter().position(|s| *s == me) {
                    v.stars.remove(i);
                } else if !me.is_empty() {
                    v.stars.push(me);
                }
                self.store();
            }
            "lock" => {
                if let Some(n) = self.ix.get(&me).cloned() {
                    self.settle();
                    let on = !self.docs.get(&n.path).map_or(n.prop("locked") == Some(&Val::Bool(true)), |d| d.lock);
                    self.set_prop(&n.path, "locked", on.then_some(Val::Bool(true)), tx);
                    if let Some(d) = self.docs.get_mut(&n.path) {
                        d.lock = on;
                        d.mode = if on { Mode::Read } else { Mode::Write };
                    }
                    self.restyle(&me);
                }
            }
            "rename" => {
                if !me.is_empty() {
                    let mut e = TextEdit::new(if vault::is_note(&me) { stem(&me).to_string() } else { me.rsplit('/').next().unwrap_or(&me).to_string() });
                    e.set_selection(0, e.text.len());
                    self.ask = Some(Ask::Text { title: tr("Rename").into(), label: tr("Name").into(), edit: e, act: format!("rename-to:{me}") });
                    tx.focus_when_shown("ask", false);
                }
            }
            "move" => {
                if !me.is_empty() {
                    self.ask = Some(Ask::Move { from: me, edit: TextEdit::new("") });
                    tx.focus_when_shown("ask", false);
                }
            }
            "duplicate" => {
                if let Some(n) = self.ix.get(&me) {
                    let t = self.docs.get(me.as_str()).filter(|d| d.secret.is_none()).map_or(n.text.to_string(), |d| d.edit.text.clone());
                    self.send(Cmd::Create { path: format!("{} copy.md", me.trim_end_matches(".md")), text: t, open: true });
                }
            }
            "merge" => {
                if !me.is_empty() {
                    self.finder(false, Some(me.into()), tx);
                }
            }
            "split-note" => {
                if self.is_sealed(&me) {
                    return self.say(tr("Text from a locked note cannot be moved into a plain one"), tx);
                }
                if let Some(d) = self.doc_mut() {
                    let s = d.edit.selected().to_string();
                    if s.trim().is_empty() {
                        return self.say(tr("Select the text you want to move first"), tx);
                    }
                    let name = clean(&md::plain(s.lines().next().unwrap_or("").trim_start_matches(['#', '-', ' ', '>'])));
                    let name: String = name.chars().take(60).collect();
                    let to = join(dir(&d.path), name.trim());
                    d.edit.insert(&format!("[[{}]]", name.trim()));
                    let p = d.path.clone();
                    self.changed(&p, tx);
                    self.create(&to, Some(s), tx);
                }
            }
            "delete" => {
                if !me.is_empty() {
                    self.settle();
                    self.send(Cmd::Trash(me));
                }
            }
            "undo-move" => match self.undo.pop() {
                Some((a, b)) => {
                    self.settle();
                    self.send(Cmd::Move { from: b, to: a });
                }
                None => self.say(tr("Nothing to undo"), tx),
            },
            "lang" => {
                let mut q = arg.splitn(3, ':');
                let (Some(x), Some(y), Some(rest)) = (q.next().and_then(|x| x.parse::<usize>().ok()), q.next().and_then(|x| x.parse::<usize>().ok()), q.next()) else { return };
                let Some((p, l)) = rest.rsplit_once(':') else { return };
                self.change_text(p, |t| if t.get(x..y).is_some() { format!("{}{l}{}", &t[..x], &t[y..]) } else { t.into() }, tx);
            }
            "versions" if self.is_sealed(&me) => self.say(tr("Locked notes keep no older versions"), tx),
            "versions" => {
                if !me.is_empty() {
                    self.flush();
                    self.send(Cmd::Versions(me.into()));
                }
            }
            "copy-md" | "copy-plain" | "copy-rich" => {
                if let Some(d) = self.docs.get(me.as_str()) {
                    let sel = d.edit.selected();
                    let t = if sel.is_empty() { &d.edit.text[md::front(&d.edit.text)..] } else { sel }.to_string();
                    match id {
                        "copy-md" => tx.copy(t),
                        "copy-plain" => tx.copy(crate::html::plain(&t)),
                        _ => tx.copy_rich(ClipboardContent::new(crate::html::plain(&t)).with_html(crate::html::from_md(&t))),
                    }
                    self.say(tr("Copied"), tx);
                }
            }
            "app-link" => self.copy_app_link(&me, tx),
            "clip" => self.input(tr("Clip a web page"), tr("Address of the page"), "", "clip-now:", tx),
            "clip-now" => self.clip(arg.to_string(), tx),
            "link-new" => self.link_new(arg, tx),
            "plugins" => self.plugin_menu(),
            "plugin-run" => self.run_plugin(arg),
            "plugin-folder" => self.plugin_folder(tx),
            "plugin-allow" => self.allow_plugin(),
            "add-font" => tx.open_file(FileDialogOptions { title: tr("Choose a font file").into(), filters: vec![(tr("Fonts").to_string(), ["ttf", "otf", "ttc"].map(String::from).to_vec())], ..Default::default() }, |s: &mut App, r, _| {
                if let Ok(Some(p)) = r {
                    s.add_fonts(Some(p));
                }
            }),
            "import-file" => tx.open_file(FileDialogOptions { title: tr("Choose an export to import").into(), ..Default::default() }, |s: &mut App, r, tx| {
                if let Ok(Some(p)) = r {
                    s.import(p, tx);
                }
            }),
            "import-folder" => tx.open_folder(FileDialogOptions { title: tr("Choose a folder to import").into(), ..Default::default() }, |s: &mut App, r, tx| {
                if let Some(p) = s.picked(r, tx) {
                    s.import(p, tx);
                }
            }),
            "copy-link" => {
                tx.copy(format!("[[{}]]", self.ix.link_name(&me)));
                self.say(tr("Link copied"), tx);
            }
            "reveal" => {
                if let Some(r) = &self.root {
                    let _ = tx.reveal_path(r.join(&me));
                }
            }
            "template" => {
                let v = self.templates();
                if v.is_empty() {
                    return self.say(tr("Add notes to a folder called Templates first"), tx);
                }
                let items = v.iter().map(|n| mi("", &self.name_of(n), format!("use-template:{}", n.path))).collect();
                self.menu = Some(Menu { key: Some(PALETTE.into()), at: [0.0; 4], items, sel: 0 });
            }
            "use-template" => {
                if let (Some(t), Some(p)) = (self.ix.get(arg).map(|n| n.text.to_string()), self.note_path()) {
                    let t = self.fill(&t, stem(&p));
                    if let Some(d) = self.docs.get_mut(&p) {
                        d.edit.insert(&t);
                    }
                    self.changed(&p, tx);
                }
            }
            "outline" => self.panel = Some("outline"),
            "cover" => crate::cover::choose(self, &me),
            "face" => self.ask = Some(Ask::Face { path: me.into() }),
            "cover-pick" => crate::cover::pick(me, tx),
            "cover-off" => crate::cover::set(self, &me, None, tx),
            "cover-is" | "cover-move" => {
                if let Some((x, p)) = arg.split_once('|') {
                    match id {
                        "cover-is" => crate::cover::set(self, p, Some(x), tx),
                        _ => crate::cover::shift(self, p, x.parse().unwrap_or(0.0), tx),
                    }
                }
            }
            "random" => {
                let n = self.ix.notes.len();
                if n > 0 {
                    let p = self.ix.notes[(vault::now() as usize / 7) % n].path.to_string();
                    self.open(View::Note(p), false, tx);
                }
            }
            "inbox" => self.open(View::Inbox, false, tx),
            "tasks" => self.open(View::Tasks, false, tx),
            "calendar" => self.open(View::Calendar, false, tx),
            "weekly" => crate::more::weekly(self, today(), tx),
            "cards" => {
                crate::more::deal(self);
                self.open(View::Cards, false, tx);
            }
            "slides" => {
                if self.ix.get(&me).is_some() && (self.docs.contains_key(me.as_str()) || !self.is_sealed(&me)) {
                    self.settle();
                    self.slides = Some((me.into(), 0));
                    tx.blur();
                }
            }
            "encrypt" | "password" | "lock-now" | "decrypt" | "decrypt-now" | "empty-trash" | "purge-now" => lock::act(self, id, &me, tx),
            "export-html" | "export-pdf" | "export-docx" if self.is_sealed(&me) => self.say(tr("Remove the password before exporting this note"), tx),
            "export-html" => crate::more::export(self, &me, "html", tx),
            "release-notes" | "release-open" => self.release(id, tx),
            "export-pdf" => crate::more::export(self, &me, "pdf", tx),
            "export-docx" => crate::more::export(self, &me, "docx", tx),
            "graph" => {
                self.graph.around = !arg.is_empty();
                self.graph.note = path.map(Into::into).or(self.graph.note.take());
                self.open(View::Graph, false, tx);
            }
            "starred" => self.open(View::Starred, false, tx),
            "tags" => self.open(View::Tags, false, tx),
            "tag" => self.open(View::Tag(arg.into()), false, tx),
            "props" => self.open(View::Props, false, tx),
            "loose" => self.open(View::Loose, false, tx),
            "trash" => self.open(View::Trash, false, tx),
            "settings" => self.open(View::Settings, false, tx),
            "sync-page" => crate::sync::open_page(self, tx),
            "ai-page" | "ai-ask" | "ai-links" | "ai-summarise" | "ai-rewrite" | "ai-translate" | "ai-prop" | "ai-words" | "ai-meaning" => crate::ai::act(self, id, arg, tx),
            "sync-now" => self.sync_now(),
            "theme-menu" | "theme-use" | "theme-save" | "theme-import" | "theme-export" => crate::skin::act(self, id, arg, tx),
            "open" => self.open(View::Note(arg.into()), false, tx),
            "open-tab" => self.open(View::Note(arg.into()), true, tx),
            "at-side" => self.peek(arg, tx),
            "open-file" => {
                if let Some(r) = &self.root {
                    let _ = tx.open_path(r.join(arg));
                }
            }
            "vault" => tx.open_folder(FileDialogOptions { title: tr("Open a folder of notes").into(), ..Default::default() }, |s: &mut App, r, tx| {
                if let Some(p) = s.picked(r, tx) {
                    s.open_vault(p);
                }
            }),
            "open-vault" => self.open_vault(arg.into()),
            "window" => {
                if let (Ok(exe), Some(r)) = (std::env::current_exe(), &self.root) {
                    let _ = std::process::Command::new(exe).arg(r).spawn();
                }
            }
            "theme" => {
                self.set.mode = if self.th.dark { 1 } else { 2 };
                self.look();
                self.store();
            }
            "mkdir" => {}
            "bold" => self.wrap("**", "**", tx),
            "italic" => self.wrap("*", "*", tx),
            "strike" => self.wrap("~~", "~~", tx),
            "highlight" => self.wrap("==", "==", tx),
            "inline-code" => self.wrap("`", "`", tx),
            "zoom-here" => {
                if let Some(p) = self.note_path() {
                    let d = &self.docs[&p];
                    let at = editor::units(d.text()).into_iter().rfind(|u| u.at.start <= d.edit.focus && (matches!(u.kind, Kind::Head(_)) || u.kind == Kind::Item && d.edit.focus <= u.at.end)).map(|u| u.at.start);
                    match at {
                        Some(at) => self.focus_on(&p, Some(at)),
                        None => self.say(tr("Put the cursor under a heading or on a list item first"), tx),
                    }
                }
            }
            "tint" => self.ask = Some(Ask::Tint { back: arg == "back" }),
            "link" => self.wrap("[[", "]]", tx),
            "turn" => self.edit(tx, |e| editor::turn(e, arg)),
            "tick" => self.edit(tx, |e| {
                let l = editor::line_of(&e.text, e.focus);
                let c = e.focus;
                match md::item(&e.text[l.clone()]) {
                    Some((_, m, Some(s))) => {
                        let at = l.start + m + 1;
                        editor::put(e, at..at + 1, &(editor::next_state(s) as char).to_string(), c);
                    }
                    Some((_, m, None)) => editor::put(e, l.start + m..l.start + m, "[ ] ", c + 4),
                    None => editor::turn(e, "- [ ] "),
                }
            }),
            "divider" => self.edit(tx, |e| {
                let c = e.focus;
                let l = editor::line_of(&e.text, c);
                let blank = e.text[l.clone()].trim().is_empty();
                let above = &e.text[..if blank { l.start } else { l.end }];
                let gap = if blank && (above.is_empty() || above.ends_with("\n\n")) { "" } else if blank { "\n" } else { "\n\n" };
                let new = format!("{gap}---\n");
                let at = if blank { l.clone() } else { l.end..l.end };
                let c = at.start + new.len();
                editor::put(e, at, &new, c);
            }),
            "line-up" => self.edit(tx, |e| editor::move_block(e, true)),
            "line-down" => self.edit(tx, |e| editor::move_block(e, false)),
            "next-match" => {
                if let Some(d) = self.doc_mut() {
                    d.edit.add_next_occurrence();
                }
            }
            "fold" => {
                if let Some(p) = self.note_path() {
                    let at = self.docs[&p].edit.focus;
                    let l = editor::line_of(&self.docs[&p].edit.text, at).start;
                    self.fold(&p, l);
                }
            }
            "untrash" => self.send(Cmd::Untrash(arg.into())),
            "restore" => {
                if let Some(Ask::Versions { path, text, .. }) = self.ask.take() {
                    let base = self.docs.get(&path).map(|d| d.saved.clone()).or_else(|| self.ix.get(&path).map(|n| n.text.clone())).unwrap_or_default();
                    self.save(&path);
                    let base = self.docs.get(&path).map(|d| d.saved.clone()).unwrap_or(base);
                    if let Some(d) = self.docs.get_mut(&path) {
                        let n = d.edit.text.len();
                        d.edit.set_selection(0, n);
                        d.edit.insert(&text);
                        d.edit.set_caret(0);
                        d.saved = text.as_str().into();
                    }
                    self.send(Cmd::Save { path: path.clone(), text, base });
                    self.restyle(&path);
                    self.say(tr("Restored. The version you had is in the history too."), tx);
                }
            }
            "sort" => {
                self.set.sort = arg.into();
                self.tree();
                self.store();
            }
            "toggle-dir" => {
                if !self.open_dirs.remove(arg) {
                    self.open_dirs.insert(arg.into());
                }
                self.tree();
                self.store();
            }
            "icon" => {
                if !me.is_empty() {
                    self.ask = Some(Ask::Icon { path: me.into(), edit: TextEdit::new("") });
                }
            }
            "add-prop" => {
                let mut items: Vec<MenuItem> = Vec::new();
                let have: Vec<String> = self.ix.get(&me).map(|n| n.props.iter().map(|p| p.0.clone()).collect()).unwrap_or_default();
                for k in ["status", "date", "tags", "url", "person"] {
                    if !have.iter().any(|h| h == k) {
                        items.push(mi(prop_icon(k, None), &cap(k), format!("new-prop:{k}")));
                    }
                }
                items.push(mi("other", tr("Something else"), "name-prop"));
                self.menu = Some(Menu { key: Some("add-prop".into()), at: [0.0; 4], items, sel: 0 });
            }
            "name-prop" => self.input(tr("New property"), tr("Name"), "", "new-prop-named", tx),
            "new-prop" => {
                if let Some(p) = self.note_path() {
                    self.prop_edit = Some((p, arg.into(), TextEdit::new(if arg == "date" { today().to_string() } else { String::new() })));
                    tx.focus_when_shown("prop", false);
                }
            }
            "set-prop" => {
                if let (Some(p), Some((k, v))) = (self.note_path(), arg.split_once('=')) {
                    let v = (!v.is_empty()).then(|| Val::parse(v));
                    self.set_prop(&p, k, v, tx);
                }
            }
            "flip-prop" => {
                if let (Some(p), Some((k, v))) = (self.note_path(), arg.split_once('=')) {
                    let mut now = self.ix.get(&p).and_then(|n| n.prop(k)).map(Val::items).unwrap_or_default();
                    match now.iter().position(|x| x == v) {
                        Some(i) => {
                            now.remove(i);
                        }
                        None => now.push(v.trim().into()),
                    }
                    self.set_prop(&p, k, Some(Val::List(now)).filter(|v| !v.items().is_empty()), tx);
                }
            }
            "add-item" => {
                if let Some(p) = self.note_path() {
                    let now = self.ix.get(&p).and_then(|n| n.prop(arg)).map(Val::items).unwrap_or_default();
                    let mut e = TextEdit::new(if now.is_empty() { String::new() } else { format!("{}, ", now.join(", ")) });
                    e.set_caret(e.text.len());
                    self.prop_edit = Some((p, arg.into(), e));
                    tx.focus_when_shown("prop", false);
                }
            }
            "tag-rename" => {
                let a = arg.to_string();
                self.input(tr("Rename tag"), tr("Tag"), &a, &format!("tag-to:{a}"), tx);
            }
            "colour" => self.ask = Some(Ask::Colour { key: arg.to_lowercase() }),
            "tag-pin" => {
                let v = self.vs_mut();
                if let Some(i) = v.tag_pins.iter().position(|t| t == arg) {
                    v.tag_pins.remove(i);
                } else {
                    v.tag_pins.push(arg.into());
                }
                self.store();
            }
            "prop-rename" => {
                let a = arg.to_string();
                self.input(tr("Rename property"), tr("Name"), &a, &format!("prop-to:{a}"), tx);
            }
            "prop-type" => {
                if let Some((kind, key)) = arg.split_once(':') {
                    self.settle();
                    self.send(Cmd::Retype { key: key.into(), kind: kind.into() });
                }
            }
            "prop-drop" => self.send(Cmd::Prop { old: arg.into(), new: None }),
            _ => {}
        }
    }

    fn edit(&mut self, tx: &mut Tx, f: impl FnOnce(&mut TextEdit)) {
        let Some(p) = self.note_path() else { return };
        let Some(d) = self.docs.get_mut(&p).filter(|d| d.mode != Mode::Read) else { return };
        f(&mut d.edit);
        self.changed(&p, tx);
        tx.focus(format!("edit:{p}"), false);
    }

    fn wrap(&mut self, a: &str, b: &str, tx: &mut Tx) {
        self.edit(tx, |e| editor::wrap(e, a, b));
    }

    pub fn input(&mut self, title: &str, label: &str, val: &str, act: &str, tx: &mut Tx) {
        let mut edit = TextEdit::new(val);
        edit.set_selection(0, val.len());
        self.ask = Some(Ask::Text { title: title.into(), label: label.into(), edit, act: act.into() });
        tx.focus_when_shown("ask", false);
    }

    pub fn answer(&mut self, tx: &mut Tx) {
        match self.ask.take() {
            Some(Ask::Text { edit, act, .. }) => {
                let v = edit.text.trim().to_string();
                let (id, arg) = act.split_once(':').unwrap_or((&act, ""));
                if v.is_empty() && id != "publish-to" && !arg.starts_with("prefix|") && !arg.starts_with("formhelp|") {
                    return;
                }
                match id {
                    "db" => crate::grid::answer(self, arg, &v, tx),
                    "publish-to" => crate::publish::choose(self, arg.to_string(), v, tx),
                    "remind-at" => crate::remind::set(self, arg, &v, tx),
                    "layout-name" => self.act(&format!("layout-save:{v}"), tx),
                    "theme-name" => self.act(&format!("theme-save:{v}"), tx),
                    "ai-lang" => self.act(&format!("ai-translate:{v}"), tx),
                    "ai-fill" => self.act(&format!("ai-prop:{v}"), tx),
                    "pad" => crate::pad::answer(self, arg, &v, tx),
                    "mkdir" => {
                        let p = join(arg, &clean(&v));
                        self.open_dirs.insert(p.clone());
                        self.send(Cmd::Mkdir(p));
                    }
                    "rename-to" => {
                        let n = clean(&v);
                        let to = join(dir(arg), &if vault::is_note(arg) { format!("{n}.md") } else { n });
                        self.move_to(arg, &to);
                    }
                    "clip-now" => self.clip(v, tx),
                    "new-prop-named" => self.act(&format!("new-prop:{v}"), tx),
                    "dir-is" => {
                        let d = v.split('/').map(clean).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("/");
                        self.act(&format!("dir-is:{arg}={d}"), tx);
                    }
                    "tag-to" => {
                        self.settle();
                        self.send(Cmd::Tag { old: arg.into(), new: v.trim_start_matches('#').replace(' ', "-") });
                        self.open(View::Tags, false, tx);
                    }
                    "prop-to" => {
                        self.settle();
                        self.send(Cmd::Prop { old: arg.into(), new: Some(v) });
                    }
                    _ => {}
                }
            }
            Some(Ask::Sure { act, .. }) => self.act(&act, tx),
            Some(Ask::Password { path, change, one, two, .. }) => lock::answer(self, path, change, one, two, tx),
            Some(Ask::Relate { path, key, from, edit }) => {
                if let Some(x) = crate::rel::found(self, &path, &key, &from, &edit.text).first() {
                    let to = x.0.clone();
                    crate::rel::toggle(self, &path, &key, &to, tx);
                }
                crate::rel::pick(self, &path, &key, &from, tx);
            }
            Some(Ask::Move { from, edit }) => {
                let q = edit.text.clone();
                if let Some(d) = self.dirs_like(&q).first().cloned() {
                    self.move_to(&from, &join(&d, from.rsplit('/').next().unwrap_or(&from)));
                }
            }
            x => self.ask = x,
        }
    }

    pub fn dirs_like(&self, q: &str) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        if q.is_empty() || find::has("inbox", q) {
            v.push(String::new());
        }
        v.extend(self.ix.dirs.iter().filter(|d| find::fuzzy(d, q).is_some()).map(|d| d.to_string()));
        v.truncate(40);
        v
    }

    pub fn move_to(&mut self, from: &str, to: &str) {
        if from != to {
            self.settle();
            self.undo.push((from.into(), to.into()));
            self.send(Cmd::Move { from: from.into(), to: to.into() });
        }
    }

    pub fn api_sync(&mut self) {
        if !self.set.api {
            if let Some((port, stop)) = self.api.take() {
                stop.store(true, Ordering::Relaxed);
                let _ = std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port));
            }
            return;
        }
        self.api_error = None;
        let Some(me) = self.me.clone().filter(|_| self.api.is_none()) else { return };
        let port = std::env::var("MIKE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(server::PORT);
        match server::listen(port).and_then(|l| Ok((l, server::key()?))) {
            Ok((l, key)) => {
                let stop = Arc::new(AtomicBool::new(false));
                self.api = Some((port, stop.clone()));
                std::thread::spawn(move || {
                    server::serve(l, key, stop, move |op: &str, args: &serde_json::Value| {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (op, args) = (op.to_string(), args.clone());
                        me.update(move |a: &mut App, ui| drop(tx.send(a.api_run(&op, &args, ui))));
                        rx.recv_timeout(Duration::from_secs(10)).map_err(|_| tr("Mike did not answer in time.").to_string())?
                    });
                });
            }
            Err(e) => {
                self.set.api = false;
                self.api_error = Some(e);
            }
        }
    }

    pub fn api_run(&mut self, op: &str, args: &serde_json::Value, tx: &mut Tx) -> Result<serde_json::Value, String> {
        if self.root.is_none() {
            return Err(tr("Open a folder of notes in Mike first.").into());
        }
        let (value, write) = api::call(&self.ix, op, args)?;
        if let Some(w) = write {
            self.apply(w, tx);
        }
        Ok(value)
    }

    pub fn apply(&mut self, w: api::Write, tx: &mut Tx) {
        match w.how {
            api::How::New => self.send(Cmd::Create { path: w.path, text: w.text, open: false }),
            how => self.change_text(&w.path, |old| if how == api::How::Append { api::appended(old, &w.text) } else { w.text.clone() }, tx),
        }
    }

    pub fn import(&mut self, from: PathBuf, tx: &mut Tx) {
        let Some(me) = self.me.clone().filter(|_| self.root.is_some()) else { return };
        let (ix, cmd) = (self.ix.clone(), self.tx.clone());
        self.say(tr("Importing"), tx);
        std::thread::spawn(move || {
            let done = import::run(&from, |d| ix.dirs.iter().any(|x| x.eq_ignore_ascii_case(d)), &cmd);
            me.update(move |a: &mut App, tx| match done {
                Ok((n, into)) => a.say(trf("Imported {} into {}", &[&trn(n, "{} note", "{} notes"), &into]), tx),
                Err(e) => a.say(e, tx),
            });
        });
    }

    pub fn open_vault(&mut self, p: PathBuf) {
        self.finish();
        self.loading = true;
        self.send(Cmd::Open(p));
    }

    pub fn set_prop(&mut self, p: &str, k: &str, v: Option<Val>, tx: &mut Tx) {
        let mut changed = false;
        self.change_text(
            p,
            |t| {
                let held = |t: &str| note::props(t).into_iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
                let new = note::set_prop(t, k, v.as_ref());
                changed = held(t) != held(&new);
                new
            },
            tx,
        );
        if let Some(v) = v.filter(|_| changed) {
            crate::rules::apply(self, p, k, &v, tx);
        }
    }

    pub fn change_text(&mut self, p: &str, f: impl FnOnce(&str) -> String, tx: &mut Tx) {
        if !self.ensure(p) {
            if self.is_sealed(p) {
                self.say(tr("Unlock the note first"), tx);
            }
            return;
        }
        let Some(d) = self.docs.get_mut(p) else { return };
        let new = f(&d.edit.text);
        let old = &d.edit.text;
        if new == *old {
            return;
        }
        let a = old.bytes().zip(new.bytes()).take_while(|(x, y)| x == y).count();
        let a = (0..=a).rev().find(|i| old.is_char_boundary(*i) && new.is_char_boundary(*i)).unwrap_or(0);
        let mut z = old[a..].bytes().rev().zip(new[a..].bytes().rev()).take_while(|(x, y)| x == y).count();
        while !old.is_char_boundary(old.len() - z) || !new.is_char_boundary(new.len() - z) {
            z -= 1;
        }
        let r = a..old.len() - z;
        let ins = new[a..new.len() - z].to_string();
        let c = d.edit.focus;
        let c = if c >= r.end { c - r.len() + ins.len() } else { c.min(a) };
        editor::put(&mut d.edit, r, &ins, c);
        self.changed(p, tx);
        self.sug = None;
        self.save(p);
    }

    pub fn toggle_task(&mut self, p: &str, at: usize, tx: &mut Tx) {
        self.change_text(
            p,
            |t| {
                let Some(c) = t.as_bytes().get(at).copied().filter(|_| at > 0 && t.as_bytes()[at - 1] == b'[' && t.as_bytes().get(at + 1) == Some(&b']')) else { return t.to_string() };
                let mut o = t.to_string();
                let on = editor::next_state(c) == b'x';
                o.replace_range(at..at + 1, if on { "x" } else { " " });
                let l = editor::line_of(&o, at);
                let line = o[l.clone()].to_string();
                if on
                    && let (Some(i), Some(d)) = (line.find("🔁"), note::date_in(&line))
                    && let Some(n) = repeat(&line[i + 4..], d)
                {
                    let next = line.replacen("[x]", "[ ]", 1).replace(d, &n);
                    o.insert_str(l.start, &format!("{next}\n"));
                }
                o
            },
            tx,
        );
    }

    pub fn drag_block(&mut self, p: &str, at: usize, d: &mut rune::Drag, tx: &mut Tx) {
        use rune::Phase::*;
        let Some(doc) = self.docs.get(p) else { return };
        let us = editor::units(doc.text());
        let y = self.tops.get(&at).map_or(0.0, |t| t + d.dy);
        let to = us.iter().find(|u| self.tops.get(&u.at.start).is_some_and(|t| t + 12.0 > y)).map_or(doc.text().len(), |u| u.at.start);
        let shift = if us.iter().any(|u| u.at.start == at && u.kind == Kind::Item) { (d.dx / 28.0).round() as i32 } else { 0 };
        let moved = d.dx.hypot(d.dy) > 4.0;
        match d.phase {
            Down => {}
            Move => self.grab = moved.then_some((at, to, shift)),
            _ if moved => {
                self.grab = None;
                let Some((text, _)) = editor::move_unit(doc.text(), at, to, shift) else { return };
                if let Some(doc) = self.docs.get_mut(p) {
                    let end = doc.edit.text.len();
                    editor::put(&mut doc.edit, 0..end, &text, at);
                    doc.folded.clear();
                    doc.only = None;
                    self.changed(p, tx);
                }
            }
            _ => self.pick_block(p, at, tx),
        }
    }

    fn pick_block(&mut self, p: &str, at: usize, tx: &mut Tx) {
        let Some(d) = self.docs.get_mut(p).filter(|d| d.mode != Mode::Read) else { return };
        let Some(u) = editor::unit_at(&d.edit.text, at) else { return };
        d.edit.set_selection(u.at.start, u.at.end);
        d.focused = true;
        self.restyle(p);
        tx.focus(format!("edit:{p}"), false);
    }

    pub fn inline_done(&mut self, tx: &mut Tx) {
        let Some((p, at, was, new)) = self.inline.take().filter(|x| x.2 != x.3.text) else { return };
        self.change_text(&p, |t| {
            let here = if t.get(at..at + was.len()) == Some(&*was) { Some(at) } else { t.find(&*was) };
            here.map_or_else(|| t.into(), |i| format!("{}{}{}", &t[..i], new.text, &t[i + was.len()..]))
        }, tx);
    }

    fn hand_key(&self, n: &Note) -> (i64, String) {
        let o = n.prop("order").and_then(|v| if let Val::Num(n) = v { Some((*n * 1000.0) as i64) } else { None });
        (o.unwrap_or(i64::MAX), self.name_of(n).to_lowercase())
    }

    pub fn arrange(&mut self, from: &str, before: &str, tx: &mut Tx) {
        let mut ns: Vec<_> = self.ix.notes.iter().filter(|n| dir(&n.path) == dir(before)).collect();
        ns.sort_by_cached_key(|n| self.hand_key(n));
        let Some(i) = ns.iter().position(|n| *n.path == *from) else { return };
        let moved = ns.remove(i);
        let Some(to) = ns.iter().position(|n| *n.path == *before) else { return };
        ns.insert(to, moved);
        let todo: Vec<_> = ns.iter().enumerate().map(|(i, n)| (n.path.clone(), Val::Num(i as f64 + 1.0), n.prop("order").cloned())).filter(|x| x.2.as_ref() != Some(&x.1)).collect();
        for (p, v, _) in todo {
            self.set_prop(&p, "order", Some(v), tx);
        }
    }

    pub fn focus_on(&mut self, p: &str, at: Option<usize>) {
        if let Some(d) = self.docs.get_mut(p) {
            d.only = at;
            if let Some(at) = at {
                d.edit.set_caret(at);
            }
            self.restyle(p);
        }
    }

    pub fn fold(&mut self, p: &str, at: usize) {
        if let Some(d) = self.docs.get_mut(p) {
            if let Some(i) = d.folded.iter().position(|x| *x == at) {
                d.folded.remove(i);
            } else {
                d.folded.push(at);
            }
            self.restyle(p);
        }
    }

    pub fn set_finds(&mut self, q: &str) {
        let Some(p) = self.note_path() else { return };
        if let Some(d) = self.docs.get_mut(&p) {
            d.finds = if q.is_empty() { vec![] } else { find::all(&d.edit.text, q).map(|i| i..i + q.len()).take(5000).collect() };
        }
        self.restyle(&p);
    }

    pub fn find_step(&mut self, back: bool, tx: &mut Tx) {
        let Some(p) = self.note_path() else { return };
        let (Some(b), Some(d)) = (&mut self.bar, self.docs.get_mut(&p)) else { return };
        let n = d.finds.len();
        if n == 0 {
            return;
        }
        b.cur = (b.cur + if back { n - 1 } else { 1 }) % n;
        let r = d.finds[b.cur].clone();
        d.edit.set_selection(r.start, r.end);
        tx.read_reveal_caret(format!("edit:{p}"), |_: &mut App, _, _| {});
    }

    pub fn replace_in(&mut self, all: bool, tx: &mut Tx) {
        let Some(p) = self.note_path() else { return };
        let Some(b) = &self.bar else { return };
        let (q, w, cur) = (b.edit.text.clone(), b.with.text.clone(), b.cur);
        if let Some(d) = self.docs.get_mut(&p) {
            if all {
                let t = vault::replace_ci(&d.edit.text, &q, &w);
                let n = d.edit.text.len();
                d.edit.set_selection(0, n);
                d.edit.insert(&t);
            } else if let Some(r) = d.finds.get(cur).cloned() {
                d.edit.set_selection(r.start, r.end);
                d.edit.insert(&w);
            }
        }
        self.changed(&p, tx);
        self.set_finds(&q);
    }

    pub fn tex(&self, s: &str, size: f32) -> Option<crate::tex::Pic> {
        let key = format!("{}{size}{s}", self.th.dark as u8);
        if let Some(v) = self.maths.borrow().get(&key) {
            return v.clone().flatten();
        }
        let (t, big) = crate::tex::raw(s)?;
        let src = if big { t.to_string() } else { format!("\\textstyle {t}") };
        let me = self.me.clone()?;
        self.maths.borrow_mut().insert(key.clone(), None);
        crate::tex::ASKED.with_borrow_mut(|q| q.get_or_insert_with(|| crate::tex::start(me)).send(crate::tex::Job { key, src, size: size * 1.1, ink: self.th.text })).ok()?;
        None
    }

    pub fn small(&self, src: &str) -> Option<Image> {
        let k = format!("icon:{src}");
        if let Some(i) = self.image_map.borrow().get(k.as_str()) {
            return Some(i.clone());
        }
        self.ix.files.iter().find(|f| ***f == *src)?;
        let i = self.images.as_ref()?.file_resized(self.root.as_ref()?.join(src), [64.0, 64.0], 2.0, rune::SurfaceFit::Fill);
        self.image_map.borrow_mut().insert(k.as_str().into(), i.clone());
        Some(i)
    }

    pub fn pics(&self) -> Vec<String> {
        let own = self.set.vaults.get(&self.vkey()).into_iter().flat_map(|v| v.dir_looks.values().cloned());
        let mut v: Vec<String> = self.ix.notes.iter().map(|n| n.icon()).chain(own).filter(|i| is_pic(i)).collect();
        v.sort();
        v.dedup();
        v.truncate(24);
        v
    }

    pub fn upload_icon(&mut self, p: String, tx: &mut Tx) {
        let filters = vec![(tr("Pictures").to_string(), PICS.iter().map(|x| x.to_string()).collect())];
        tx.open_file(FileDialogOptions { title: tr("Choose a picture").into(), filters, ..Default::default() }, move |s: &mut App, r, tx| {
            let Some(f) = s.picked(r, tx) else { return };
            let Some(to) = s.take_picture(&f, tx) else { return };
            s.ask = None;
            s.set_icon(&p, Some(&to), tx);
        });
    }

    pub fn image(&self, src: &str) -> Option<Image> {
        let c = self.images.as_ref()?;
        if let Some(i) = self.image_map.borrow().get(src) {
            return Some(i.clone());
        }
        let i = if src.starts_with("https://") || src.starts_with("http://") {
            if !self.set.web {
                return None;
            }
            let u = src.to_string();
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&vault::hash(src).to_le_bytes());
            key[8..16].copy_from_slice(&(src.len() as u64).to_le_bytes());
            c.fetch_keyed(key, move |_| crate::web::bytes(&u, 12_000_000).map(Into::into).map_err(rune::ImageError))
        } else {
            c.file_resized(self.root.as_ref()?.join(src), [900.0, 900.0], 2.0, rune::SurfaceFit::Fit)
        };
        self.image_map.borrow_mut().insert(src.into(), i.clone());
        Some(i)
    }

    pub fn point(&mut self, from: &str, id: Option<&str>, rect: Option<[f32; 4]>, tx: &mut Tx) {
        self.hover_seq += 1;
        let n = self.hover_seq;
        match (id, rect) {
            (Some(id), Some(rect)) => {
                if self.hover.as_ref().is_some_and(|h| h.id == id) {
                    return;
                }
                let h = Hover { id: id.into(), from: from.into(), rect, shown: false, inside: false };
                self.later(0.3, tx, move |s, tx| {
                    if s.hover_seq == n {
                        s.hover = Some(Hover { shown: true, ..h });
                        s.hover_load(tx);
                    }
                });
            }
            _ => self.later(0.25, tx, move |s, _| {
                if s.hover_seq == n && s.hover.as_ref().is_some_and(|h| !h.inside) {
                    s.hover = None;
                }
            }),
        }
    }

    fn hover_load(&mut self, tx: &mut Tx) {
        let Some(u) = self.hover.as_ref().and_then(|h| h.id.strip_prefix("u:")).map(str::to_string) else { return };
        self.card(&u, tx);
    }

    pub fn card(&mut self, u: &str, _tx: &mut Tx) {
        if !self.set.web || self.cards.contains_key(u) || !u.starts_with("http") {
            return;
        }
        self.cards.insert(u.into(), None);
        let (Some(me), u) = (self.me.clone(), u.to_string()) else { return };
        std::thread::spawn(move || {
            let c = crate::web::card(&u);
            me.update(move |s, _| {
                s.cards.insert(u, Some(c));
            });
        });
    }
}

thread_local! {
    static CLOSED: std::cell::RefCell<Vec<View>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn block(t: &str, a: usize, s: &str) -> String {
    let pre = if a == 0 || t[..a].ends_with('\n') { "" } else { "\n" };
    format!("{pre}{}\n", s.trim_end())
}

pub fn clean(s: &str) -> String {
    let s: String = s.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n' | '#' | '^' | '[' | ']') { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches('.').trim().to_string()
}

pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

const NOTE_ICONS: &[(&str, &[&str])] = &[
    ("p-leaf", &["garden", "plants", "plant", "nature"]),
    ("p-music", &["music", "song", "songs", "playlist"]),
    ("p-cart", &["shopping", "shop", "groceries", "buy"]),
    ("p-key", &["keys", "access", "rent"]),
    ("p-plane", &["travel", "trip", "flight", "flights"]),
    ("p-heart", &["health", "love", "wedding"]),
    ("p-bulb", &["idea", "ideas", "thought", "thoughts"]),
    ("p-briefcase", &["work", "job", "office", "client"]),
    ("p-camera", &["photo", "photos", "camera"]),
    ("p-ticket", &["event", "events", "concert", "tickets"]),
    ("p-clock", &["time", "schedule", "plan"]),
    ("p-wave", &["notes", "log"]),
    ("p-gift", &["gift", "gifts", "birthday"]),
    ("p-paw", &["dog", "cat", "pet", "pets"]),
    ("p-umbrella", &["insurance", "weather"]),
    ("p-anchor", &["goals", "principles"]),
    ("p-budget", &["budget", "money", "tax", "costs"]),
    ("p-call", &["call", "calls", "phone"]),
    ("p-quotes", &["quotes", "invoice", "receipt"]),
    ("p-library", &["books", "reading"]),
    ("p-shelves", &["shelf", "shelves", "storage"]),
    ("p-recipes", &["food", "diet", "fruit"]),
    ("p-dal", &["recipe", "soup", "bread", "dinner"]),
    ("p-mountain", &["hike", "mountain"]),
    ("p-systems", &["system", "systems", "process"]),
    ("p-design", &["coffee", "design"]),
    ("p-flag", &["milestone", "launch"]),
    ("p-desk", &["desk", "room"]),
    ("p-film", &["film", "films", "movie", "movies"]),
    ("p-daily", &["daily", "journal", "diary", "meeting"]),
    ("p-van", &["van", "car", "delivery"]),
    ("p-house", &["house", "home", "flat"]),
];

const DIR_ICONS: &[(&str, &[&str])] = &[
    ("f-attach", &["attachments", "attachment", "assets", "files"]),
    ("f-daily", &["daily", "days", "calendar", "weekly"]),
    ("f-people", &["people", "contacts", "team", "crm"]),
    ("f-projects", &["projects", "project"]),
    ("f-reading", &["reading", "books", "library", "articles"]),
    ("f-recipes", &["recipes", "food", "cooking"]),
    ("f-templates", &["templates", "template"]),
    ("f-archive", &["archive", "archived", "old"]),
    ("f-work", &["work", "clients", "job", "office"]),
    ("f-ideas", &["ideas", "thoughts", "zettelkasten"]),
    ("f-money", &["money", "finance", "budget", "taxes"]),
    ("f-travel", &["travel", "trips"]),
    ("f-health", &["health", "fitness"]),
    ("f-home", &["home", "house", "family"]),
    ("f-music", &["music"]),
    ("f-code", &["code", "dev", "tech", "programming"]),
    ("f-school", &["school", "study", "courses", "university", "classes"]),
    ("f-paper", &["paperwork", "documents", "docs", "meetings"]),
    ("f-journal", &["journal", "diary"]),
    ("f-photos", &["photos", "images", "pictures", "media"]),
    ("f-one", &[]),
    ("f-two", &[]),
    ("f-three", &[]),
    ("f-four", &[]),
    ("f-five", &[]),
    ("f-six", &[]),
    ("f-seven", &[]),
    ("f-eight", &[]),
];

pub const PICS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];

pub fn is_pic(n: &str) -> bool {
    n.rsplit_once('.').is_some_and(|(b, e)| !b.is_empty() && PICS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn prop_icon(k: &str, v: Option<&Val>) -> &'static str {
    let l = k.to_lowercase();
    let v = v.map(Val::show).unwrap_or_default();
    match l.as_str() {
        "status" => "status",
        "tags" | "tag" => "tags",
        "due" | "deadline" => "deadline",
        "person" | "author" | "owner" => "person",
        "people" => "people",
        "url" | "link" | "source" | "website" => "web-link",
        "icon" => "image",
        _ if note::date_in(&v).is_some() || l.contains("date") => "date",
        _ if v.starts_with("[[") => "link",
        _ => "shelf",
    }
}

pub fn moment(z: &jiff::ZonedDateTime, f: &str) -> String {
    let mut o = String::new();
    let mut s = f;
    while !s.is_empty() {
        if let Some(e) = s.strip_prefix('[').and_then(|x| x.find(']')) {
            o.push_str(&s[1..1 + e]);
            s = &s[e + 2..];
            continue;
        }
        let toks = [
            ("YYYY", "%Y"), ("YY", "%y"), ("MMMM", "%B"), ("MMM", "%b"), ("MM", "%m"), ("M", "%-m"), ("dddd", "%A"), ("ddd", "%a"), ("DD", "%d"), ("D", "%-d"), ("HH", "%H"), ("H", "%-H"), ("hh", "%I"), ("h", "%-I"), ("mm", "%M"), ("ss", "%S"), ("A", "%p"),
            ("a", "%P"), ("gggg", "%G"), ("GGGG", "%G"), ("ww", "%V"), ("WW", "%V"),
        ];
        if let Some((t, j)) = toks.iter().find(|t| s.starts_with(t.0)) {
            o.push_str(&z.strftime(j).to_string());
            s = &s[t.len()..];
        } else {
            let c = s.chars().next().unwrap();
            o.push(c);
            s = &s[c.len_utf8()..];
        }
    }
    o
}

fn repeat(rule: &str, date: &str) -> Option<String> {
    let d: jiff::civil::Date = date.parse().ok()?;
    let r = rule.to_lowercase();
    let n = r.split_whitespace().find_map(|w| w.parse::<i64>().ok()).unwrap_or(1);
    let s = jiff::Span::new();
    let s = if r.contains("day") {
        s.try_days(n)
    } else if r.contains("week") {
        s.try_weeks(n)
    } else if r.contains("month") {
        s.try_months(n)
    } else if r.contains("year") {
        s.try_years(n)
    } else {
        return None;
    };
    d.checked_add(s.ok()?).ok().map(|d| d.to_string())
}

pub fn chord(ev: &KeyEvent) -> Option<String> {
    let m = &ev.mods;
    let k = match &ev.key {
        Key::Command(c) => c.to_lowercase().to_string(),
        Key::Text(s) if m.ctrl || m.alt || m.cmd => s.to_lowercase(),
        Key::Enter => "enter".into(),
        Key::Tab => "tab".into(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        Key::Up => "up".into(),
        Key::Down => "down".into(),
        Key::Function(n) => format!("f{n}"),
        _ => return None,
    };
    let cmd = m.ctrl || m.cmd || matches!(ev.key, Key::Command(_));
    let fk = matches!(ev.key, Key::Function(_));
    if !cmd && !m.alt && !fk {
        return None;
    }
    Some(format!("{}{}{}{k}", if cmd { "ctrl+" } else { "" }, if m.alt { "alt+" } else { "" }, if m.shift { "shift+" } else { "" }))
}

impl App {
    pub fn load_fonts(&mut self) {
        if self.font_list.is_empty() {
            let out = std::process::Command::new("fc-list").args([":", "family"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let mut v: Vec<String> = out.lines().filter_map(|l| l.split(',').next()).map(|s| s.replace('\\', "")).chain(BUILT_IN.map(String::from)).chain(self.added_fonts.iter().cloned()).filter(|s| !s.is_empty() && !s.starts_with('.') && !s.starts_with("Noto Sans ") && s != "Mike Glyphs").collect();
            v.sort_by_key(|s| s.to_lowercase());
            v.dedup();
            self.font_list = v;
        }
    }

    pub fn add_fonts(&mut self, pick: Option<PathBuf>) {
        let Some(me) = self.me.clone() else { return };
        std::thread::spawn(move || {
            let dir = vault::data_dir().join("fonts");
            let files = match &pick {
                Some(f) => vec![f.clone()],
                None => std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default(),
            };
            let read: Vec<(PathBuf, std::io::Result<Vec<u8>>)> = files.into_iter().map(|f| (f.clone(), std::fs::read(&f))).collect();
            me.update(move |s, tx| {
                for (f, bytes) in read {
                    let names = bytes.as_ref().map(|b| tx.add_font(b.clone())).unwrap_or_default();
                    if pick.is_some() {
                        match (names.first(), bytes) {
                            (Some(n), Ok(b)) => {
                                s.say(trf("Added {}", &[&n]), tx);
                                let to = dir.join(f.file_name().unwrap_or_default());
                                std::thread::spawn(move || std::fs::create_dir_all(to.parent().unwrap_or(&to)).and_then(|_| std::fs::write(&to, b)));
                            }
                            _ => s.say(tr("That file is not a font"), tx),
                        }
                    }
                    s.added_fonts.extend(names);
                }
                s.font_list.clear();
            });
        });
    }

    pub fn pick_font(&mut self, i: usize, name: &str, tx: &mut Tx) {
        let n = name.to_string();
        match i {
            0 => self.set.ui_font = n,
            1 => self.set.head_font = n,
            2 => self.set.note_font = n,
            _ => self.set.code_font = n,
        }
        self.ask = None;
        self.fonts_changed(tx);
    }

    pub fn copy_picture(&mut self, src: &str, tx: &mut Tx) {
        let Some(p) = crate::block::svg(self, src).and_then(|s| crate::bits::svg(s.as_bytes())) else { return self.say(tr("This diagram cannot be copied"), tx) };
        tx.copy_formats(rune::ClipboardOffer::new().mime("image/png", p.data));
        self.say(tr("Picture copied"), tx);
    }

    pub fn save_svg(&mut self, src: &str, tx: &mut Tx) {
        let Some(s) = crate::block::svg(self, src) else { return self.say(tr("This diagram cannot be saved"), tx) };
        tx.save_file(FileDialogOptions { title: tr("Save diagram").into(), ..Default::default() }, move |a: &mut App, r, tx| {
            if let Some(p) = a.picked(r, tx) {
                let p = if p.extension().is_none() { p.with_extension("svg") } else { p };
                match std::fs::write(&p, s) {
                    Ok(_) => a.say(tr("Diagram saved"), tx),
                    Err(e) => a.say(trf("Could not save the diagram. {}", &[&e]), tx),
                }
            }
        });
    }

    pub fn tint(&mut self, back: bool, to: Option<&str>, tx: &mut Tx) {
        self.ask = None;
        self.edit(tx, |e| editor::colour(e, back, to));
    }

    pub fn set_colour(&mut self, key: &str, colour: Option<&str>, tx: &mut Tx) {
        self.ask = None;
        let c = &mut self.vs_mut().colours;
        match colour {
            Some(x) => c.insert(key.into(), x.into()),
            None => c.remove(key),
        };
        self.store();
        for p in self.docs.keys().cloned().collect::<Vec<_>>() {
            self.restyle(&p);
        }
        tx.request_poll();
    }

    pub fn set_icon(&mut self, p: &str, v: Option<&str>, tx: &mut Tx) {
        if vault::is_note(p) {
            return self.set_prop(p, "icon", v.map(|v| Val::Text(v.into())), tx);
        }
        let s = self.vs_mut();
        let (l, p) = match p.strip_prefix('#') {
            Some(tag) => (&mut s.tag_looks, tag),
            None => (&mut s.dir_looks, p),
        };
        match v {
            Some(v) => l.insert(p.into(), v.into()),
            None => l.remove(p),
        };
        self.store();
    }
}

#[cfg(test)]
mod settings_tests {
    #[test]
    fn a_damaged_settings_file_is_kept_aside() {
        let d = std::env::temp_dir().join(format!("mike-set-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, "{oops").unwrap();
        assert!(super::read_settings(&f).damaged && !f.exists());
        assert_eq!(std::fs::read_to_string(d.join("settings.json.damaged")).unwrap(), "{oops");
        std::fs::remove_dir_all(d).unwrap();
    }
}
