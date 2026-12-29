use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::mpsc::Sender;

use base64::Engine;
use serde_json::Value;

use crate::lang::{tr, trf};
use crate::app::clean;
use crate::html;
use crate::note::{Val, dir, join, set_prop, unesc};
use crate::vault::Cmd;

const ONE: u64 = 200_000_000;
const ALL: u64 = 1_000_000_000;

pub struct Item {
    pub path: String,
    pub bytes: Vec<u8>,
}

fn ext(p: &str) -> String {
    Path::new(p).extension().map_or(String::new(), |x| x.to_string_lossy().to_ascii_lowercase())
}

fn bare(p: &str) -> &str {
    p.rfind('.').filter(|i| *i > p.rfind('/').map_or(0, |x| x + 1)).map_or(p, |i| &p[..i])
}

fn unzip(name: &str, bytes: &[u8], room: &mut u64, out: &mut Vec<Item>) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| trf("{} could not be read. {}", &[&name, &e]))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let path = f.name().map_err(|e| e.to_string())?.into_owned();
        let mut b = Vec::new();
        f.by_ref().take(ONE.min(*room)).read_to_end(&mut b).map_err(|e| e.to_string())?;
        if b.len() as u64 != f.size() {
            return Err(trf("{} is too big to import", &[&path]));
        }
        *room -= b.len() as u64;
        if ext(&path) == "zip" {
            unzip(&path, &b, room, out)?;
        } else {
            out.push(Item { path, bytes: b });
        }
    }
    Ok(())
}

fn walk(root: &Path, rel: &str, room: &mut u64, out: &mut Vec<Item>) -> Result<(), String> {
    let p = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    let fail = |e: std::io::Error| trf("{} could not be read. {}", &[&p.display(), &e]);
    let m = std::fs::symlink_metadata(&p).map_err(fail)?;
    if m.is_dir() {
        for e in std::fs::read_dir(&p).map_err(fail)?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with('.') {
                walk(root, &join(rel, &n), room, out)?;
            }
        }
    } else if m.is_file() {
        if m.len() > ONE.min(*room) {
            return Err(trf("{} is too big to import", &[&p.display()]));
        }
        let b = std::fs::read(&p).map_err(fail)?;
        *room -= m.len();
        let path = if rel.is_empty() { root.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { rel.to_string() };
        if matches!(ext(&path).as_str(), "zip" | "bearbk" | "bear2bk") {
            unzip(&path, &b, room, out)?;
        } else {
            out.push(Item { path, bytes: b });
        }
    }
    Ok(())
}

pub fn read(from: &Path) -> Result<Vec<Item>, String> {
    let (mut out, mut room) = (Vec::new(), ALL);
    walk(from, "", &mut room, &mut out)?;
    Ok(out)
}

fn unnotion(s: &str) -> &str {
    match s.rsplit_once(' ') {
        Some((name, id)) if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => s,
    }
}

fn tidy(p: &str) -> String {
    let parts: Vec<&str> = p.split('/').filter(|s| !matches!(*s, "" | "." | "..")).collect();
    let n = parts.len();
    let parts: Vec<String> = parts
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let s = s.strip_suffix(".textbundle").unwrap_or(s);
            let (name, e) = if i + 1 == n && !ext(s).is_empty() { (bare(s), format!(".{}", ext(s))) } else { (s, String::new()) };
            let name = clean(unnotion(name));
            (!name.is_empty()).then(|| name + e.as_str())
        })
        .collect();
    parts.join("/")
}

fn links(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find("](") {
        let after = &rest[i + 2..];
        let Some(e) = after.find(')') else { break };
        let url = &after[..e];
        out.push_str(&rest[..i + 2]);
        if url.contains("://") {
            out.push_str(url);
        } else {
            out.push_str(&tidy(&unesc(url)).replace(' ', "%20"));
        }
        rest = &after[e..];
    }
    out + rest
}

fn tagged(mut text: String, tags: Vec<String>, created: Option<String>) -> String {
    if !tags.is_empty() {
        text = set_prop(&text, "tags", Some(&Val::List(tags.into_iter().map(|t| t.replace(' ', "-")).collect())));
    }
    match created {
        Some(c) => set_prop(&text, "created", Some(&Val::Text(c))),
        None => text,
    }
}

fn day(ms: i64) -> Option<String> {
    jiff::Timestamp::from_millisecond(ms).ok().map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).date().to_string())
}

fn keep(v: &Value, name: &str) -> Option<(String, String)> {
    if v["isTrashed"] == true || (v.get("textContent").is_none() && v.get("listContent").is_none()) {
        return None;
    }
    let mut body = v["textContent"].as_str().unwrap_or("").to_string();
    for l in v["listContent"].as_array().into_iter().flatten() {
        body.push_str(&format!("- [{}] {}\n", if l["isChecked"] == true { "x" } else { " " }, l["text"].as_str().unwrap_or("")));
    }
    for a in v["attachments"].as_array().into_iter().flatten().filter_map(|a| a["filePath"].as_str()) {
        body.push_str(&format!("\n![[{a}]]"));
    }
    let tags = v["labels"].as_array().into_iter().flatten().filter_map(|l| l["name"].as_str().map(str::to_string)).collect();
    let title = v["title"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or(name);
    Some((title.replace('/', " "), tagged(body, tags, v["createdTimestampUsec"].as_i64().and_then(|u| day(u / 1000)))))
}

fn evernote(xml: &str, under: &str, out: &mut Vec<Item>) -> Result<(), String> {
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(xml, opts).map_err(|e| trf("That Evernote file could not be read. {}", &[&e]))?;
    for n in doc.root_element().children().filter(|n| n.has_tag_name("note")) {
        let text = |k: &str| n.children().find(|c| c.has_tag_name(k)).and_then(|c| c.text()).unwrap_or("");
        let title = clean(if text("title").is_empty() { "Untitled" } else { text("title") });
        let mut body = html::markdown(text("content"));
        for (i, r) in n.children().filter(|c| c.has_tag_name("resource")).enumerate() {
            let part = |k: &str| r.descendants().find(|c| c.has_tag_name(k)).and_then(|c| c.text()).unwrap_or("");
            let data: String = part("data").split_whitespace().collect();
            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else { continue };
            let kind = part("mime").rsplit('/').next().unwrap_or("bin").replace("jpeg", "jpg").replace("svg+xml", "svg");
            let file = Some(clean(part("file-name"))).filter(|f| !f.is_empty()).unwrap_or_else(|| format!("{title} {}.{kind}", i + 1));
            let path = join(under, &format!("Attachments/{file}"));
            body.push_str(&format!("\n\n![[{path}]]"));
            out.push(Item { path, bytes });
        }
        let tags = n.children().filter(|c| c.has_tag_name("tag")).filter_map(|c| c.text().map(str::to_string)).collect();
        let c = text("created");
        let created = (c.len() >= 8 && c.is_char_boundary(8)).then(|| format!("{}-{}-{}", &c[..4], &c[4..6], &c[6..8]));
        out.push(Item { path: join(under, &format!("{title}.md")), bytes: tagged(body, tags, created).into_bytes() });
    }
    Ok(())
}

fn word(bytes: &[u8], title: &str, under: &str, out: &mut Vec<Item>) -> Result<(), String> {
    use roxmltree::{Document, Node};
    let fail = |e: &dyn std::fmt::Display| trf("{} could not be read. {}", &[&title, &e]);
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| fail(&e))?;
    let mut part = |n: &str| {
        let mut b = Vec::new();
        z.by_name(n).ok()?.take(ONE).read_to_end(&mut b).ok()?;
        Some(b)
    };
    let mut xml = |n: &str| part(n).map(|b| String::from_utf8_lossy(&b).into_owned());
    let (body, rels, nums) = (xml("word/document.xml").unwrap_or_default(), xml("word/_rels/document.xml.rels"), xml("word/numbering.xml"));
    let empty = "<x/>".to_string();
    let (rels, nums) = (rels.unwrap_or_else(|| empty.clone()), nums.unwrap_or(empty));
    let doc = Document::parse(&body).map_err(|e| fail(&e))?;
    let rels = Document::parse(&rels).map_err(|e| fail(&e))?;
    let nums = Document::parse(&nums).map_err(|e| fail(&e))?;

    fn attr<'a>(n: Node<'a, '_>, k: &str) -> Option<&'a str> {
        n.attributes().find(|a| a.name() == k).map(|a| a.value())
    }
    fn tag<'a, 'i>(n: Node<'a, 'i>, k: &str) -> Option<Node<'a, 'i>> {
        n.children().find(|c| c.tag_name().name() == k)
    }
    fn all<'a, 'i>(n: Node<'a, 'i>, k: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
        n.descendants().filter(move |c| c.tag_name().name() == k)
    }
    fn over<'a, 'i>(n: Node<'a, 'i>, k: &str) -> Option<Node<'a, 'i>> {
        n.ancestors().skip(1).find(|c| c.tag_name().name() == k)
    }
    let target = |id: &str| all(rels.root(), "Relationship").find(|r| attr(*r, "Id") == Some(id)).and_then(|r| attr(r, "Target"));
    let bulleted = |num: &str, level: &str| {
        let of = all(nums.root(), "num").find(|n| attr(*n, "numId") == Some(num)).and_then(|n| attr(tag(n, "abstractNumId")?, "val"));
        let list = all(nums.root(), "abstractNum").find(|n| attr(*n, "abstractNumId") == of);
        let step = list.and_then(|l| all(l, "lvl").find(|n| attr(*n, "ilvl") == Some(level)));
        step.and_then(|l| attr(tag(l, "numFmt")?, "val")).is_none_or(|f| f == "bullet")
    };
    let mut pictures: Vec<(String, String)> = Vec::new();
    let mut inline = |p: Node| {
        let mut runs: Vec<(String, [bool; 3], Option<&str>)> = Vec::new();
        for r in all(p, "r").filter(|r| over(*r, "p") == Some(p) && over(*r, "Fallback").is_none()) {
            let on = |k: &str| tag(r, "rPr").and_then(|x| tag(x, k)).is_some_and(|x| !matches!(attr(x, "val"), Some("0" | "false")));
            let look = [on("b"), on("i"), on("strike")];
            let url = over(r, "hyperlink").and_then(|h| attr(h, "id")).and_then(target);
            let mut t = String::new();
            for c in r.descendants().filter(|c| over(*c, "r") == Some(r)) {
                match c.tag_name().name() {
                    "t" => t.push_str(c.text().unwrap_or("")),
                    "tab" => t.push(' '),
                    "br" | "cr" => t.push('\n'),
                    "blip" => {
                        if let Some(from) = attr(c, "embed").and_then(target) {
                            let path = join(under, &format!("Attachments/{title} {}.{}", pictures.len() + 1, ext(from)));
                            t.push_str(&format!("![[{path}]]"));
                            pictures.push((from.trim_start_matches('/').trim_start_matches("word/").to_string(), path));
                        }
                    }
                    _ => {}
                }
            }
            match runs.last_mut().filter(|l| l.1 == look && l.2 == url) {
                Some(l) => l.0.push_str(&t),
                None => runs.push((t, look, url)),
            }
        }
        let mut o = String::new();
        for (t, look, url) in runs {
            let core = t.trim();
            if core.is_empty() {
                o.push_str(&t);
                continue;
            }
            let start = t.len() - t.trim_start().len();
            let mut s = core.to_string();
            for (on, m) in look.into_iter().zip(["**", "*", "~~"]) {
                if on && !core.contains(['\n', '[']) {
                    s = format!("{m}{s}{m}");
                }
            }
            if let Some(u) = url {
                s = format!("[{s}]({u})");
            }
            o.push_str(&format!("{}{s}{}", &t[..start], &t[start + core.len()..]));
        }
        o
    };
    let mut text = String::new();
    let mut listed = false;
    let mut counts: std::collections::HashMap<(&str, usize), usize> = std::collections::HashMap::new();
    for n in doc.descendants().filter(|n| matches!(n.tag_name().name(), "p" | "tbl") && over(*n, "tbl").is_none() && over(*n, "Fallback").is_none()) {
        if n.tag_name().name() == "tbl" {
            for (i, r) in all(n, "tr").filter(|r| over(*r, "tbl") == Some(n)).enumerate() {
                let cells: Vec<String> = r.children().filter(|c| c.tag_name().name() == "tc").map(|c| all(c, "p").map(&mut inline).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("<br>").replace('|', "\\|").replace('\n', "<br>")).collect();
                text.push_str(&format!("{}| {} |\n", if i == 0 { "\n" } else { "" }, cells.join(" | ")));
                if i == 0 {
                    text.push_str(&format!("|{}\n", " --- |".repeat(cells.len())));
                }
            }
            listed = false;
            continue;
        }
        let line = inline(n);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let look = tag(n, "pPr");
        let style = look.and_then(|x| attr(tag(x, "pStyle")?, "val")).unwrap_or("").to_lowercase();
        let level = if style == "title" { Some(1) } else { style.strip_prefix("heading").and_then(|x| x.trim().parse::<usize>().ok()).map(|x| x.clamp(1, 6)) };
        let item = look.and_then(|x| tag(x, "numPr")).and_then(|x| Some((attr(tag(x, "numId")?, "val")?, tag(x, "ilvl").and_then(|l| attr(l, "val")).unwrap_or("0")))).filter(|x| x.0 != "0" && level.is_none());
        if !(listed && item.is_some()) && !text.is_empty() {
            text.push('\n');
        }
        listed = item.is_some();
        match (level, item) {
            (Some(l), _) => text.push_str(&format!("{} {}\n", "#".repeat(l), line.replace('\n', " "))),
            (_, Some((num, at))) => {
                let deep = at.parse().unwrap_or(0).min(8);
                let pad = "    ".repeat(deep);
                counts.retain(|k, _| k.0 != num || k.1 <= deep);
                let n = counts.entry((num, deep)).or_default();
                *n += 1;
                let mark = if bulleted(num, at) { "-".to_string() } else { format!("{n}.") };
                text.push_str(&format!("{pad}{mark} {}\n", line.replace('\n', &format!("\n{pad}  "))));
            }
            _ => text.push_str(&format!("{line}\n")),
        }
    }
    for (from, path) in pictures {
        if let Some(bytes) = part(&format!("word/{from}")) {
            out.push(Item { path, bytes });
        }
    }
    out.push(Item { path: join(under, &format!("{title}.md")), bytes: text.into_bytes() });
    Ok(())
}

fn unused(path: String, taken: &mut HashSet<String>) -> String {
    let e = ext(&path);
    let (base, e) = if e.is_empty() { (path.as_str(), e) } else { (bare(&path), format!(".{e}")) };
    let mut p = path.clone();
    let mut n = 2;
    while !taken.insert(p.to_lowercase()) {
        p = format!("{base} {n}{e}");
        n += 1;
    }
    p
}

pub fn convert(items: Vec<Item>) -> Result<Vec<Item>, String> {
    let kept: HashSet<String> = items.iter().filter(|i| ext(&i.path) == "json").map(|i| bare(&i.path).to_string()).collect();
    let words = !items.iter().any(|i| matches!(ext(&i.path).as_str(), "md" | "markdown" | "html" | "htm" | "enex" | "json"));
    let mut made = Vec::new();
    for i in items {
        let (kind, under) = (ext(&i.path), tidy(dir(&i.path)));
        let name = bare(i.path.rsplit('/').next().unwrap_or(&i.path));
        let bundle = dir(&i.path).ends_with(".textbundle");
        match kind.as_str() {
            "enex" => evernote(&String::from_utf8_lossy(&i.bytes), &under, &mut made)?,
            "docx" if words => word(&i.bytes, &clean(name), &under, &mut made)?,
            "json" if bundle => {}
            "json" => match serde_json::from_slice::<Value>(&i.bytes).ok().and_then(|v| keep(&v, name)) {
                Some((title, text)) => made.push(Item { path: join(&under, &format!("{}.md", clean(&title))), bytes: text.into_bytes() }),
                None => made.push(Item { path: tidy(&i.path), bytes: i.bytes }),
            },
            "html" | "htm" if kept.contains(bare(&i.path)) => {}
            "html" | "htm" => made.push(Item { path: join(&under, &format!("{}.md", clean(unnotion(name)))), bytes: links(&html::markdown(&String::from_utf8_lossy(&i.bytes))).into_bytes() }),
            "md" | "markdown" | "txt" => {
                let path = if bundle && name == "text" { format!("{under}.md") } else { join(&under, &format!("{}.md", clean(unnotion(name)))) };
                made.push(Item { path, bytes: links(&String::from_utf8_lossy(&i.bytes)).into_bytes() });
            }
            _ => made.push(Item { path: tidy(&i.path), bytes: i.bytes }),
        }
    }
    let mut taken = HashSet::new();
    Ok(made.into_iter().filter(|i| !i.path.is_empty()).map(|i| Item { path: unused(i.path, &mut taken), bytes: i.bytes }).collect())
}

pub fn run(from: &Path, taken: impl Fn(&str) -> bool, cmd: &Sender<Cmd>) -> Result<(usize, String), String> {
    let items = convert(read(from)?)?;
    let notes = items.iter().filter(|i| ext(&i.path) == "md").count();
    if notes == 0 {
        return Err(tr("There are no notes in that to import").into());
    }
    let name = clean(&from.file_stem().unwrap_or_default().to_string_lossy());
    let base = format!("Imported/{}", if name.is_empty() { tr("Notes") } else { &name });
    let mut into = base.clone();
    let mut n = 2;
    while taken(&into) {
        into = format!("{base} {n}");
        n += 1;
    }
    cmd.send(Cmd::Add(items.into_iter().map(|i| (join(&into, &i.path), i.bytes)).collect())).map_err(|e| e.to_string())?;
    Ok((notes, into))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let items = files.iter().map(|(p, t)| Item { path: p.to_string(), bytes: t.as_bytes().to_vec() }).collect();
        convert(items).unwrap().into_iter().map(|i| (i.path, String::from_utf8(i.bytes).unwrap())).collect()
    }

    #[test]
    fn notion_ids_leave_names_and_links() {
        let id = "0123456789abcdef0123456789abcdef";
        let out = made(&[(&format!("Trip {id}.md"), &format!("[Plan](Trip%20{id}/Plan%20{id}.md) [w](https://a.com/x%20y)"))]);
        assert_eq!(out, [("Trip.md".to_string(), "[Plan](Trip/Plan.md) [w](https://a.com/x%20y)".to_string())]);
    }

    #[test]
    fn keep_and_evernote_keep_their_tags_and_ticks() {
        let out = made(&[
            ("Keep/a.json", r#"{"title":"Buy","listContent":[{"text":"milk","isChecked":true}],"labels":[{"name":"home jobs"}]}"#),
            ("Keep/a.html", "<p>same note</p>"),
            ("Keep/b.json", r#"{"textContent":"gone","isTrashed":true}"#),
            ("e.enex", "<?xml version=\"1.0\"?><!DOCTYPE en-export SYSTEM \"x\"><en-export><note><title>Old</title><content><![CDATA[<en-note><h1>Head</h1><div><en-todo checked=\"false\"/>call</div></en-note>]]></content><created>20240305T101010Z</created><tag>work</tag></note></en-export>"),
        ]);
        assert_eq!(out[0].0, "Keep/Buy.md");
        assert!(out[0].1.contains("- home-jobs") && out[0].1.ends_with("- [x] milk\n"), "{}", out[0].1);
        assert_eq!(out[1].0, "Keep/b.json");
        assert_eq!(out[2].0, "Old.md");
        assert!(out[2].1.contains("created: 2024-03-05") && out[2].1.contains("# Head") && out[2].1.contains("- [ ] call"), "{}", out[2].1);
    }

    #[test]
    fn bundles_become_notes_and_names_never_clash_or_escape() {
        let out = made(&[("Bear/My idea.textbundle/text.md", "hi"), ("Bear/My idea.textbundle/info.json", "{}"), ("x.txt", "1"), ("x.md", "2"), ("../../etc/y.md", "3")]);
        assert_eq!(out.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Bear/My idea.md", "x.md", "x 2.md", "etc/y.md"]);
    }
}
