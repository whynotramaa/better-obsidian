use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use rune::{FileDialogOptions, Tx};

use crate::app::App;
use crate::html::{escape, from_md, unescape};
use crate::lang::{tr, trf, trn};
use crate::md;
use crate::note::{Hit, Index, Note, Val};
use crate::sync::{read, write};

const MANIFEST: &str = ".mike-site";
const SCRIPT: &str = "const up=document.body.dataset.up,q=document.getElementById('q'),nav=document.getElementById('nav');
function show(){const t=q.value.toLowerCase().split(/\\s+/).filter(Boolean);nav.textContent='';for(const[p,n,w]of NOTES){if(t.every(x=>w.includes(x))){const a=document.createElement('a');a.href=up+p;a.textContent=n;nav.append(a)}}}
q.addEventListener('input',show);show()
";
const CSS: &str = "body{max-width:none;margin:0;padding:0;display:flex;align-items:flex-start}aside{position:sticky;top:0;box-sizing:border-box;width:260px;height:100vh;overflow:auto;padding:24px 16px;border-right:1px solid #e3e1dd;font-size:15px}aside a{display:block;padding:4px 8px;border-radius:8px;text-decoration:none}aside a:hover{background:#f1f0ee}.home{font-weight:600}input[type=search]{box-sizing:border-box;width:100%;margin:8px 0;padding:6px 8px;border:1px solid #e3e1dd;border-radius:8px;background:none;color:inherit;font:inherit}main{box-sizing:border-box;flex:1;min-width:0;max-width:720px;margin:0 auto;padding:48px 24px}footer{margin-top:48px;border-top:1px solid #e3e1dd;font-size:15px}@media(prefers-color-scheme:dark){aside,footer,input[type=search]{border-color:#44464c}aside a:hover{background:#232428}}@media(max-width:700px){body{display:block}aside{position:static;width:auto;height:auto;max-height:40vh;border-right:0;border-bottom:1px solid #e3e1dd}}@media print{aside{display:none}}";

fn url(rel: &str) -> String {
    rel.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn page_of(path: &str) -> String {
    format!("{}.html", path.strip_suffix(".md").unwrap_or(path))
}

fn wanted(n: &Note, folder: &str) -> bool {
    if crate::lock::sealed(&n.text) {
        return false;
    }
    if !folder.is_empty() {
        return n.path.strip_prefix(folder).is_some_and(|r| r.starts_with('/'));
    }
    n.props.iter().any(|(k, v)| k == "publish" && matches!(v, Val::Bool(true)))
}

struct Page<'a> {
    body: String,
    links: BTreeSet<&'a str>,
    files: BTreeSet<&'a str>,
}

fn render<'a>(ix: &'a Index, n: &'a Note, out: &BTreeSet<&str>) -> Page<'a> {
    let text = n.text.replace(['\u{1}', '\u{2}'], " ");
    let note = crate::note::parse(n.path.clone(), text.into(), 0, 0);
    let (t, up) = (&*note.text, "../".repeat(n.path.matches('/').count()));
    let (mut links, mut files) = (BTreeSet::new(), BTreeSet::new());
    let mut md_text = String::new();
    let mut at = md::front(t);
    for l in &note.links {
        if l.at.start < at {
            continue;
        }
        let raw = &t[l.at.clone()];
        let inner = raw.trim_start_matches('!');
        let label = if l.md {
            inner.get(1..inner.rfind("](").unwrap_or(1)).unwrap_or("").to_string()
        } else {
            let inner = inner.trim_start_matches("[[").trim_end_matches("]]");
            inner.split_once('|').map_or_else(|| inner.replace('#', " \u{203a} ").trim_start_matches(" \u{203a} ").to_string(), |x| x.1.to_string())
        }
        .replace(['[', ']', '\\'], "");
        let new = match ix.find(&n.path, &l.target, l.md) {
            Some(Hit::Note(i)) if out.contains(&*ix.notes[i as usize].path) => {
                let to = &*ix.notes[i as usize].path;
                let anchor = if l.sub.is_empty() { String::new() } else { format!("#{}", url(&md::slug(&l.sub))) };
                let same = to == &*n.path && !anchor.is_empty();
                if !same {
                    links.insert(to);
                }
                let href = if same { anchor } else { format!("{up}{}{anchor}", url(&page_of(to))) };
                format!("[{label}]({href})")
            }
            Some(Hit::File(i)) if !["html", "htm", "xhtml", "js", "mjs"].iter().any(|x| ix.files[i as usize].to_ascii_lowercase().ends_with(&format!(".{x}"))) => {
                let file = &*ix.files[i as usize];
                files.insert(file);
                let href = format!("{up}{}", url(file));
                if l.embed && crate::block::is_image(file) {
                    format!("\u{1}{href}\u{2}")
                } else {
                    format!("[{}]({href})", if label.is_empty() { file } else { &label })
                }
            }
            _ => label,
        };
        md_text.push_str(&t[at..l.at.start]);
        md_text.push_str(&new);
        at = l.at.end;
    }
    md_text.push_str(&t[at..]);
    let body = from_md(&md_text).replace('\u{1}', "<img alt=\"\" src=\"").replace('\u{2}', "\">");
    Page { body, links, files }
}

fn words(body: &str, title: &str) -> String {
    let mut seen = BTreeSet::new();
    let visible = body.split('<').map(|s| s.split_once('>').map_or(s, |x| x.1));
    for part in visible.chain([title]) {
        seen.extend(unescape(part).to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string));
    }
    seen.into_iter().collect::<Vec<_>>().join(" ")
}

fn html(path: &str, title: &str, body: &str) -> String {
    let (up, title) = ("../".repeat(path.matches('/').count()), escape(title));
    let head = if body.trim_start().starts_with("<h1") { String::new() } else { format!("<h1>{title}</h1>\n") };
    format!("<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{title}</title>\n<link rel=\"stylesheet\" href=\"{up}style.css\">\n<body data-up=\"{up}\">\n<aside><a class=\"home\" href=\"{up}index.html\">Home</a><input type=\"search\" id=\"q\" placeholder=\"Search\" aria-label=\"Search\"><nav id=\"nav\"></nav></aside>\n<main>\n{head}{body}</main>\n<script src=\"{up}notes.js\"></script>\n<script src=\"{up}search.js\"></script>\n</body>\n</html>\n")
}

fn fail(why: &str) -> io::Error {
    io::Error::other(why.to_string())
}

fn old_files(to: &Path) -> io::Result<String> {
    if let Some(m) = read(&to.join(MANIFEST))? {
        return Ok(String::from_utf8_lossy(&m).into_owned());
    }
    match fs::read_dir(to) {
        Ok(d) => {
            for e in d {
                if !matches!(e?.file_name().to_str(), Some(".git" | ".nojekyll" | "CNAME")) {
                    return Err(fail(tr("Pick an empty folder, or one Mike published to before")));
                }
            }
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        Err(_) => {}
    }
    Ok(String::new())
}

pub fn publish(ix: &Index, root: &Path, to: &Path, folder: &str, domain: &str) -> io::Result<usize> {
    let (root, to) = (fs::canonicalize(root)?, std::path::absolute(to)?);
    if to.starts_with(&root) || root.starts_with(&to) {
        return Err(fail(tr("Pick a folder outside your notes")));
    }
    if !domain.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) {
        return Err(fail(&trf("\"{}\" is not a domain name", &[&domain])));
    }
    let notes: Vec<&Arc<Note>> = ix.notes.iter().filter(|n| wanted(n, folder)).collect();
    if notes.is_empty() {
        return Err(fail(tr("No note to publish. Add the property publish: true to a note")));
    }
    let old = old_files(&to)?;
    let out: BTreeSet<&str> = notes.iter().map(|n| &*n.path).collect();
    let pages: Vec<(&Arc<Note>, Page)> = notes.iter().map(|n| (*n, render(ix, n, &out))).collect();
    let mut back: HashMap<&str, BTreeMap<&str, &str>> = HashMap::new();
    for (n, p) in &pages {
        for l in &p.links {
            back.entry(l).or_default().insert(&n.path, &n.title);
        }
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut listed = Vec::new();
    for (n, p) in &pages {
        let path = page_of(&n.path);
        let mut body = p.body.clone();
        if let Some(from) = back.get(&*n.path) {
            let up = "../".repeat(path.matches('/').count());
            let list: String = from.iter().map(|(at, title)| format!("<li><a href=\"{up}{}\">{}</a></li>", url(&page_of(at)), escape(title))).collect();
            body.push_str(&format!("<footer><p>Linked from</p><ul>{list}</ul></footer>\n"));
        }
        listed.push((path.clone(), n.title.to_string(), words(&p.body, &n.title)));
        files.insert(path.clone(), html(&path, &n.title, &body).into_bytes());
    }
    listed.sort_by_cached_key(|n| n.1.to_lowercase());
    files.entry("index.html".into()).or_insert_with(|| {
        let list: String = listed.iter().map(|(p, t, _)| format!("<li><a href=\"{}\">{}</a></li>", url(p), escape(t))).collect();
        html("index.html", "Notes", &format!("<ul>{list}</ul>\n")).into_bytes()
    });
    let data: Vec<(String, &str, &str)> = listed.iter().map(|(p, t, w)| (url(p), &**t, &**w)).collect();
    files.insert("notes.js".into(), format!("const NOTES={};\n", serde_json::to_string(&data)?).into_bytes());
    files.insert("search.js".into(), SCRIPT.into());
    files.insert("style.css".into(), [crate::more::CSS, CSS].concat().into_bytes());
    let used: BTreeSet<&str> = pages.iter().flat_map(|(_, p)| p.files.iter().copied()).filter(|f| !files.contains_key(*f)).collect();
    for (rel, bytes) in &files {
        write(&to.join(rel), bytes)?;
    }
    for rel in &used {
        write(&to.join(rel), &fs::read(root.join(rel))?)?;
    }
    if !domain.is_empty() {
        write(&to.join("CNAME"), domain.as_bytes())?;
    }
    let now: BTreeSet<&str> = files.keys().map(String::as_str).chain(used).collect();
    for gone in old.lines().filter(|l| !now.contains(l) && l.split('/').all(|c| !c.is_empty() && !c.starts_with('.'))) {
        match fs::remove_file(to.join(gone)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    write(&to.join(MANIFEST), now.into_iter().collect::<Vec<_>>().join("\n").as_bytes())?;
    Ok(pages.len())
}

pub fn choose(a: &mut App, folder: String, domain: String, tx: &mut Tx) {
    a.flush();
    tx.open_folder(FileDialogOptions { title: tr("Choose a folder for the website").into(), ..Default::default() }, move |a: &mut App, r, tx| {
        let Some(to) = a.picked(r, tx) else { return };
        let (ix, Some(root), Some(me)) = (a.ix.clone(), a.root.clone(), a.me.clone()) else { return };
        std::thread::spawn(move || {
            let done = publish(&ix, &root, &to, &folder, &domain);
            me.update(move |a, tx| match done {
                Ok(n) => a.say(trn(n, "Published {} note", "Published {} notes"), tx),
                Err(e) => a.say(trf("Could not publish. {}", &[&e]), tx),
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::parse;

    #[test]
    fn only_chosen_notes_go_out_and_nothing_runs() {
        let d = std::env::temp_dir().join(format!("mike-publish-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (root, to) = (d.join("vault"), d.join("site"));
        write(&root.join("used.png"), b"png").unwrap();
        write(&root.join("unused.png"), b"png").unwrap();
        let note = |p: &str, t: &str| Arc::new(parse(p.into(), t.into(), 0, 0));
        let ix = Index::build(vec![
            note("A.md", "---\npublish: true\n---\n<script>alert(1)</script> [x](javascript:alert(2)) [[B|bee]] [[Hidden]] [[Locked]]\n\n![[used.png]]\n"),
            note("Sub/B.md", "---\npublish: true\n---\nSee [[A]].\n"),
            note("Hidden.md", "secretword ![[unused.png]]\n"),
            note("Locked.md", "This note is locked in Mike.\n\n```mike-lock\nCIPHER\n```\n"),
        ], vec!["used.png".into(), "unused.png".into()], vec!["Sub".into()], 1);
        assert_eq!(publish(&ix, &root, &to, "", "notes.example.com").unwrap(), 2);
        let got = |p: &str| fs::read_to_string(to.join(p)).unwrap();
        let a = got("A.html");
        assert!(!a.contains("<script>alert") && a.contains("&lt;script&gt;") && !a.contains("href=\"javascript"));
        assert!(a.contains("<a href=\"Sub/B.html\">bee</a>") && a.contains("Hidden") && !a.contains("Hidden.html") && !a.contains("Locked.html"));
        assert!(a.contains("<img alt=\"\" src=\"used.png\">") && a.contains("Linked from"));
        assert!(got("Sub/B.html").contains("<a href=\"../A.html\">A</a>"));
        assert!(!got("notes.js").contains("secretword") && got("CNAME") == "notes.example.com");
        assert!(to.join("used.png").exists() && !to.join("unused.png").exists() && !to.join("Hidden.html").exists());
        assert_eq!(publish(&ix, &root, &to, "Sub", "").unwrap(), 1);
        assert!(!to.join("A.html").exists() && !to.join("used.png").exists() && to.join("CNAME").exists());
        assert!(publish(&ix, &root, &root.join("out"), "", "").is_err());
        fs::remove_dir_all(d).unwrap();
    }
}
