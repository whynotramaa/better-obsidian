use serde_json::{Value, json};

use crate::app::clean;
use crate::find;
use crate::lock;
use crate::note::{Hit, Index, Note, join};

pub struct Op {
    pub name: &'static str,
    pub about: &'static str,
    pub args: &'static [(&'static str, &'static str)],
    pub writes: bool,
}

pub const OPS: [Op; 7] = [
    Op { name: "list", about: "List the notes, optionally inside one folder", args: &[("folder", "Folder to list")], writes: false },
    Op { name: "search", about: "Find notes by the words in them", args: &[("query", "Words, tag:, path: or [property:value]")], writes: false },
    Op { name: "read", about: "Read one note", args: &[("note", "Name or path of the note")], writes: false },
    Op { name: "tasks", about: "List the tasks that are not done", args: &[], writes: false },
    Op { name: "new", about: "Make a note", args: &[("name", "Name, with folders if wanted"), ("text", "Markdown")], writes: true },
    Op { name: "write", about: "Replace the text of a note", args: &[("note", "Name or path of the note"), ("text", "Markdown")], writes: true },
    Op { name: "append", about: "Add text to the end of a note", args: &[("note", "Name or path of the note"), ("text", "Markdown")], writes: true },
];

#[derive(Debug, PartialEq)]
pub enum How {
    New,
    Replace,
    Append,
}

pub struct Write {
    pub path: String,
    pub text: String,
    pub how: How,
}

pub fn free(ix: &Index, name: &str) -> String {
    let parts: Vec<String> = name.trim_end_matches(".md").split('/').map(clean).filter(|p| !p.is_empty()).collect();
    let base = if parts.is_empty() { "Untitled".to_string() } else { parts.join("/") };
    let mut path = format!("{base}.md");
    let mut n = 2;
    while ix.ids.keys().any(|k| k.eq_ignore_ascii_case(&path)) {
        path = format!("{base} {n}.md");
        n += 1;
    }
    path
}

fn open<'a>(ix: &'a Index, name: &str) -> Result<&'a Note, String> {
    let Some(Hit::Note(i)) = ix.find("", name, false).filter(|_| !name.is_empty()) else { return Err(format!("There is no note called \"{name}\".")) };
    let n = &ix.notes[i as usize];
    if lock::sealed(&n.text) { Err(format!("\"{name}\" is locked.")) } else { Ok(n) }
}

pub fn appended(old: &str, more: &str) -> String {
    let gap = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    format!("{old}{gap}{}\n", more.trim_end_matches('\n'))
}

pub fn call(ix: &Index, op: &str, args: &Value) -> Result<(Value, Option<Write>), String> {
    let arg = |k: &str| args[k].as_str().unwrap_or("");
    let need = |k: &str| args[k].as_str().filter(|v| !v.is_empty()).ok_or_else(|| format!("\"{k}\" is needed."));
    let write = |path: String, text: String, how: How| Ok((json!({ "path": path }), Some(Write { path, text, how })));
    let value = match op {
        "list" => {
            let folder = join(arg("folder").trim_matches('/'), "");
            let folder = if folder == "/" { String::new() } else { folder };
            json!(ix.notes.iter().filter(|n| n.path.starts_with(&folder)).map(|n| &*n.path).collect::<Vec<_>>())
        }
        "search" => json!(
            find::search(ix, need("query")?, 100)
                .iter()
                .filter_map(|f| {
                    let n = &ix.notes[f.id as usize];
                    (!lock::sealed(&n.text)).then(|| json!({ "path": &*n.path, "line": f.at.map_or("", |at| n.line_at(at as usize).trim()) }))
                })
                .collect::<Vec<_>>()
        ),
        "read" => {
            let n = open(ix, need("note")?)?;
            json!({ "path": &*n.path, "text": &*n.text })
        }
        "tasks" => json!(
            ix.notes
                .iter()
                .flat_map(|n| n.tasks.iter().filter(|t| !t.done()).map(move |t| json!({ "path": &*n.path, "text": &*t.text, "due": &*t.due })))
                .collect::<Vec<_>>()
        ),
        "new" => return write(free(ix, need("name")?), arg("text").to_string(), How::New),
        "write" => {
            let n = open(ix, need("note")?)?;
            return write(n.path.to_string(), need("text")?.to_string(), How::Replace);
        }
        "append" => {
            let n = open(ix, need("note")?)?;
            return write(n.path.to_string(), need("text")?.to_string(), How::Append);
        }
        _ => return Err(format!("There is nothing called \"{op}\".")),
    };
    Ok((value, None))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::note::parse;

    fn index() -> Index {
        let n = |p: &str, t: &str| Arc::new(parse(p.into(), t.into(), 0, 0));
        Index::build(vec![n("Trip.md", "pack\n- [ ] book train\n- [x] buy bag"), n("Work/Plan.md", "plan the trip"), n("Secret.md", "This note is locked in Mike.\n\n```mike-lock\nabc\n")], Vec::new(), Vec::new(), 1)
    }

    fn run(op: &str, args: Value) -> Result<(Value, Option<Write>), String> {
        call(&index(), op, &args)
    }

    #[test]
    fn reading_lists_searches_and_hides_locked_text() {
        assert_eq!(run("list", json!({ "folder": "Work" })).unwrap().0, json!(["Work/Plan.md"]));
        assert_eq!(run("tasks", json!({})).unwrap().0, json!([{ "path": "Trip.md", "text": "book train", "due": "" }]));
        assert_eq!(run("search", json!({ "query": "abc" })).unwrap().0, json!([]));
        assert!(run("read", json!({ "note": "Secret" })).is_err());
        assert!(run("append", json!({ "note": "Secret", "text": "x" })).is_err());
    }

    #[test]
    fn writes_are_planned_without_losing_text() {
        let w = run("append", json!({ "note": "Work/Plan", "text": "more\n\n" })).unwrap().1.unwrap();
        assert_eq!((w.path.as_str(), appended("plan the trip", &w.text).as_str(), w.how), ("Work/Plan.md", "plan the trip\nmore\n", How::Append));
        assert_eq!(run("new", json!({ "name": "trip" })).unwrap().1.unwrap().path, "trip 2.md");
        assert_eq!(run("new", json!({ "name": "../a:b/.hidden" })).unwrap().1.unwrap().path, "a b/hidden.md");
        assert!(run("write", json!({ "note": "Nope", "text": "x" })).is_err());
    }
}
