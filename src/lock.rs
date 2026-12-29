use std::sync::{Arc, Mutex, PoisonError};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use rune::{Cursor, El, TextEdit, Tx, col, el, row, text};
use zeroize::Zeroizing;

use crate::lang::tr;
use crate::app::{App, Ask};
use crate::note::stem;
use crate::theme::{SMALL, UI, UI_R, ts};
use crate::ui::{button, field};
use crate::vault::Cmd;

const START: &str = "This note is locked in Mike.\n\n```mike-lock\n";
const END: &str = "\n```";
const MAGIC: &[u8; 5] = b"MIKE1";
const SALT: usize = 16;
const HEAD: usize = MAGIC.len() + SALT + 24;

pub type Pass = Zeroizing<String>;

pub struct Secret {
    pass: Mutex<Pass>,
    disk: Mutex<Arc<str>>,
}

impl Secret {
    pub fn new(pass: Pass, disk: &str) -> Arc<Self> {
        Arc::new(Self { pass: Mutex::new(pass), disk: Mutex::new(disk.into()) })
    }

    pub fn pass(&self) -> Pass {
        self.pass.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn change(&self, pass: Pass) {
        *self.pass.lock().unwrap_or_else(PoisonError::into_inner) = pass;
    }

    pub fn holds(&self, disk: &str) -> bool {
        **self.disk.lock().unwrap_or_else(PoisonError::into_inner) == *disk
    }

    pub fn wrote(&self, disk: &str) {
        *self.disk.lock().unwrap_or_else(PoisonError::into_inner) = disk.into();
    }
}

pub fn sealed(t: &str) -> bool {
    t.starts_with(START)
}

pub fn derive(pass: &str, salt: &[u8]) -> Option<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0u8; 32]);
    let params = Params::new(19_456, 2, 1, Some(key.len())).ok()?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(pass.as_bytes(), salt, &mut *key).ok()?;
    Some(key)
}

fn cipher(pass: &str, salt: &[u8]) -> Option<XChaCha20Poly1305> {
    XChaCha20Poly1305::new_from_slice(&*derive(pass, salt)?).ok()
}

pub fn seal(plain: &str, pass: &str) -> Option<String> {
    let mut data = [0u8; HEAD].to_vec();
    data[..MAGIC.len()].copy_from_slice(MAGIC);
    getrandom::fill(&mut data[MAGIC.len()..]).ok()?;
    let (salt, nonce) = data[MAGIC.len()..].split_at(SALT);
    let body = cipher(pass, salt)?.encrypt(XNonce::from_slice(nonce), Payload { msg: plain.as_bytes(), aad: &data }).ok()?;
    data.extend(body);
    let code = STANDARD.encode(data);
    let lines: Vec<&str> = code.as_bytes().chunks(76).filter_map(|c| std::str::from_utf8(c).ok()).collect();
    Some(format!("{START}{}{END}\n", lines.join("\n")))
}

pub fn open(t: &str, pass: &str) -> Option<String> {
    let code: String = t.strip_prefix(START)?.trim_end().strip_suffix(END)?.split_whitespace().collect();
    let data = STANDARD.decode(code).ok()?;
    let (head, body) = data.split_at_checked(HEAD)?;
    let (salt, nonce) = head.strip_prefix(MAGIC.as_slice())?.split_at(SALT);
    let plain = cipher(pass, salt)?.decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: head }).ok()?;
    String::from_utf8(plain).ok()
}

#[derive(Default)]
pub struct Gate {
    edit: TextEdit,
    busy: bool,
    wrong: Option<Arc<str>>,
}

impl Gate {
    pub fn refuse(&mut self, path: &str) {
        self.busy = false;
        self.wrong = Some(path.into());
    }
}

fn unlock(a: &mut App, path: &str) {
    if a.gate.edit.text.is_empty() {
        return;
    }
    let pass = Zeroizing::new(std::mem::take(&mut a.gate.edit).text.clone());
    a.gate.busy = true;
    a.gate.wrong = None;
    a.send(Cmd::Unlock { path: path.into(), pass });
}

fn boxed(a: &App, input: El) -> El {
    row().w_full().h(40.0).px(12.0).radius(10.0).fill(a.th.sunk).border(1.0, a.th.line).center_y().child(input.secure().grow(1.0))
}

pub fn page(a: &App, p: &str) -> El {
    let th = &a.th;
    let (p1, p2) = (p.to_string(), p.to_string());
    let input = field(a, &a.gate.edit, &format!("pass:{p}"), tr("Password")).on_edit_opt(|s: &mut App| Some(&mut s.gate.edit)).on_submit(move |s: &mut App, _: &mut Tx| unlock(s, &p1));
    let mut c = col()
        .w(320.0)
        .items_center()
        .gap(12.0)
        .child(el().size(48.0, 48.0).radius(14.0).center().fill(th.sunk).child(th.ic("lock", 28.0)))
        .child(text(stem(p).to_string()).font(ts(17.0, 24.0, 600.0)).color(th.text))
        .child(text(tr("This note is locked.")).font(UI_R).color(th.mut_))
        .child(boxed(a, input))
        .child(button(a, &format!("unlock:{p}"), if a.gate.busy { tr("Unlocking") } else { tr("Unlock") }, true).w_full().cursor(Cursor::Pointer).on_press(move |s: &mut App| unlock(s, &p2)));
    if a.gate.wrong.as_deref() == Some(p) {
        c = c.child(text(tr("That password is not right, or the file was changed.")).font(SMALL).color(th.vivid(3)).wrap());
    }
    el().w_full().grow(1.0).flex_basis(0.0).min_h(0.0).center().child(c)
}

pub fn form(a: &App, change: bool, one: &TextEdit, two: &TextEdit, wrong: &str) -> El {
    let th = &a.th;
    let note = if change { tr("If you lose the new password, the note cannot be recovered.") } else { tr("If you lose the password, the note cannot be recovered. Older versions Mike kept of it are deleted.") };
    let entry = |e: &TextEdit, key: &str, hint: &str, pick: fn(&mut Ask) -> Option<&mut TextEdit>| boxed(a, field(a, e, key, hint).on_edit_opt(move |s: &mut App| s.ask.as_mut().and_then(pick)).on_submit(|s: &mut App, tx: &mut Tx| s.answer(tx)));
    let one = entry(one, "ask", tr("Password"), |x| if let Ask::Password { one, .. } = x { Some(one) } else { None });
    let two = entry(two, "ask2", tr("Type it again"), |x| if let Ask::Password { two, .. } = x { Some(two) } else { None });
    let mut c = col().w_full().gap(10.0).child(text(note).font(UI_R).color(th.mut_).wrap());
    if !change {
        c = c.child(text(tr("Pictures and files in the note are not encrypted, and copies already in the trash stay readable.")).font(UI_R).color(th.mut_).wrap());
        c = c.child(row().child(button(a, "empty-trash", tr("Empty Trash"), false).h(32.0).on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(Ask::Password { path, .. }) = &s.ask {
                let act = format!("empty-trash:{path}");
                s.act(&act, tx);
            }
        })));
    }
    c = c.child(one).child(two);
    if !wrong.is_empty() {
        c = c.child(text(wrong.to_string()).font(UI).color(th.vivid(3)));
    }
    c
}

pub fn act(a: &mut App, id: &str, path: &str, tx: &mut Tx) {
    let open = a.docs.get(path).is_some_and(|d| d.secret.is_some());
    match id {
        "encrypt" if a.ix.get(path).is_some_and(|n| !sealed(&n.text)) && !open => ask(a, path, false, tx),
        "password" if open => ask(a, path, true, tx),
        "lock-now" if open => {
            a.settle();
            a.docs.remove(path);
        }
        "decrypt" if open => a.ask = Some(Ask::Sure { title: tr("Remove the password?").into(), body: tr("The note is saved as plain text again.").into(), yes: tr("Remove password").into(), act: format!("decrypt-now:{path}") }),
        "decrypt-now" if open => {
            let Some(d) = a.docs.get_mut(path) else { return };
            let Some(secret) = d.secret.take() else { return };
            d.saving = true;
            d.dirty = false;
            d.saved = d.edit.text.as_str().into();
            let c = Cmd::Seal { path: d.path.clone(), text: d.edit.text.clone(), secret, plain: true };
            a.send(c);
        }
        "encrypt" => a.say(tr("This note already has a password"), tx),
        "empty-trash" => a.ask = Some(Ask::Sure { title: tr("Empty Trash").into(), body: tr("Everything in your computer's trash that came from this folder of notes is deleted for good.").into(), yes: tr("Empty Trash").into(), act: format!("purge-now:{path}") }),
        "purge-now" => {
            a.send(Cmd::EmptyTrash);
            ask(a, path, false, tx);
        }
        _ => a.say(tr("Unlock a locked note first"), tx),
    }
}

fn ask(a: &mut App, path: &str, change: bool, tx: &mut Tx) {
    a.ask = Some(Ask::Password { path: path.into(), change, one: TextEdit::new(""), two: TextEdit::new(""), wrong: "" });
    tx.focus_when_shown("ask", false);
}

pub fn answer(a: &mut App, path: String, change: bool, one: TextEdit, two: TextEdit, tx: &mut Tx) {
    if one.text.is_empty() || one.text != two.text {
        let wrong = if one.text.is_empty() {
            tr("Type a password")
        } else if two.text.is_empty() {
            ""
        } else {
            tr("The two passwords are not the same")
        };
        tx.focus_when_shown(if one.text.is_empty() { "ask" } else { "ask2" }, false);
        a.ask = Some(Ask::Password { path, change, one, two, wrong });
        return;
    }
    let pass = Zeroizing::new(one.text.clone());
    if change {
        let Some(d) = a.docs.get_mut(path.as_str()) else { return };
        let Some(s) = &d.secret else { return };
        s.change(pass);
        d.dirty = true;
        a.save(&path);
        a.say(tr("Password changed"), tx);
    } else {
        a.settle();
        a.send(Cmd::Protect { path: path.as_str().into(), pass });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_with_the_password_and_untouched_data() {
        let plain = "---\ntags: [diary]\n---\n# Secret\nthe plan is here\n";
        let a = seal(plain, "correct horse").unwrap();
        assert!(sealed(&a) && !a.contains("plan") && !a.contains("diary"));
        assert_eq!(open(&a, "correct horse").as_deref(), Some(plain));
        assert_eq!(open(&a.replace('\n', "\r\n").replace("\r\n", "\n"), "correct horse").as_deref(), Some(plain));
        assert_eq!(open(&a, "correct hors"), None);
        let b = seal(plain, "correct horse").unwrap();
        assert_ne!(a, b);
        let at = START.len() + 100;
        let mut bad = a.clone().into_bytes();
        bad[at] = if bad[at] == b'A' { b'B' } else { b'A' };
        assert_eq!(open(&String::from_utf8(bad).unwrap(), "correct horse"), None);
        let head = START.len() + 10;
        let mut bad = a.clone().into_bytes();
        bad[head] = if bad[head] == b'A' { b'B' } else { b'A' };
        assert_eq!(open(&String::from_utf8(bad).unwrap(), "correct horse"), None);
        assert_eq!(open(&a[..a.len() - 40], "correct horse"), None);
    }
}
