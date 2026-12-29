#![forbid(unsafe_code)]

mod ai;
mod api;
mod app;
mod base;
mod bits;
mod block;
mod capture;
mod button;
mod cli;
mod clip;
mod cover;
mod comment;
mod docx;
mod editor;
mod face;
mod find;
mod form;
mod graph;
mod grid;
mod html;
mod icons;
mod import;
mod links;
mod lang;
mod layout;
mod lock;
mod mcp;
mod md;
mod media;
mod merge;
mod more;
mod note;
mod pad;
mod pdf;
mod plugin;
mod reader;
mod publish;
mod rel;
mod remind;
mod rules;
mod server;
mod skin;
mod shared;
mod sync;
mod tex;
mod theme;
mod ui;
mod update;
mod vault;
mod vim;
mod web;

use std::path::PathBuf;
use std::sync::OnceLock;

use app::App;
use rune::{AppHandle, AppSpec, CloseResponse, Cx, El, ImageCache, KeyEvent, Tx, Waker};

static HANDLE: OnceLock<AppHandle<App>> = OnceLock::new();

const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Atkinson.ttf"),
    include_bytes!("../assets/fonts/Geist.ttf"),
    include_bytes!("../assets/fonts/GeistMono.ttf"),
    include_bytes!("../assets/fonts/HankenGrotesk.ttf"),
    include_bytes!("../assets/fonts/Inter.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
    include_bytes!("../assets/fonts/Literata.ttf"),
    include_bytes!("../assets/fonts/MikeGlyphs.ttf"),
    include_bytes!("../assets/fonts/Newsreader.ttf"),
    include_bytes!("../assets/fonts/SchibstedGrotesk.ttf"),
    include_bytes!("../assets/fonts/SourceSerif.ttf"),
];

fn first_vault(set: &app::Settings) -> Option<PathBuf> {
    let arg = std::env::args().skip(1).take_while(|x| !x.starts_with("--")).map(PathBuf::from).find(|p| p.is_dir());
    arg.or_else(|| set.recents.iter().find(|p| p.is_dir()).cloned())
}

fn instance(vault: Option<PathBuf>) -> String {
    vault.and_then(|p| p.canonicalize().ok()).map_or_else(|| "app.mike".into(), |p| format!("app.mike.{:x}", vault::hash(&p.to_string_lossy())))
}

fn setup(a: &mut App, w: Waker) {
    a.me = HANDLE.get().cloned();
    a.media.waker = Some(w.clone());
    a.images = Some(ImageCache::new(w));
    if let Some(h) = a.me.clone() {
        remind::listen(h.clone());
        update::watch(h);
    }
    if let Some(p) = first_vault(&a.set) {
        a.loading = true;
        a.send(vault::Cmd::Open(p));
    }
    a.api_sync();
    if let Some(h) = a.me.as_ref().filter(|_| a.set.damaged) {
        h.update(|s, tx| s.say(lang::tr("Your settings file was damaged. It is kept as settings.json.damaged"), tx));
    }
    a.add_fonts(None);
}

fn poll(a: &mut App, now: f64, tx: &mut Tx) -> bool {
    let ran = a.tick(now, tx) | media::tick(a, tx);
    if *a.view() == app::View::Graph && a.graph.heat > 0.0 {
        a.graph.step();
        tx.wake_after(std::time::Duration::ZERO);
        return true;
    }
    ran
}

fn view(a: &App, cx: &mut Cx<App>) -> El {
    if a.set.mode == 0 && cx.system_dark() != a.dark_sys {
        let d = cx.system_dark();
        if let Some(h) = &a.me {
            h.update(move |s, _| {
                s.dark_sys = d;
                s.look();
            });
        }
    }
    ui::root(a, cx)
}

fn main() {
    if let Some(code) = cli::run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        std::process::exit(code);
    }
    let set = app::load_settings();
    if !rune::is_headless() {
        rune::url_schemes([links::SCHEME]);
        if !rune::single_instance(&instance(first_vault(&set))) {
            return;
        }
    }
    let spec = AppSpec::<App> {
        fonts: FONTS,
        min_size: Some((380.0, 420.0)),
        on_key: Some(|a: &mut App, k: &KeyEvent, tx: &mut Tx| a.key(k, tx)),
        poll: Some(poll),
        setup: Some(setup),
        families: ("Matter VF, Schibsted Grotesk", "Geist Mono"),
        ..AppSpec::without_init("Mike", (1280.0, 820.0), view)
    };
    let app = rune::App::new_with(spec, || {
        let tx = vault::start(std::sync::Arc::new(|e| {
            if let Some(h) = HANDLE.get() {
                h.update(move |a: &mut App, tx| a.event(e, tx));
            }
        }));
        App::new(tx, set)
    })
    .app_id("mike")
    .on_open_url(|a, url, tx| a.open_link(url, tx))
    .global_shortcut_named("ctrl+shift+space", "capture", "Quick capture", capture::open)
    .on_close_request(|a, _| {
        a.finish();
        CloseResponse::Close
    })
    .on_quit(|a, _| a.finish())
    .on_focus(|a, on, tx| {
        if on {
            layout::front(a, tx);
        } else {
            a.flush();
        }
    });
    let _ = HANDLE.set(app.handle());
    app.run();
}
