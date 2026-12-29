use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use serde_json::{Value, json};

use crate::api::{self, How};
use crate::server;
use crate::bits::{self, Desk};
use crate::clip;
use crate::import;
use crate::mcp;
use crate::note::{Hit, Index};
use crate::vault::{self, Cmd, Event};

const HELP: &str = "Mike keeps notes as plain Markdown files.

mike [FOLDER]                 Open the app
mike list [FOLDER]            List notes, or those in one folder
mike search WORDS             Find notes by the words in them
mike read NOTE                Print a note
mike tasks                    List the tasks that are not done
mike new NAME [TEXT]          Make a note
mike append NOTE TEXT         Add text to the end of a note
mike write NOTE TEXT          Replace the text of a note
mike import PATH              Bring in notes from Notion, Evernote, Keep, Bear, Word or files
mike export NOTE FILE         Save a note as .pdf, .docx or .html
mike publish FOLDER [VAULT]   Make a website from notes with publish: true
                              --only DIR takes a folder of notes, --domain NAME writes CNAME
mike clip ADDRESS             Save a web page as a note
mike mcp [--write]            Let AI tools read the vault over MCP, and change it with --write
mike serve [--port NUMBER]    Run the local API for other apps
mike help                     Show this text

--vault FOLDER sets the vault. Without it, Mike uses the folder you are in.
TEXT can be - to read it from the input.";

pub struct Store {
    pub ix: Arc<Index>,
    root: PathBuf,
    cmd: Sender<Cmd>,
    rx: Receiver<Event>,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        let (tx, rx) = channel();
        let cmd = vault::start(Arc::new(move |e| drop(tx.send(e))));
        cmd.send(Cmd::Open(root.clone())).map_err(|e| e.to_string())?;
        loop {
            match rx.recv().map_err(|e| e.to_string())? {
                Event::Index(ix) => return Ok(Store { ix, root, cmd, rx }),
                Event::Toast(e) => return Err(e),
                _ => {}
            }
        }
    }

    fn refresh(&mut self) -> Result<Option<String>, String> {
        let (done, wait) = channel();
        self.cmd.send(Cmd::Flush(done)).map_err(|e| e.to_string())?;
        wait.recv().map_err(|e| e.to_string())?;
        let mut made = None;
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Index(ix) => self.ix = ix,
                Event::Created(p) => made = Some(p),
                Event::Toast(why) | Event::Failed { why, .. } => return Err(why),
                _ => {}
            }
        }
        Ok(made)
    }

    pub fn run(&mut self, op: &str, args: &Value) -> Result<Value, String> {
        self.refresh()?;
        let (mut value, write) = api::call(&self.ix, op, args)?;
        let Some(w) = write else { return Ok(value) };
        let cmd = match self.ix.get(&w.path).filter(|_| w.how != How::New) {
            Some(n) => {
                let text = if w.how == How::Append { api::appended(&n.text, &w.text) } else { w.text };
                Cmd::Save { path: n.path.clone(), text, base: n.text.clone() }
            }
            None => Cmd::Create { path: w.path, text: w.text, open: true },
        };
        self.cmd.send(cmd).map_err(|e| e.to_string())?;
        if let Some(p) = self.refresh()? {
            value["path"] = p.into();
        }
        Ok(value)
    }

    fn import(&mut self, from: &Path) -> Result<(), String> {
        let ix = self.ix.clone();
        let (n, into) = import::run(from, |d| ix.dirs.iter().any(|x| x.eq_ignore_ascii_case(d)), &self.cmd)?;
        self.refresh()?;
        println!("Imported {n} notes into {into}");
        Ok(())
    }

    fn export(&self, note: &str, file: &str) -> Result<(), String> {
        let Some(Hit::Note(i)) = self.ix.find("", note, false) else { return Err(format!("There is no note called \"{note}\".")) };
        let n = self.ix.notes[i as usize].clone();
        let kind = Path::new(file).extension().and_then(|x| x.to_str()).unwrap_or("");
        let desk = Desk { ix: self.ix.clone(), root: self.root.clone(), web: false, style: bits::paper_style() };
        std::fs::write(file, desk.export(kind, &n.path, &n.title, "", &n.text)?).map_err(|e| e.to_string())
    }
}

fn shown(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or("");
    match v {
        Value::Array(l) => l.iter().map(shown).collect::<Vec<_>>().join("\n"),
        Value::String(t) => t.clone(),
        _ if v.get("due").is_some() => format!("{}: {} {}", s("path"), s("text"), s("due")).trim_end().to_string(),
        _ if v.get("line").is_some() => format!("{}: {}", s("path"), s("line")),
        _ if v.get("text").is_some() => s("text").trim_end_matches('\n').to_string(),
        _ => s("path").to_string(),
    }
}

fn input(t: &str) -> Result<String, String> {
    if t != "-" {
        return Ok(t.to_string());
    }
    std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())
}

fn command(name: &str, rest: &[String], root: PathBuf) -> Result<(), String> {
    if name == "export" {
        let [note, file] = rest else { return Err("Say which note and which file, such as: mike export \"Trip\" trip.pdf".into()) };
        return Store::open(root)?.export(note, file);
    }
    let Some(op) = api::OPS.iter().find(|o| o.name == name) else { return Err(format!("There is nothing called \"{name}\".")) };
    let mut args = json!({});
    for ((key, _), value) in op.args.iter().zip(rest) {
        args[*key] = input(value)?.into();
    }
    let out = shown(&Store::open(root)?.run(name, &args)?);
    if !out.is_empty() {
        println!("{out}");
    }
    Ok(())
}

fn serve(root: PathBuf, port: u16) -> Result<(), String> {
    let mut store = Store::open(root)?;
    let (l, key) = (server::listen(port)?, server::key()?);
    println!("Listening on http://127.0.0.1:{port}\nKey: {key}");
    server::serve(l, key, Arc::default(), move |op: &str, args: &Value| store.run(op, args));
    Ok(())
}

fn flag(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name).filter(|i| i + 1 < args.len())?;
    args.remove(i);
    Some(args.remove(i))
}

fn publish(out: &str, root: PathBuf, only: &str, domain: &str) -> Result<(), String> {
    let store = Store::open(root.clone())?;
    let n = crate::publish::publish(&store.ix, &root, Path::new(out), only.trim_end_matches('/'), domain).map_err(|e| e.to_string())?;
    println!("Published {n} notes to {out}");
    Ok(())
}

pub fn run(args: &[String]) -> Option<i32> {
    let mut args = args.to_vec();
    let root = flag(&mut args, "--vault").map_or_else(|| ".".into(), PathBuf::from);
    let writes = args.iter().position(|a| a == "--write").map(|i| args.remove(i)).is_some();
    let port = flag(&mut args, "--port").and_then(|p| p.parse().ok()).unwrap_or(server::PORT);
    let only = flag(&mut args, "--only").unwrap_or_default();
    let domain = flag(&mut args, "--domain").unwrap_or_default();
    let (name, rest) = args.split_first()?;
    let done = match name.as_str() {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(())
        }
        "serve" => serve(root, port),
        "publish" => match rest {
            [out] => publish(out, root, &only, &domain),
            [out, vault] => publish(out, vault.into(), &only, &domain),
            _ => Err("Say which folder the website goes into".into()),
        },
        "import" => match rest {
            [from] => Store::open(root).and_then(|mut s| s.import(Path::new(from))),
            _ => Err("Say which file or folder to import".into()),
        },
        "clip" => match rest {
            [url] => clip::note(&json!({ "url": url })).and_then(|n| Store::open(root)?.run("new", &n)).map(|v| println!("{}", shown(&v))),
            _ => Err("Say which web address".into()),
        },
        "mcp" => Store::open(root).and_then(|mut s| mcp::serve(writes, |op, args| s.run(op, args))),
        n if n == "export" || api::OPS.iter().any(|o| o.name == n) => command(n, rest, root),
        _ => return None,
    };
    Some(done.map_or_else(
        |e: String| {
            eprintln!("{e}");
            1
        },
        |()| 0,
    ))
}
