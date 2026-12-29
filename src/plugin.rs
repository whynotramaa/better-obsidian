use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rhai::{Dynamic, Engine, EvalAltResult, Position};
use rune::Tx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lang::{tr, trf};
use crate::api::{self, Write};
use crate::app::{App, Ask, Menu, PALETTE, mi};
use crate::note::Index;
use crate::vault::{self, data_dir};

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grant {
    pub hash: u64,
    pub read: bool,
    pub write: bool,
}

#[derive(Debug, PartialEq)]
pub enum Need {
    Read,
    Write,
}

#[derive(Default)]
pub struct Outcome {
    pub said: Vec<String>,
    pub writes: Vec<Write>,
    pub need: Option<Need>,
}

type Host = Result<Dynamic, Box<EvalAltResult>>;

struct State {
    ix: Arc<Index>,
    grant: Grant,
    out: Outcome,
}

impl State {
    fn call(&mut self, op: &str, args: Value) -> Host {
        let writes = api::OPS.iter().any(|o| o.name == op && o.writes);
        let need = if writes { Need::Write } else { Need::Read };
        let has = if writes { self.grant.write } else { self.grant.read };
        if !has {
            self.out.need = Some(need);
            return Err(Box::new(EvalAltResult::ErrorTerminated(Dynamic::UNIT, Position::NONE)));
        }
        let (value, write) = api::call(&self.ix, op, &args)?;
        self.out.writes.extend(write);
        rhai::serde::to_dynamic(value)
    }
}

fn sandbox() -> Engine {
    let mut e = Engine::new();
    e.disable_symbol("eval");
    e.set_max_operations(20_000_000);
    e.set_max_call_levels(64);
    e.set_max_string_size(10_000_000);
    e.set_max_array_size(200_000);
    e.set_max_map_size(200_000);
    let end = Instant::now() + Duration::from_secs(5);
    e.on_progress(move |_| (Instant::now() > end).then_some(Dynamic::UNIT));
    e
}

pub fn run(src: &str, ix: Arc<Index>, current: &str, grant: Grant) -> Result<Outcome, String> {
    let mut e = sandbox();
    let state = Rc::new(RefCell::new(State { ix, grant, out: Outcome::default() }));
    for op in &api::OPS {
        let (s, name) = (state.clone(), if op.name == "new" { "create" } else { op.name });
        let keys: Vec<&str> = op.args.iter().map(|a| a.0).collect();
        let call = move |values: &[&str]| s.borrow_mut().call(op.name, keys.iter().zip(values).map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>().into());
        match op.args.len() {
            0 => e.register_fn(name, move || call(&[])),
            1 => e.register_fn(name, move |a: &str| call(&[a])),
            _ => e.register_fn(name, move |a: &str, b: &str| call(&[a, b])),
        };
    }
    let (s, path) = (state.clone(), current.to_string());
    e.register_fn("current", move || -> Host {
        s.borrow_mut().call("read", json!({ "note": path }))
    });
    let s = state.clone();
    e.register_fn("say", move |t: &str| s.borrow_mut().out.said.push(t.to_string()));
    let done = e.run(src);
    drop(e);
    let out = std::mem::take(&mut state.borrow_mut().out);
    match done {
        Err(why) if out.need.is_none() => Err(why.to_string()),
        Err(_) => Ok(Outcome { need: out.need, ..Outcome::default() }),
        Ok(()) => Ok(out),
    }
}

pub type Grants = HashMap<String, Grant>;

fn folder() -> PathBuf {
    data_dir().join("plugins")
}

impl App {
    pub fn plugin_menu(&mut self) {
        let Some(me) = self.me.clone() else { return };
        std::thread::spawn(move || {
            let dir = folder();
            let made = std::fs::create_dir_all(&dir);
            let mut names: Vec<String> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".rhai")?.to_string()))
                .collect();
            names.sort();
            me.update(move |a: &mut App, tx| {
                if let Err(e) = made {
                    return a.say(trf("The plugins folder could not be made. {}", &[&e]), tx);
                }
                let mut items: Vec<_> = names.iter().map(|n| mi("commands", n, format!("plugin-run:{n}"))).collect();
                items.push(mi("reveal", tr("Open plugins folder"), "plugin-folder"));
                a.menu = Some(Menu { key: Some(PALETTE.into()), at: [0.0; 4], items, sel: 0 });
            });
        });
    }

    pub fn plugin_folder(&mut self, tx: &mut Tx) {
        let _ = tx.reveal_path(folder());
    }

    pub fn run_plugin(&mut self, name: &str) {
        let Some(me) = self.me.clone().filter(|_| self.root.is_some()) else { return };
        let (ix, name, current) = (self.ix.clone(), name.to_string(), self.note_path().unwrap_or_default());
        let held = self.set.grants.get(&name).copied().unwrap_or_default();
        std::thread::spawn(move || {
            let done = std::fs::read_to_string(folder().join(format!("{name}.rhai"))).map_err(|e| e.to_string()).and_then(|src| {
                let hash = vault::hash(&src);
                let grant = if held.hash == hash { held } else { Grant { hash, ..Grant::default() } };
                Ok((run(&src, ix, &current, grant)?, grant))
            });
            me.update(move |a: &mut App, tx| match done {
                Err(e) => a.say(trf("{} stopped. {}", &[&name, &e]), tx),
                Ok((out, mut grant)) => match out.need {
                    Some(need) => {
                        match need {
                            Need::Read => grant.read = true,
                            Need::Write => grant.write = true,
                        }
                        let body = tr("It can reach every note that is not locked. It cannot use the internet or files outside your notes.").to_string();
                        a.asking = Some((name.clone(), grant));
                        a.ask = Some(Ask::Sure { title: trf(if need == Need::Read { "Let {} read your notes?" } else { "Let {} change your notes?" }, &[&name]), body, yes: tr("Allow").into(), act: "plugin-allow".into() });
                    }
                    None => {
                        for w in out.writes {
                            a.apply(w, tx);
                        }
                        if !out.said.is_empty() {
                            a.say(out.said.join("\n"), tx);
                        }
                    }
                },
            });
        });
    }

    pub fn allow_plugin(&mut self) {
        if let Some((name, grant)) = self.asking.take() {
            self.set.grants.insert(name.clone(), grant);
            self.store();
            self.run_plugin(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::parse;

    fn go(src: &str, read: bool, write: bool) -> Result<Outcome, String> {
        let ix = Index::build(vec![Arc::new(parse("A.md".into(), "- [ ] one".into(), 0, 0))], Vec::new(), Vec::new(), 1);
        run(src, Arc::new(ix), "A.md", Grant { hash: 0, read, write })
    }

    #[test]
    fn a_plugin_asks_before_it_reads_or_changes() {
        assert_eq!(go("say(read(\"A\").text)", false, false).unwrap().need, Some(Need::Read));
        assert_eq!(go("say(\"hi\"); try { current() } catch {} say(\"after\")", false, false).unwrap().said, Vec::<String>::new());
        let out = go("say(tasks()[0].text); append(\"A\", \"x\")", true, false).unwrap();
        assert_eq!((out.need, out.writes.len(), out.said.len()), (Some(Need::Write), 0, 0));
        let out = go("say(tasks()[0].text); append(\"A\", \"x\"); create(\"B\", list(\"\")[0])", true, true).unwrap();
        assert_eq!((out.said, out.writes.len()), (vec!["one".to_string()], 2));
    }

    #[test]
    fn a_plugin_cannot_run_forever_or_leave_the_sandbox() {
        assert!(go("loop {}", true, true).is_err());
        assert!(go("eval(\"1\")", true, true).is_err());
        assert!(go("import \"x\" as y;", true, true).is_err());
        assert!(go("append(\"A\", \"x\"); throw \"no\"", true, true).is_err());
    }
}
