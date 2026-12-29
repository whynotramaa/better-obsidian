use std::time::Duration;

use rune::{AppHandle, Tx};

use crate::app::{App, Ask};
use crate::lang::{tr, trf};

const LATEST: &str = "https://api.github.com/repos/whynotramaa/better-obsidian/releases/latest";
const PAGES: &str = "https://github.com/whynotramaa/better-obsidian/releases/";

#[derive(Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub notes: String,
}

fn numbers(v: &str) -> Option<Vec<u64>> {
    v.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect()
}

fn newer(url: &str, current: &str) -> Option<Release> {
    let body = crate::web::bytes(url, 1_000_000).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&body).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let (version, page) = (s("tag_name").trim_start_matches('v').to_string(), s("html_url"));
    (numbers(&version)? > numbers(current)? && page.starts_with(PAGES)).then(|| Release { version, page, notes: s("body").chars().take(600).collect() })
}

pub fn watch(me: AppHandle<App>) {
    std::thread::spawn(move || {
        loop {
            me.update(App::check_update);
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

impl App {
    pub fn check_update(&mut self, _: &mut Tx) {
        let now = jiff::Timestamp::now().as_second();
        let Some(me) = self.me.clone().filter(|_| self.set.updates && now - self.set.checked >= 86_400) else { return };
        self.set.checked = now;
        self.store();
        let url = std::env::var("MIKE_UPDATE_URL").ok().filter(|_| cfg!(feature = "dev")).unwrap_or_else(|| LATEST.into());
        std::thread::spawn(move || {
            if let Some(r) = newer(&url, env!("CARGO_PKG_VERSION")) {
                me.update(move |a, _| {
                    a.toast_seq += 1;
                    a.toast = Some((trf("Mike {} is out", &[&r.version]), "release-notes".into()));
                    a.release = Some(r);
                });
            }
        });
    }

    pub fn release(&mut self, id: &str, tx: &mut Tx) {
        let Some(r) = &self.release else { return };
        if id == "release-notes" {
            let notes = crate::html::plain(&r.notes);
            self.ask = Some(Ask::Sure { title: trf("New in Mike {}", &[&r.version]), body: notes, yes: tr("Download").into(), act: "release-open".into() });
        } else {
            let page = r.page.clone();
            self.web(&page, tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    fn fake(tag: &str, page: &str) -> (String, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", l.local_addr().unwrap());
        let body = format!("{{\"tag_name\":\"{tag}\",\"html_url\":\"{page}\",\"body\":\"- faster\"}}");
        let served = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = [0; 2048];
            let n = s.read(&mut got).unwrap();
            write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&got[..n]).into_owned()
        });
        (url, served)
    }

    #[test]
    fn only_a_newer_release_from_the_right_page_is_offered() {
        let page = format!("{PAGES}tag/v0.10.0");
        let (url, served) = fake("v0.10.0", &page);
        assert_eq!(newer(&url, "0.9.3"), Some(Release { version: "0.10.0".into(), page: page.clone(), notes: "- faster".into() }));
        let sent = served.join().unwrap().to_lowercase();
        assert!(sent.starts_with("get /latest ") && !sent.contains("cookie") && !sent.contains("authorization"));
        for (tag, page, current) in [("v0.1.0", page.as_str(), "0.1.0"), ("v9.0.0", "https://example.com/get", "0.1.0")] {
            assert_eq!(newer(&fake(tag, page).0, current), None);
        }
    }
}
