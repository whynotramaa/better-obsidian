use std::io::Read;
use std::time::Duration;

use crate::app::Card;

pub fn get(u: &str, max: u64) -> Result<(Vec<u8>, String), String> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).max_redirects(5).user_agent("Mozilla/5.0 (compatible; link preview)").build().into();
    let mut r = a.get(u).call().map_err(|e| e.to_string())?;
    let t = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let mut b = Vec::new();
    r.body_mut().as_reader().take(max).read_to_end(&mut b).map_err(|e| e.to_string())?;
    Ok((b, t))
}

pub fn bytes(u: &str, max: u64) -> Result<Vec<u8>, String> {
    get(u, max).map(|x| x.0)
}

fn attr<'a>(tag: &'a str, k: &str) -> Option<&'a str> {
    let i = tag.find(&format!("{k}="))? + k.len() + 1;
    let q = *tag.as_bytes().get(i)?;
    if q != b'"' && q != b'\'' {
        return tag[i..].split([' ', '>']).next();
    }
    tag[i + 1..].split(q as char).next()
}

fn meta(h: &str, name: &str) -> Option<String> {
    h.split("<meta").skip(1).find_map(|t| {
        let t = &t[..t.find('>')?];
        let k = attr(t, "property").or_else(|| attr(t, "name"))?;
        k.eq_ignore_ascii_case(name).then(|| attr(t, "content").map(crate::html::unescape))?
    })
}

pub fn title(h: &str) -> Option<String> {
    meta(h, "og:title").or_else(|| {
        let i = h.find("<title")?;
        let s = &h[i + h[i..].find('>')? + 1..];
        Some(crate::html::unescape(s[..s.find("</title")?].trim()))
    })
}

pub fn site(u: &str) -> String {
    u.split("://").nth(1).unwrap_or(u).split('/').next().unwrap_or(u).trim_start_matches("www.").to_string()
}

fn absolute(page: &str, i: &str) -> String {
    let i = i.trim();
    if i.is_empty() || i.starts_with("http://") || i.starts_with("https://") {
        return i.into();
    }
    let page = page.split(['?', '#']).next().unwrap_or(page);
    let host = page.find("://").map_or(0, |x| x + 3);
    let root = page[host..].find('/').map_or(page.len(), |x| x + host);
    if i.starts_with("//") {
        format!("{}{i}", &page[..host.saturating_sub(2)])
    } else if i.starts_with('/') {
        format!("{}{i}", &page[..root])
    } else {
        let dir = page[root..].rfind('/').map_or(root, |x| x + root);
        format!("{}/{i}", &page[..dir])
    }
}

pub fn card(u: &str) -> Card {
    let site = site(u);
    let Ok((b, t)) = get(u, 600_000) else {
        return Card { title: site.clone(), text: "This page could not be reached.".into(), image: None, site };
    };
    if t.starts_with("image/") {
        return Card { title: u.rsplit('/').next().unwrap_or(u).into(), text: String::new(), image: Some(u.into()), site };
    }
    let h = String::from_utf8_lossy(&b);
    let title = title(&h);
    let text = meta(&h, "og:description").or_else(|| meta(&h, "description")).unwrap_or_default();
    let image = meta(&h, "og:image").map(|i| absolute(u, &i));
    Card { title: title.filter(|t| !t.is_empty()).unwrap_or_else(|| site.clone()), text, image: image.filter(|i| i.starts_with("http")), site }
}

#[cfg(test)]
mod tests {
    use super::absolute;

    #[test]
    fn pictures_resolve_against_the_page() {
        for (p, i, want) in [
            ("https://a.com/x/page.html?q=1/2", "pic.png", "https://a.com/x/pic.png"),
            ("https://a.com", "pic.png", "https://a.com/pic.png"),
            ("https://a.com/x/y", "/pic.png", "https://a.com/pic.png"),
            ("http://a.com/x", "//b.com/p.png", "http://b.com/p.png"),
            ("http://a.com/x", "https://b.com/p.png", "https://b.com/p.png"),
        ] {
            assert_eq!(absolute(p, i), want);
        }
    }
}
