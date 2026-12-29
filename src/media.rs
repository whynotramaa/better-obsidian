use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use rune::media::{PlayerState, RecordFormat, Recorder, RecorderState};
use rune::{Cursor, Drag, El, Phase, Player, SurfaceFit, Tx, Waker, col, el, row, text};

use crate::lang::{tr, trf};
use crate::app::App;
use crate::block::icon_btn;
use crate::theme::{SMALL, SMALL_M, UI};
use crate::ui::button;

#[derive(Default)]
pub struct Media {
    players: RefCell<HashMap<String, Player>>,
    rec: Option<Rec>,
    pub waker: Option<Waker>,
}

struct Rec {
    mic: Recorder,
    note: String,
    file: PathBuf,
}

pub fn kind(f: &str) -> Option<&'static str> {
    let ext = f.rsplit_once('.')?.1.to_ascii_lowercase();
    match &*ext {
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "opus" | "aac" => Some("audio"),
        "mp4" | "webm" | "mov" | "mkv" | "m4v" | "ogv" => Some("video"),
        _ => None,
    }
}

pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl Media {
    fn player(&self, a: &App, f: &str) -> Option<Player> {
        let root = a.root.as_ref()?;
        let mut all = self.players.borrow_mut();
        let p = all.entry(f.to_string()).or_insert_with(|| {
            let p = if kind(f) == Some("video") { Player::file(root.join(f)) } else { Player::audio(root.join(f)) };
            if let Some(w) = &self.waker {
                p.set_waker(w.clone());
            }
            p.preload();
            p
        });
        Some(p.clone())
    }

    pub fn busy(&self) -> bool {
        self.rec.is_some() || self.players.borrow().values().any(Player::is_playing)
    }

    pub fn stop_all(&self) {
        self.players.borrow_mut().clear();
    }
}

pub fn tick(a: &App, tx: &mut Tx) -> bool {
    let busy = a.media.busy();
    if busy {
        tx.wake_after(Duration::from_millis(200));
    }
    busy
}

fn toggle(a: &mut App, f: &str) {
    let players = a.media.players.borrow();
    let Some(p) = players.get(f) else { return };
    if p.is_playing() {
        return p.pause();
    }
    for other in players.values() {
        other.pause();
    }
    p.play();
}

pub fn embed(a: &App, f: &str) -> El {
    let th = &a.th;
    let Some(p) = a.media.player(a, f) else { return el() };
    let video = kind(f) == Some("video");
    let name = f.rsplit('/').next().unwrap_or(f).to_string();
    let mut c = col().key(format!("media:{f}")).w_full().radius(12.0).border(1.0, th.line).px(14.0).py(10.0).gap(6.0);
    let mut head = row().w_full().h(24.0).gap(8.0).center_y().child(th.ic(if video { "video" } else { "audio" }, 16.0)).child(text(name).font(SMALL_M).color(th.mut_).truncate().grow(1.0));
    if !a.set.ai.whisper.trim().is_empty() {
        let f = f.to_string();
        head = head.child(button(a, &format!("words:{f}"), tr("Write out the words"), false).h(24.0).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("ai-words:{f}"), tx)));
    }
    c = c.child(head);
    if let PlayerState::Failed(why) = p.state() {
        let f = f.to_string();
        return c.child(text(trf("This file cannot be played here. {}", &[&why])).font(SMALL).color(th.mut_).wrap()).child(row().child(button(a, &format!("ext:{f}"), tr("Open in its app"), false).on_press(move |s: &mut App, tx: &mut Tx| s.act(&format!("open-file:{f}"), tx))));
    }
    if video {
        let h = p.natural_size().filter(|s| s.0 > 0).map_or(320.0, |(w, h)| (a.set.width * h as f32 / w as f32).min(440.0));
        c = c.child(el().w_full().h(h).radius(8.0).clip_rounded(8.0).fill(th.sunk).video(&p, SurfaceFit::Fit));
    }
    let (now, all) = (p.time(), p.duration().unwrap_or(0.0));
    let done = if all > 0.0 { (now / all).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let playing = p.is_playing();
    let (f1, f2) = (f.to_string(), f.to_string());
    let track = el()
        .key(format!("seek:{f}"))
        .role("slider")
        .label(tr("Seek"))
        .grow(1.0)
        .h(24.0)
        .cursor(Cursor::Pointer)
        .child(el().absolute(0.0, 10.0).w_full().h(4.0).radius(2.0).fill(th.sunk).border(1.0, th.line))
        .child(el().absolute(0.0, 10.0).w_frac(done).h(4.0).radius(2.0).fill(th.acc))
        .on_drag(move |s: &mut App, d: &mut Drag, _| {
            if d.w > 0.0 && matches!(d.phase, Phase::Down | Phase::Move | Phase::Up)
                && let Some(p) = s.media.players.borrow().get(&f2)
                && let Some(all) = p.duration()
            {
                p.seek((d.x / d.w).clamp(0.0, 1.0) as f64 * all);
            }
        });
    c.child(
        row()
            .w_full()
            .h(32.0)
            .gap(10.0)
            .center_y()
            .child(icon_btn(a, if playing { "pause" } else { "play" }, if playing { tr("Pause") } else { tr("Play") }, &format!("play:{f}")).on_press(move |s: &mut App| toggle(s, &f1)))
            .child(track)
            .child(text(format!("{} / {}", clock(now), clock(all))).font(SMALL).color(th.mut_).min_w(82.0)),
    )
}

pub fn record(a: &mut App, tx: &mut Tx) {
    if a.media.rec.is_some() {
        return finish(a, true, tx);
    }
    let Some(note) = a.note_path().map(|p| p.to_string()).filter(|_| a.root.is_some()) else { return a.say(tr("Open a note to record into"), tx) };
    let dir = crate::vault::data_dir().join("recordings");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return a.say(trf("Could not start recording. {}", &[&e]), tx);
    }
    let file = dir.join(format!("Recording {}.wav", jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H.%M.%S")));
    let mic = Recorder::to_file(&file).format(RecordFormat::Wav).private_file(true);
    mic.start();
    a.media.rec = Some(Rec { mic, note, file });
}

pub fn finish(a: &mut App, keep: bool, tx: &mut Tx) {
    let Some(rec) = a.media.rec.take() else { return };
    if !keep {
        return rec.mic.cancel();
    }
    let me = a.me.clone();
    let Rec { mic, note, file } = rec;
    let keeper = mic.clone();
    keeper.stop_async(move |done| {
        let Some(me) = me else { return };
        let done = done.map(|_| ());
        me.update(move |a, tx| match done {
            Ok(()) => a.take_recording(&note, file, tx),
            Err(e) => a.say(trf("Could not save the recording. {}", &[&e]), tx),
        });
    });
    let _ = tx;
}

pub fn bar(a: &App, w: f32, h: f32) -> El {
    let Some(rec) = &a.media.rec else { return el() };
    let th = &a.th;
    let failed = match rec.mic.state() {
        RecorderState::Failed(_) | RecorderState::Interrupted(_) => Some(rec.mic.error().map_or_else(|| tr("The microphone could not be opened").into(), |e| e.to_string())),
        _ => None,
    };
    let status = failed.clone().unwrap_or_else(|| trf("Recording {}", &[&clock(rec.mic.elapsed())]));
    let mut r = row().absolute((w - 340.0) / 2.0, h - 84.0).w(340.0).raise().h(52.0).px(14.0).gap(10.0).radius(14.0).fill(th.float).border(1.0, th.strong).center_y().child(th.ic("record", 18.0)).child(text(status).font(UI).color(th.text).grow(1.0).truncate());
    if failed.is_none() {
        r = r.child(button(a, "rec-stop", tr("Stop"), true).on_press(|s: &mut App, tx: &mut Tx| finish(s, true, tx)));
    }
    r = r.child(button(a, "rec-cancel", if failed.is_some() { tr("Close") } else { tr("Discard") }, false).on_press(|s: &mut App, tx: &mut Tx| finish(s, false, tx)));
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_what_can_play_and_how_long_it_is() {
        assert_eq!((super::kind("a/b.MP3"), super::kind("x.mp4"), super::kind("x.pdf"), super::kind("mp3")), (Some("audio"), Some("video"), None, None));
        assert_eq!((super::clock(5.9), super::clock(75.0), super::clock(3725.0)), ("0:05".into(), "1:15".into(), "1:02:05".into()));
    }
}
