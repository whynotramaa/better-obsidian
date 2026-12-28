use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;

use crate::bits::{self, Desk};
use crate::note::{Hit, Index};
use crate::vault::{self, Cmd, Event};

const HELP: &str = "Mike keeps notes as plain Markdown files.

mike [FOLDER]                       Open the app
mike export NOTE FILE [FOLDER]      Save a note as .pdf, .docx or .html
mike help                           Show this text

FOLDER is your vault. Without it, Mike uses the folder you are in.";

fn index(root: PathBuf) -> Result<Arc<Index>, String> {
    let (tx, rx) = channel();
    let cmd = vault::start(Arc::new(move |e| drop(tx.send(e))));
    cmd.send(Cmd::Open(root)).map_err(|e| e.to_string())?;
    loop {
        match rx.recv().map_err(|e| e.to_string())? {
            Event::Index(ix) => return Ok(ix),
            Event::Toast(e) => return Err(e),
            _ => {}
        }
    }
}

fn export(note: &str, file: &str, root: PathBuf) -> Result<(), String> {
    let ix = index(root.clone())?;
    let Some(Hit::Note(i)) = ix.find("", note, false) else { return Err(format!("There is no note called \"{note}\".")) };
    let n = ix.notes[i as usize].clone();
    let kind = Path::new(file).extension().and_then(|x| x.to_str()).unwrap_or("");
    let desk = Desk { ix, root, web: false, style: bits::paper_style() };
    std::fs::write(file, desk.export(kind, &n.path, &n.title, "", &n.text)?).map_err(|e| e.to_string())
}

pub fn run(args: &[String]) -> Option<i32> {
    let here = |i: usize| args.get(i).map_or_else(|| ".".into(), PathBuf::from);
    let done = match args.first()?.as_str() {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(())
        }
        "export" if args.len() >= 3 => export(&args[1], &args[2], here(3)),
        "export" => Err("Say which note and which file, such as: mike export \"Trip\" trip.pdf".into()),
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
