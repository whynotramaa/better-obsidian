use rune::Tx;
use serde_json::{Value, json};

use crate::lang::{tr, trf};
use crate::app::{App, clean, today};
use crate::note::{Val, set_prop};
use crate::{html, web};

const FOLDER: &str = "Clippings";

fn main_part(h: &str) -> &str {
    ["article", "main", "body"]
        .iter()
        .find_map(|tag| {
            let a = h.find(&format!("<{tag}"))?;
            let b = h.rfind(&format!("</{tag}>"))?;
            h.get(a..b)
        })
        .unwrap_or(h)
}

fn page(url: &str, h: &str, day: &str) -> (String, String) {
    let title = web::title(h).map(|t| clean(&t)).filter(|t| !t.is_empty()).unwrap_or_else(|| web::site(url));
    let title: String = title.chars().take(120).collect();
    let mut text = html::markdown(main_part(h));
    for (k, v) in [("source", url), ("clipped", day)] {
        text = set_prop(&text, k, Some(&Val::Text(v.into())));
    }
    (title.trim().to_string(), text + "\n")
}

pub fn note(args: &Value) -> Result<Value, String> {
    let url = args["url"].as_str().unwrap_or("").trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(tr("Give a web address that starts with http").into());
    }
    let h = match args["html"].as_str().filter(|h| !h.is_empty()) {
        Some(h) => h.to_string(),
        None => String::from_utf8_lossy(&web::bytes(url, 3_000_000).map_err(|e| trf("That page could not be read. {}", &[&e]))?).into_owned(),
    };
    let (title, text) = page(url, &h, &today().to_string());
    Ok(json!({ "name": format!("{FOLDER}/{title}"), "text": text }))
}

impl App {
    pub fn clip(&mut self, url: String, tx: &mut Tx) {
        let Some(me) = self.me.clone().filter(|_| self.root.is_some()) else { return };
        self.say(tr("Clipping the page"), tx);
        std::thread::spawn(move || {
            let done = note(&json!({ "url": url }));
            me.update(move |a: &mut App, tx| match done {
                Ok(n) => a.create(n["name"].as_str().unwrap_or(FOLDER), n["text"].as_str().map(str::to_string), tx),
                Err(e) => a.say(e, tx),
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_article_title_and_source() {
        let h = "<html><head><title>Ignored</title><meta property=\"og:title\" content=\"A: story\"></head><body><nav>menu</nav><article><h1>Head</h1><p>Some <b>words</b></p></article><footer>end</footer></body></html>";
        let (title, text) = page("https://a.com/x", h, "2026-01-02");
        assert_eq!(title, "A story");
        assert_eq!(text, "---\nsource: https://a.com/x\nclipped: 2026-01-02\n---\n# Head\n\nSome **words**\n");
        assert!(note(&json!({ "url": "file:///etc/passwd" })).is_err());
    }
}
