use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use rune::Tx;

use crate::lang::{tr, trf};
use crate::app::{App, Ask, View};
use crate::note::{Hit, unesc};

pub const SCHEME: &str = "mike";

#[derive(Debug, PartialEq)]
pub struct Link {
    pub action: String,
    args: HashMap<String, String>,
}

impl Link {
    pub fn get(&self, k: &str) -> &str {
        self.args.get(k).map_or("", String::as_str)
    }
}

pub fn parse(url: &str) -> Option<Link> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let (action, query) = rest.split_once('?').unwrap_or((rest, ""));
    let args = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), unesc(v))).collect();
    Some(Link { action: action.trim_end_matches('/').to_ascii_lowercase(), args })
}

fn esc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn to_note(vault: &str, path: &str) -> String {
    format!("{SCHEME}://open?vault={}&note={}", esc(vault), esc(path.strip_suffix(".md").unwrap_or(path)))
}

fn vault_name(a: &App) -> String {
    a.root.as_ref().and_then(|r| r.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

impl App {
    pub fn copy_app_link(&mut self, path: &str, tx: &mut Tx) {
        tx.copy(to_note(&vault_name(self), path));
        self.say(tr("Link for other apps copied"), tx);
    }

    pub fn open_link(&mut self, url: &str, tx: &mut Tx) {
        let Some(link) = parse(url) else { return };
        if self.loading || self.root.is_none() {
            self.pending_link = Some(url.to_string());
            return;
        }
        let vault = link.get("vault");
        if !vault.is_empty() && vault != vault_name(self) {
            match self.set.recents.iter().find(|p| p.file_name().is_some_and(|n| n == vault) && p.is_dir()).cloned() {
                Some(p) => {
                    self.pending_link = Some(url.to_string());
                    self.open_vault(p);
                }
                None => self.say(trf("There is no folder called \"{}\" among the ones you have opened", &[&vault]), tx),
            }
            return;
        }
        match link.action.as_str() {
            "open" => match self.ix.find("", link.get("note"), false).filter(|_| !link.get("note").is_empty()) {
                Some(Hit::Note(i)) => self.open(View::Note(self.ix.notes[i as usize].path.to_string()), false, tx),
                _ => self.say(trf("There is no note called \"{}\"", &[&link.get("note")]), tx),
            },
            "search" => self.open(View::Search(link.get("query").into()), false, tx),
            "new" => {
                let name = crate::api::free(&self.ix, link.get("name"));
                let body = trf("Another app or a web page wants to add \"{}\" to your notes.", &[&name]);
                self.ask = Some(Ask::Sure { title: tr("Make this note?").into(), body, yes: tr("Make").into(), act: format!("link-new:{url}") });
            }
            "clip" => {
                let url = link.get("url").to_string();
                self.ask = Some(Ask::Sure { title: tr("Clip this page?").into(), body: url.clone(), yes: tr("Clip").into(), act: format!("clip-now:{url}") });
            }
            a => self.say(trf("Mike does not know the link \"{}\"", &[&a]), tx),
        }
    }

    pub fn link_new(&mut self, url: &str, tx: &mut Tx) {
        let Some(link) = parse(url) else { return };
        let path = crate::api::free(&self.ix, link.get("name"));
        self.create(&path, Some(link.get("text").to_string()), tx);
    }

    pub fn set_up_links(&self) {
        let Some(me) = self.me.clone() else { return };
        let asked = me.register_url_scheme(SCHEME);
        std::thread::spawn(move || {
            let mut asked = pin!(asked);
            let mut cx = Context::from_waker(Waker::noop());
            let done = loop {
                match asked.as_mut().poll(&mut cx) {
                    Poll::Ready(r) => break r,
                    Poll::Pending => std::thread::sleep(Duration::from_millis(50)),
                }
            };
            me.update(move |a: &mut App, tx| match done {
                Ok(()) => a.say("Links that start with mike:// now open here", tx),
                Err(e) => a.say(trf("Links could not be set up. {}", &[&format!("{e:?}")]), tx),
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_link_reads_back() {
        let url = to_note("My notes", "Work/A & B?.md");
        assert_eq!(url, "mike://open?vault=My%20notes&note=Work/A%20%26%20B%3F");
        let l = parse(&url).unwrap();
        assert_eq!((l.action.as_str(), l.get("note"), l.get("vault")), ("open", "Work/A & B?", "My notes"));
        assert_eq!(parse("https://open?note=a"), None);
    }
}
