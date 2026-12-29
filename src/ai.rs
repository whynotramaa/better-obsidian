use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{AppHandle, Cursor, El, ScrollSpec, TextEdit, Tx, col, el, row, text};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lang::{tr, trf};
use crate::app::{App, View};
use crate::block::{icon_btn, seg};
use crate::note::{self, Index, Note, Val};
use crate::theme::{SMALL, SMALL_M, UI, UI_R, Wt, ts};
use crate::ui::{button, field, heading, overlay, setting};
use crate::vault::{data_dir, hash, write_atomic};

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Provider {
    #[default]
    Off,
    Local,
    Anthropic,
    OpenAi,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: Provider,
    pub address: String,
    pub model: String,
    pub embed: String,
    pub whisper: String,
}

const LOCAL: &str = "http://localhost:11434/v1";
const CLAUDE: [&str; 3] = ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"];

impl Config {
    fn base(&self) -> &str {
        match self.provider {
            Provider::Anthropic => "https://api.anthropic.com/v1",
            Provider::OpenAi => "https://api.openai.com/v1",
            _ if self.address.trim().is_empty() => LOCAL,
            _ => self.address.trim().trim_end_matches('/'),
        }
    }

    fn model(&self) -> &str {
        match self.model.trim() {
            "" if self.provider == Provider::Anthropic => CLAUDE[0],
            m => m,
        }
    }

    pub fn meaning(&self) -> bool {
        self.provider == Provider::Local && !self.embed.trim().is_empty()
    }
}

fn key_file(p: Provider) -> PathBuf {
    data_dir().join(if p == Provider::Anthropic { "anthropic.key" } else { "openai.key" })
}

fn key(p: Provider) -> Option<String> {
    if !matches!(p, Provider::Anthropic | Provider::OpenAi) {
        return None;
    }
    std::fs::read_to_string(key_file(p)).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

fn save_key(p: Provider, k: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    write_atomic(&key_file(p), k.as_bytes(), true)
}

#[derive(Clone)]
pub struct Passage {
    pub path: Arc<str>,
    pub at: usize,
    pub text: String,
}

#[derive(Default)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    pub docs: Vec<(Arc<str>, String)>,
    pub schema: Option<Value>,
}

#[derive(PartialEq, Debug)]
pub enum Piece {
    Text(String),
    Cite(usize, usize, String),
    Stop(String),
    Error(String),
    Done,
}

pub fn body(cfg: &Config, p: &Prompt) -> (Vec<(&'static str, String)>, Value) {
    if cfg.provider != Provider::Anthropic {
        let messages = json!([{ "role": "system", "content": p.system }, { "role": "user", "content": p.user }]);
        return (Vec::new(), json!({ "model": cfg.model(), "messages": messages, "stream": true }));
    }
    let mut content: Vec<Value> = p.docs.iter().map(|(path, t)| json!({ "type": "document", "source": { "type": "text", "media_type": "text/plain", "data": t }, "title": &**path, "citations": { "enabled": true } })).collect();
    content.push(json!({ "type": "text", "text": p.user }));
    let mut b = json!({ "model": cfg.model(), "max_tokens": 64000, "stream": true, "system": p.system, "messages": [{ "role": "user", "content": content }] });
    let mut head = vec![("anthropic-version", "2026-10-21".to_string())];
    if cfg.model() != CLAUDE[2] {
        b["fallbacks"] = json!("default");
        head.push(("anthropic-beta", "server-side-fallback-2026-07-01".into()));
    }
    b["output_config"] = match &p.schema {
        Some(s) => json!({ "effort": "low", "format": { "type": "json_schema", "schema": s } }),
        None => json!({ "effort": "medium" }),
    };
    (head, b)
}

pub fn piece(anthropic: bool, line: &str) -> Option<Piece> {
    let data = line.strip_prefix("data:")?.trim();
    if data == "[DONE]" {
        return Some(Piece::Done);
    }
    let v: Value = serde_json::from_str(data).ok()?;
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    if !anthropic {
        if let Some(e) = v.get("error") {
            return Some(Piece::Error(s(&e["message"])));
        }
        let c = &v["choices"][0];
        return match c["delta"]["content"].as_str() {
            Some(t) if !t.is_empty() => Some(Piece::Text(t.into())),
            _ => c["finish_reason"].as_str().map(|r| Piece::Stop(if r == "length" { "max_tokens".into() } else { r.into() })),
        };
    }
    let d = &v["delta"];
    match v["type"].as_str()? {
        "content_block_delta" if d["type"] == "text_delta" => Some(Piece::Text(s(&d["text"]))),
        "content_block_delta" if d["type"] == "citations_delta" => {
            let c = &d["citation"];
            Some(Piece::Cite(c["document_index"].as_u64()? as usize, c["start_char_index"].as_u64()? as usize, s(&c["cited_text"])))
        }
        "message_delta" => d["stop_reason"].as_str().map(|r| Piece::Stop(r.into())),
        "message_stop" => Some(Piece::Done),
        "error" => Some(Piece::Error(s(&v["error"]["message"]))),
        _ => None,
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(180))).timeout_recv_body(Some(Duration::from_secs(600))).max_redirects(0).http_status_as_error(false).build().into()
}

fn status(code: u16, retry: Option<&str>) -> String {
    match code {
        401 | 403 => tr("The key was not accepted").into(),
        404 => tr("That model or address was not found").into(),
        429 => retry.map_or(tr("The service asked to slow down. Try again in a moment").into(), |s| trf("The service asked to slow down. Try again in {} seconds", &[&s])),
        529 => tr("The service is busy. Try again in a moment").into(),
        n => trf("The service answered with error {}", &[&n]),
    }
}

fn check(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, base: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    let r = r.map_err(|_| trf("Could not reach {}", &[&base]))?;
    if r.status().is_success() {
        return Ok(r);
    }
    let retry = r.headers().get("retry-after").and_then(|v| v.to_str().ok());
    Err(status(r.status().as_u16(), retry))
}

fn post(base: &str, path: &str, key: Option<&str>, anthropic: bool, head: &[(&str, String)], body: &[u8], kind: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err(tr("The address must start with http:// or https://").into());
    }
    let mut q = agent().post(format!("{base}{path}")).header("content-type", kind);
    if let Some(k) = key {
        q = if anthropic { q.header("x-api-key", k) } else { q.header("authorization", format!("Bearer {k}")) };
    }
    for (n, v) in head {
        q = q.header(*n, v);
    }
    check(q.send(body), base)
}

fn json_post(base: &str, path: &str, key: Option<&str>, v: &Value) -> Result<Value, String> {
    let mut r = post(base, path, key, false, &[], v.to_string().as_bytes(), "application/json")?;
    let t = r.body_mut().with_config().limit(64 << 20).read_to_string().map_err(|_| tr("The answer could not be read").to_string())?;
    serde_json::from_str(&t).map_err(|_| tr("The answer could not be read").into())
}

pub fn call(cfg: &Config, base: &str, key: Option<&str>, p: &Prompt, stop: &AtomicBool, mut on: impl FnMut(Piece)) -> Result<(), String> {
    let anthropic = cfg.provider == Provider::Anthropic;
    if cfg.model().is_empty() {
        return Err(tr("Choose a model in AI settings").into());
    }
    let (head, b) = body(cfg, p);
    let mut r = post(base, if anthropic { "/messages" } else { "/chat/completions" }, key, anthropic, &head, b.to_string().as_bytes(), "application/json")?;
    for line in BufReader::new(r.body_mut().as_reader()).lines() {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let line = line.map_err(|_| tr("The answer stopped early").to_string())?;
        match piece(anthropic, &line) {
            Some(Piece::Done) => return Ok(()),
            Some(Piece::Error(why)) => return Err(why),
            Some(Piece::Stop(r)) if r == "refusal" => return Err(tr("The model declined to answer").into()),
            Some(Piece::Stop(r)) if r == "max_tokens" => return Err(tr("The answer was cut off at its length limit").into()),
            Some(Piece::Stop(r)) if r == "schema_enforcement_failed" => return Err(tr("The model did not answer in the right shape. Try again").into()),
            Some(x) => on(x),
            None => {}
        }
    }
    Ok(())
}

fn embed(base: &str, model: &str, input: &[String]) -> Result<Vec<Vec<f32>>, String> {
    let v = json_post(base, "/embeddings", None, &json!({ "model": model, "input": input }))?;
    let out: Vec<Vec<f32>> = v["data"].as_array().map(|a| a.iter().map(|x| x["embedding"].as_array().map(|n| n.iter().filter_map(|n| n.as_f64()).map(|n| n as f32).collect()).unwrap_or_default()).collect()).unwrap_or_default();
    if out.len() == input.len() { Ok(out) } else { Err(tr("The local server did not return embeddings. Check the embedding model").into()) }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let len = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    dot / (len(a) * len(b)).max(f32::MIN_POSITIVE)
}

fn open_notes(ix: &Index) -> impl Iterator<Item = &Arc<Note>> {
    ix.notes.iter().filter(|n| !crate::lock::sealed(&n.text) && n.text.len() > n.body)
}

fn clip(t: &str, max: usize) -> &str {
    &t[..t.floor_char_boundary(max)]
}

type Vectors = HashMap<String, (u64, Vec<f32>)>;

fn near(cfg: &Config, ix: &Index, store: &Path, q: &str, stop: &AtomicBool) -> Result<Vec<Arc<Note>>, String> {
    let model = cfg.embed.trim();
    let mut known: Vectors = std::fs::read(store).ok().and_then(|b| serde_json::from_slice::<(String, Vectors)>(&b).ok()).filter(|x| x.0 == model).map_or_else(Vectors::new, |x| x.1);
    let stale: Vec<(&Arc<Note>, u64)> = open_notes(ix).map(|n| (n, hash(&n.text))).filter(|(n, h)| known.get(&*n.path).is_none_or(|k| k.0 != *h)).collect();
    for batch in stale.chunks(16) {
        if stop.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        let input: Vec<String> = batch.iter().map(|(n, _)| format!("{}\n{}", n.title, clip(&n.text[n.body..], 4000))).collect();
        for ((n, h), v) in batch.iter().zip(embed(cfg.base(), model, &input)?) {
            known.insert(n.path.to_string(), (*h, v));
        }
    }
    if !stale.is_empty() {
        let keep: Vectors = known.iter().filter(|(p, _)| ix.ids.contains_key(p.as_str())).map(|(p, v)| (p.clone(), v.clone())).collect();
        let saved = store.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| write_atomic(store, &serde_json::to_vec(&(model, keep))?, true));
        if let Err(e) = saved {
            eprintln!("mike: meaning index not saved: {e}");
        }
    }
    let want = embed(cfg.base(), model, &[q.to_string()])?.pop().unwrap_or_default();
    let mut scored: Vec<(f32, &Arc<Note>)> = open_notes(ix).filter_map(|n| Some((cosine(&want, &known.get(&*n.path)?.1), n))).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(scored.into_iter().take(8).map(|x| x.1.clone()).collect())
}

pub fn by_words(ix: &Index, q: &str) -> Vec<Arc<Note>> {
    let words: Vec<String> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_lowercase).collect();
    let mut scored: Vec<(usize, &Arc<Note>)> = open_notes(ix)
        .filter_map(|n| {
            let (title, body) = (n.title.to_lowercase(), n.text[n.body..].to_lowercase());
            let score: usize = words.iter().map(|w| 20 * usize::from(title.contains(w.as_str())) + 4 * usize::from(body.contains(w.as_str())) + body.matches(w.as_str()).count().min(3)).sum();
            (score > 0).then_some((score, n))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.mtime.cmp(&a.1.mtime)));
    scored.into_iter().take(8).map(|x| x.1.clone()).collect()
}

pub fn passages(notes: &[Arc<Note>]) -> Vec<Passage> {
    let mut out = Vec::new();
    for n in notes {
        let mut at = n.body;
        for l in clip(&n.text[n.body..], 4000).split_inclusive('\n') {
            if !l.trim().is_empty() {
                out.push(Passage { path: n.path.clone(), at, text: l.trim().to_string() });
            }
            at += l.len();
        }
    }
    out
}

fn question(cfg: &Config, notes: &[Arc<Note>], q: &str) -> (Prompt, Vec<Passage>) {
    let system = "Answer only from the user's notes. If they do not hold the answer, say so. Be short and plain.".to_string();
    if cfg.provider == Provider::Anthropic {
        let docs = notes.iter().map(|n| (n.path.clone(), clip(&n.text, 8000).to_string())).collect();
        return (Prompt { system, user: q.into(), docs, schema: None }, Vec::new());
    }
    let list = passages(notes);
    let mut user = String::from("Passages from my notes:\n");
    for (i, p) in list.iter().enumerate() {
        user += &format!("[{}] ({}) {}\n", i + 1, p.path, p.text);
    }
    user += &format!("\nAfter each statement put the number of the passage it came from, like [2].\n\nQuestion: {q}");
    (Prompt { system, user, docs: Vec::new(), schema: None }, list)
}

pub fn marks(answer: &str, list: &[Passage]) -> Vec<(usize, Passage)> {
    let mut out: Vec<(usize, Passage)> = Vec::new();
    for part in answer.split('[').skip(1) {
        let Some((inside, _)) = part.split_once(']') else { continue };
        for n in inside.split(',').filter_map(|n| n.trim().parse::<usize>().ok()) {
            if let Some(p) = n.checked_sub(1).and_then(|i| list.get(i))
                && out.iter().all(|x| x.0 != n)
            {
                out.push((n, p.clone()));
            }
        }
    }
    out
}

#[derive(Clone, PartialEq)]
pub enum Kind {
    Ask,
    Meaning,
    Rewrite { path: Arc<str>, old: String, title: &'static str },
    Suggest { path: Arc<str> },
    Fill { path: Arc<str>, key: String },
    Words { path: Arc<str>, embed: String },
}

pub struct Job {
    pub kind: Kind,
    pub edit: TextEdit,
    pub out: String,
    pub cites: Vec<(usize, Passage)>,
    pub picks: Vec<String>,
    pub notes: Vec<Arc<Note>>,
    pub busy: bool,
    pub why: String,
    seq: u64,
}

#[derive(Default)]
pub struct State {
    pub job: Option<Job>,
    pub fields: Vec<TextEdit>,
    pub key: TextEdit,
    stop: Arc<AtomicBool>,
    seq: u64,
}

struct Run {
    cfg: Config,
    me: AppHandle<App>,
    seq: u64,
    stop: Arc<AtomicBool>,
}

impl Run {
    fn update(&self, f: impl FnOnce(&mut Job) + Send + 'static) {
        let seq = self.seq;
        self.me.update(move |a, _| {
            if let Some(j) = a.ai.job.as_mut().filter(|j| j.seq == seq) {
                f(j);
            }
        });
    }

    fn stream(&self, p: &Prompt) -> Result<(), String> {
        let docs = p.docs.clone();
        call(&self.cfg, self.cfg.base(), key(self.cfg.provider).as_deref(), p, &self.stop, |x| match x {
            Piece::Text(t) => self.update(move |j| j.out += &t),
            Piece::Cite(doc, start, quote) => {
                if let Some((path, t)) = docs.get(doc) {
                    let at = t.char_indices().nth(start).map_or(t.len(), |x| x.0);
                    let p = Passage { path: path.clone(), at, text: quote.trim().to_string() };
                    self.update(move |j| {
                        let n = j.cites.iter().find(|c| c.1.path == p.path && c.1.at == p.at).map_or(j.cites.len() + 1, |c| c.0);
                        j.out += &format!(" [{n}]");
                        if n > j.cites.len() {
                            j.cites.push((n, p));
                        }
                    });
                }
            }
            _ => {}
        })
    }

    fn whole(&self, p: &Prompt) -> Result<String, String> {
        let mut all = String::new();
        call(&self.cfg, self.cfg.base(), key(self.cfg.provider).as_deref(), p, &self.stop, |x| {
            if let Piece::Text(t) = x {
                all += &t;
            }
        })?;
        Ok(all)
    }
}

fn object(s: &str) -> Option<Value> {
    serde_json::from_str(&s[s.find('{')?..=s.rfind('}')?]).ok()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn transcribe(whisper: &str, audio: &Path) -> Result<String, String> {
    if whisper.starts_with("http://") || whisper.starts_with("https://") {
        let base = whisper.trim_end_matches('/');
        let name = audio.file_name().and_then(|n| n.to_str()).unwrap_or("audio").replace(['"', '\r', '\n'], "_");
        let edge = format!("mike-{:x}", hash(&name));
        let mut b = format!("--{edge}\r\ncontent-disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n--{edge}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\ncontent-type: application/octet-stream\r\n\r\n").into_bytes();
        std::fs::File::open(audio).and_then(|f| f.take(200 << 20).read_to_end(&mut b)).map_err(|e| e.to_string())?;
        b.extend(format!("\r\n--{edge}--\r\n").into_bytes());
        let mut r = post(base, "/audio/transcriptions", None, false, &[], &b, &format!("multipart/form-data; boundary={edge}"))?;
        let t = r.body_mut().read_to_string().map_err(|_| tr("The answer could not be read").to_string())?;
        return serde_json::from_str::<Value>(&t).ok().and_then(|v| v["text"].as_str().map(|s| s.trim().to_string())).ok_or(tr("The server did not return text").into());
    }
    let mut parts = whisper.split_whitespace();
    let program = parts.next().ok_or(tr("Set up a transcriber in AI settings"))?;
    let out = std::process::Command::new(program).args(parts).arg(audio).stdin(std::process::Stdio::null()).output().map_err(|e| trf("The command could not be started. {}", &[&e]))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(why.lines().rfind(|l| !l.trim().is_empty()).unwrap_or(tr("The command failed")).to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl App {
    fn ai_job(&mut self, kind: Kind) -> Option<Run> {
        self.ai_close();
        self.ai.seq += 1;
        self.ai.job = Some(Job { kind, edit: TextEdit::new(""), out: String::new(), cites: Vec::new(), picks: Vec::new(), notes: Vec::new(), busy: false, why: String::new(), seq: self.ai.seq });
        Some(Run { cfg: self.set.ai.clone(), me: self.me.clone()?, seq: self.ai.seq, stop: self.ai.stop.clone() })
    }

    pub fn ai_close(&mut self) {
        self.ai.stop.store(true, Ordering::Relaxed);
        self.ai.stop = Arc::default();
        self.ai.job = None;
    }

    fn ai_spawn(&mut self, run: Run, f: impl FnOnce(&Run) -> Result<(), String> + Send + 'static) {
        if let Some(j) = &mut self.ai.job {
            j.busy = true;
        }
        std::thread::spawn(move || {
            let done = f(&run);
            run.update(move |j| {
                j.busy = false;
                j.why = done.err().unwrap_or_default();
            });
        });
    }

    fn ai_ready(&mut self, tx: &mut Tx) -> bool {
        let p = self.set.ai.provider;
        let why = if p == Provider::Off {
            tr("Choose where the AI runs first")
        } else if matches!(p, Provider::Anthropic | Provider::OpenAi) && key(p).is_none() {
            tr("Save your key first")
        } else {
            return true;
        };
        self.say(why, tx);
        self.ai_page(tx);
        false
    }

    pub fn ai_page(&mut self, tx: &mut Tx) {
        let c = &self.set.ai;
        self.ai.fields = [&c.address, &c.model, &c.embed, &c.whisper].map(|s| TextEdit::new(s)).into();
        self.ai.key = TextEdit::new("");
        self.open(View::Ai, false, tx);
    }

    pub fn ai_store(&mut self) {
        let [address, model, embed, whisper] = &self.ai.fields[..] else { return };
        let c = &mut self.set.ai;
        (c.address, c.model, c.embed, c.whisper) = (address.text.clone(), model.text.clone(), embed.text.clone(), whisper.text.clone());
        self.store();
    }

    fn selection(&mut self) -> Option<(Arc<str>, String)> {
        let path = self.note_path()?;
        let d = self.docs.get(&path)?;
        let (a, b) = d.edit.range();
        (a < b && d.secret.is_none()).then(|| (path.clone(), d.edit.text[a..b].to_string()))
    }

    fn ai_rewrite(&mut self, title: &'static str, how: String, tx: &mut Tx) {
        if !self.ai_ready(tx) {
            return;
        }
        let Some((path, old)) = self.selection() else { return self.say(tr("Select some text in an unlocked note first"), tx) };
        let p = Prompt { system: format!("{how} Reply with the new text only, in Markdown, with no preamble."), user: old.clone(), ..Default::default() };
        if let Some(run) = self.ai_job(Kind::Rewrite { path, old, title }) {
            self.ai_spawn(run, move |r| r.stream(&p));
        }
    }

    fn open_note(&mut self, tx: &mut Tx) -> Option<Arc<Note>> {
        self.flush();
        let n = self.note_path().filter(|p| self.docs.get(p).is_some_and(|d| d.secret.is_none())).and_then(|p| self.ix.get(&p).cloned());
        if n.is_none() {
            self.say(tr("Open an unlocked note first"), tx);
        }
        n
    }

    fn ai_suggest(&mut self, tx: &mut Tx) {
        if !self.ai_ready(tx) {
            return;
        }
        let Some(n) = self.open_note(tx) else { return };
        let ix = self.ix.clone();
        let titles: Vec<&str> = open_notes(&ix).filter(|o| o.path != n.path).map(|o| note::stem(&o.path)).take(600).collect();
        let tags: Vec<&str> = ix.tags.keys().map(|t| &**t).take(200).collect();
        let list = json!({ "type": "array", "items": { "type": "string" } });
        let schema = json!({ "type": "object", "properties": { "links": list, "tags": list }, "additionalProperties": false, "required": ["links", "tags"] });
        let system = "Suggest links and tags for a note. Links must be titles taken exactly from the list given. Prefer tags that already exist. At most 5 of each. Answer with JSON: {\"links\":[],\"tags\":[]}.".to_string();
        let user = format!("Note titles: {}\nTags in use: {}\n\nThe note:\n{}", titles.join("; "), tags.join(", "), clip(&n.text, 8000));
        let p = Prompt { system, user, schema: Some(schema), ..Default::default() };
        let titles: Vec<String> = titles.into_iter().map(str::to_string).collect();
        let have: Vec<String> = n.tags.iter().map(|t| t.to_lowercase()).collect();
        let text = n.text.clone();
        if let Some(run) = self.ai_job(Kind::Suggest { path: n.path.clone() }) {
            self.ai_spawn(run, move |r| {
                let v = object(&r.whole(&p)?).ok_or(tr("The model did not answer in the right shape. Try again"))?;
                let links = strings(&v["links"]).into_iter().filter(|t| titles.contains(t) && !text.contains(&format!("[[{t}]]"))).map(|t| format!("[[{t}]]"));
                let tags = strings(&v["tags"]).into_iter().map(|t| t.trim_start_matches('#').replace(' ', "-")).filter(|t| !t.is_empty() && !have.contains(&t.to_lowercase())).map(|t| format!("#{t}"));
                let picks: Vec<String> = links.chain(tags).collect();
                r.update(move |j| {
                    j.out = if picks.is_empty() { tr("Nothing new to suggest").into() } else { String::new() };
                    j.picks = picks;
                });
                Ok(())
            });
        }
    }

    fn ai_fill(&mut self, key: String, tx: &mut Tx) {
        if !self.ai_ready(tx) {
            return;
        }
        let Some(n) = self.open_note(tx) else { return };
        let p = Prompt { system: "Give the value of one property of a note, taken from its text. Reply with the value only, on one line. If the text does not say, reply with nothing.".into(), user: format!("Property: {key}\n\nNote:\n{}", clip(&n.text, 8000)), ..Default::default() };
        if let Some(run) = self.ai_job(Kind::Fill { path: n.path.clone(), key }) {
            self.ai_spawn(run, move |r| r.stream(&p));
        }
    }

    pub fn ai_words(&mut self, file: &str, tx: &mut Tx) {
        if self.set.ai.whisper.trim().is_empty() {
            self.say(tr("Set up a transcriber first"), tx);
            return self.ai_page(tx);
        }
        let (Some(n), Some(root)) = (self.open_note(tx), self.root.clone()) else { return };
        let embed = file.rsplit('/').next().unwrap_or(file).to_string();
        let audio = root.join(file);
        if let Some(run) = self.ai_job(Kind::Words { path: n.path.clone(), embed }) {
            self.ai_spawn(run, move |r| {
                let words = transcribe(r.cfg.whisper.trim(), &audio)?;
                r.update(move |j| j.out = words);
                Ok(())
            });
        }
    }

    fn ai_ask(&mut self, tx: &mut Tx) {
        if self.ai_ready(tx) && self.ai_job(Kind::Ask).is_some() {
            tx.focus_when_shown("ai-question", false);
        }
    }

    fn ai_search(&mut self, kind: Kind, q: String) {
        let ix = self.ix.clone();
        let store = data_dir().join("meaning").join(format!("{:x}.json", hash(&self.vkey())));
        let typed = self.ai.job.as_ref().map(|j| j.edit.clone());
        let Some(run) = self.ai_job(kind.clone()) else { return };
        if let (Some(j), Some(t)) = (&mut self.ai.job, typed) {
            j.edit = t;
        }
        self.ai_spawn(run, move |r| {
            if kind == Kind::Meaning {
                let notes = near(&r.cfg, &ix, &store, &q, &r.stop)?;
                r.update(move |j| j.notes = notes);
                return Ok(());
            }
            let mut notes = if r.cfg.meaning() { near(&r.cfg, &ix, &store, &q, &r.stop)? } else { Vec::new() };
            notes.truncate(4);
            for n in by_words(&ix, &q) {
                if notes.len() < 6 && notes.iter().all(|x| x.path != n.path) {
                    notes.push(n);
                }
            }
            if notes.is_empty() {
                return Err(tr("No note mentions that").into());
            }
            let (p, list) = question(&r.cfg, &notes, &q);
            if list.is_empty() {
                return r.stream(&p);
            }
            r.stream(&p)?;
            r.update(move |j| j.cites = marks(&j.out, &list));
            Ok(())
        });
    }

    fn ai_accept(&mut self, tx: &mut Tx) {
        let Some(j) = self.ai.job.take() else { return };
        let out = j.out.trim().to_string();
        match j.kind {
            Kind::Rewrite { path, old, .. } => {
                if self.docs.get(&path).is_none_or(|d| !d.edit.text.contains(&old)) {
                    return self.say(tr("That text has changed, so nothing was replaced"), tx);
                }
                self.change_text(&path, |t| t.replacen(&old, &out, 1), tx);
            }
            Kind::Fill { path, key } => self.set_prop(&path, &key, Some(Val::Text(out.lines().next().unwrap_or("").to_string())), tx),
            Kind::Words { path, embed } => {
                self.change_text(&path, |t| {
                    let at = t.find(&embed).and_then(|i| t[i..].find('\n').map(|n| i + n + 1)).unwrap_or(t.len());
                    let gap = if t[..at].ends_with('\n') { "" } else { "\n" };
                    format!("{}{gap}{out}\n{}", &t[..at], &t[at..])
                }, tx);
            }
            Kind::Ask | Kind::Meaning | Kind::Suggest { .. } => {}
        }
    }

    fn ai_add(&mut self, i: usize, tx: &mut Tx) {
        let Some(j) = &mut self.ai.job else { return };
        let Kind::Suggest { path } = j.kind.clone() else { return };
        if i >= j.picks.len() {
            return;
        }
        let pick = j.picks.remove(i);
        if j.picks.is_empty() {
            self.ai.job = None;
        }
        self.change_text(&path, |t| format!("{}{}{pick}\n", t, if t.ends_with('\n') { "" } else { "\n" }), tx);
    }

    fn ai_go(&mut self, p: &Passage, tx: &mut Tx) {
        self.ai_close();
        self.open(View::Note(p.path.to_string()), false, tx);
        self.jump_to(&p.path, p.at, tx);
    }
}

pub fn act(a: &mut App, id: &str, arg: &str, tx: &mut Tx) {
    match id {
        "ai-page" => a.ai_page(tx),
        "ai-ask" => a.ai_ask(tx),
        "ai-links" => a.ai_suggest(tx),
        "ai-summarise" => a.ai_rewrite(tr("Summary"), "Summarise the text.".into(), tx),
        "ai-rewrite" => a.ai_rewrite(tr("Rewrite"), "Rewrite the text so it is clearer, keeping its meaning and language.".into(), tx),
        "ai-translate" if arg.is_empty() => a.input(tr("Translate into"), tr("Language"), "", "ai-lang:", tx),
        "ai-translate" => a.ai_rewrite(tr("Translation"), format!("Translate the text into {arg}."), tx),
        "ai-prop" if arg.is_empty() => a.input(tr("Fill a property"), tr("Property name"), "", "ai-fill:", tx),
        "ai-prop" => a.ai_fill(arg.to_string(), tx),
        "ai-words" => a.ai_words(arg, tx),
        "ai-meaning" => {
            let q = a.search.text.clone();
            if !q.trim().is_empty() {
                a.ai_search(Kind::Meaning, q);
            }
        }
        _ => {}
    }
}

fn pick(a: &App, key: String, label: String, icon: &str, body: El) -> El {
    let th = &a.th;
    row().key(key).role("button").label(label).w_full().min_h(40.0).px(10.0).py(6.0).gap(12.0).radius(10.0).center_y().cursor(Cursor::Pointer).hover_fill(th.sunk).child(th.ic(icon, 18.0)).child(body.grow(1.0).min_w(0.0))
}

fn source(a: &App, key: String, n: Option<usize>, p: &Passage) -> El {
    let th = &a.th;
    let name = note::stem(&p.path).to_string();
    let head = n.map_or(name.clone(), |n| format!("[{n}] {name}"));
    let body = col().child(text(head).font(SMALL_M).color(th.text).truncate()).child(text(crate::md::plain(p.text.trim_start_matches('#').trim_start())).font(SMALL).color(th.mut_).truncate());
    let p = p.clone();
    pick(a, key, name, "note", body).on_press(move |s: &mut App, tx: &mut Tx| s.ai_go(&p, tx))
}

pub fn card(a: &App, w: f32, h: f32) -> El {
    let th = &a.th;
    let Some(j) = &a.ai.job else { return el() };
    let title = match &j.kind {
        Kind::Ask => tr("Ask your notes").to_string(),
        Kind::Meaning => tr("Close in meaning").into(),
        Kind::Rewrite { title, .. } => (*title).into(),
        Kind::Suggest { .. } => tr("Suggested links and tags").into(),
        Kind::Fill { key, .. } => trf("Value for {}", &[&key]),
        Kind::Words { .. } => tr("Words in the recording").into(),
    };
    let head = row().w_full().h(32.0).gap(10.0).center_y().child(text(title).font(ts(17.0, 24.0, 600.0)).color(th.text).grow(1.0).truncate()).child(icon_btn(a, "close", tr("Close"), "ai-x").on_press(|s: &mut App| s.ai_close()));
    let mut c = col().w_full().padding(20.0).gap(12.0).child(head);
    if j.kind == Kind::Ask {
        let input = field(a, &j.edit, "ai-question", tr("What do you want to know?")).grow(1.0).on_edit_opt(|s: &mut App| s.ai.job.as_mut().map(|j| &mut j.edit)).on_submit(|s: &mut App, _: &mut Tx| {
            if let Some(q) = s.ai.job.as_ref().map(|j| j.edit.text.trim().to_string()).filter(|q| !q.is_empty()) {
                s.ai_search(Kind::Ask, q);
            }
        });
        c = c.child(row().w_full().h(40.0).px(12.0).radius(10.0).fill(th.sunk).border(1.0, th.line).center_y().child(input));
    }
    let mut l = col().w_full().gap(8.0);
    if !j.out.is_empty() {
        l = l.child(text(j.out.clone()).font(UI_R).color(th.text).wrap());
    }
    if j.busy && j.out.is_empty() {
        l = l.child(text(tr("Thinking")).font(UI_R).color(th.faint));
    }
    if !j.why.is_empty() {
        l = l.child(text(j.why.clone()).font(UI).color(th.vivid(3)).wrap());
    }
    if !j.cites.is_empty() {
        l = l.child(text(tr("From your notes")).font(UI.wt(600.0)).color(th.text).pt(6.0));
    }
    for (i, (n, p)) in j.cites.iter().enumerate() {
        l = l.child(source(a, format!("cite:{i}"), Some(*n), p));
    }
    for (i, n) in j.notes.iter().enumerate() {
        let first = passages(std::slice::from_ref(n)).into_iter().next();
        if let Some(p) = first {
            l = l.child(source(a, format!("near:{i}"), None, &p));
        }
    }
    for (i, x) in j.picks.iter().enumerate() {
        let body = row().gap(8.0).center_y().child(text(x.clone()).font(UI).color(th.text).truncate().grow(1.0).min_w(0.0)).child(text(tr("Add")).font(SMALL_M).color(th.mut_));
        l = l.child(pick(a, format!("pick:{i}"), trf("Add {}", &[&x]), if x.starts_with('#') { "tags" } else { "link" }, body).on_press(move |s: &mut App, tx: &mut Tx| s.ai_add(i, tx)));
    }
    c = c.child(el().key("ai-body").w_full().max_h((h * 0.55).min(420.0)).scroll(ScrollSpec::default()).child(l));
    if matches!(j.kind, Kind::Rewrite { .. } | Kind::Fill { .. } | Kind::Words { .. }) {
        let mut foot = row().w_full().justify_end().gap(8.0).child(button(a, "ai-no", tr("Discard"), false).on_press(|s: &mut App| s.ai_close()));
        if !j.busy && j.why.is_empty() && !j.out.trim().is_empty() {
            foot = foot.child(button(a, "ai-yes", tr("Accept"), true).on_press(|s: &mut App, tx: &mut Tx| s.ai_accept(tx)));
        }
        c = c.child(foot);
    }
    overlay(a, w, h, 620.0, (h * 0.1).max(16.0), c, |s| s.ai_close())
}

pub fn page(a: &App) -> El {
    let th = &a.th;
    let cfg = &a.set.ai;
    let now = cfg.provider;
    let entry = |i: usize, key: &'static str, hint: &str| {
        let input = field(a, &a.ai.fields[i], key, hint).grow(1.0).on_edit(move |s: &mut App| &mut s.ai.fields[i]).on_input_change(|s: &mut App, _| s.ai_store());
        row().w(300.0).h(36.0).px(12.0).radius(10.0).border(1.0, th.line).center_y().child(input)
    };
    let mut c = col().w_full().child(heading(a, "AI", tr("Off until you set it up. Nothing is sent until you ask for something, and locked notes are never sent.")));
    c = c.child(setting(a, tr("Runs on"), "", seg(a, &[(tr("Off"), now == Provider::Off), (tr("This computer"), now == Provider::Local), ("Anthropic", now == Provider::Anthropic), ("OpenAI", now == Provider::OpenAi)], |a, i, tx| {
        a.set.ai.provider = [Provider::Off, Provider::Local, Provider::Anthropic, Provider::OpenAi][i];
        a.ai_close();
        a.store();
        a.ai_page(tx);
    }, "ai-provider")));
    if now != Provider::Off && a.ai.fields.len() == 4 {
        if now == Provider::Local {
            c = c.child(setting(a, tr("Server address"), tr("Ollama or LM Studio. Leave empty for Ollama."), entry(0, "ai-address", LOCAL)));
        }
        let (hint, note) = if now == Provider::Anthropic { (CLAUDE[0], "claude-opus-5-6, claude-sonnet-5-6 or claude-haiku-5-5.") } else { (tr("Model name"), tr("The name your service gives the model.")) };
        c = c.child(setting(a, tr("Model"), note, entry(1, "ai-model", hint)));
        if matches!(now, Provider::Anthropic | Provider::OpenAi) {
            let saved = key(now).is_some();
            let input = field(a, &a.ai.key, "ai-key", if saved { tr("A key is saved") } else { tr("Paste your key") }).secure().grow(1.0).on_edit(|s: &mut App| &mut s.ai.key).on_submit(|s: &mut App, tx: &mut Tx| keep_key(s, tx));
            let mut end = row().gap(8.0).center_y().child(row().w(if saved { 134.0 } else { 230.0 }).h(36.0).px(12.0).radius(10.0).border(1.0, th.line).center_y().child(input)).child(button(a, "key-save", tr("Save"), false).on_press(|s: &mut App, tx: &mut Tx| keep_key(s, tx)));
            if saved {
                end = end.child(button(a, "key-drop", tr("Remove"), false).on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Err(e) = std::fs::remove_file(key_file(now)) {
                        s.say(trf("The key could not be removed. {}", &[&e]), tx);
                    }
                }));
            }
            c = c.child(setting(a, tr("Your key"), tr("Kept on this computer, outside your notes."), end));
        }
        if now == Provider::Local {
            c = c.child(setting(a, tr("Embedding model"), tr("Turns on search by meaning, all on this computer."), entry(2, "ai-embed", "nomic-embed-text")));
        }
    }
    c.child(setting(a, tr("Recordings to text"), tr("A whisper server address, or a command that prints the words."), entry(3, "ai-whisper", "whisper-cli -m model.bin -nt")))
}

fn keep_key(a: &mut App, tx: &mut Tx) {
    let k = a.ai.key.text.trim().to_string();
    if k.is_empty() {
        return;
    }
    match save_key(a.set.ai.provider, &k) {
        Ok(()) => {
            a.ai.key = TextEdit::new("");
            a.say(tr("Key saved"), tx);
        }
        Err(e) => a.say(trf("The key could not be saved. {}", &[&e]), tx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    fn serve(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut head, mut len) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
                head += &line;
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            write!(s, "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{reply}", reply.len()).unwrap();
            head + std::str::from_utf8(&body).unwrap()
        });
        (at, h)
    }

    fn run(provider: Provider, key: Option<&str>, reply: &'static str) -> (Result<(), String>, Vec<Piece>, String) {
        let (at, seen) = serve(reply);
        let cfg = Config { provider, model: if provider == Provider::Anthropic { String::new() } else { "m1".into() }, ..Default::default() };
        let mut got = Vec::new();
        let p = Prompt { system: "s".into(), user: "question".into(), docs: vec![("a.md".into(), "text".into())], schema: None };
        let done = call(&cfg, &at, key, &p, &AtomicBool::new(false), |x| got.push(x));
        (done, got, seen.join().unwrap())
    }

    #[test]
    fn streams_from_a_compatible_server() {
        let (done, got, seen) = run(Provider::Local, None, "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n");
        assert_eq!(done, Ok(()));
        assert_eq!(got[0], Piece::Text("Hi".into()));
        assert!(seen.starts_with("POST /chat/completions") && seen.contains("\"model\":\"m1\"") && !seen.to_lowercase().contains("authorization"));
    }

    #[test]
    fn sends_anthropic_what_it_expects_and_reads_citations() {
        let reply = "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"x\"}}\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Yes\"}}\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"citations_delta\",\"citation\":{\"document_index\":0,\"start_char_index\":2,\"end_char_index\":4,\"cited_text\":\"xt\"}}}\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n";
        let (done, got, seen) = run(Provider::Anthropic, Some("secret-key"), reply);
        assert_eq!(done, Err("The model declined to answer".into()));
        assert_eq!(got, [Piece::Text("Yes".into()), Piece::Cite(0, 2, "xt".into())]);
        for want in ["x-api-key: secret-key", "anthropic-version: 2026-10-21", "anthropic-beta: server-side-fallback-2026-07-01", "\"fallbacks\":\"default\"", "\"model\":\"claude-opus-5-6\"", "\"citations\":{\"enabled\":true}"] {
            assert!(seen.contains(want), "{want}");
        }
        assert!(!seen.contains("temperature") && !seen.contains("thinking\":"));
        let (_, b) = body(&Config { provider: Provider::Anthropic, model: CLAUDE[2].into(), ..Default::default() }, &Prompt::default());
        assert!(b.get("fallbacks").is_none());
    }

    #[test]
    fn marks_in_an_answer_point_at_their_lines() {
        let n = Arc::new(note::parse("a.md".into(), "# Trip\n\nBoat leaves at nine.\nBring maps.\n".into(), 0, 0));
        let list = passages(std::slice::from_ref(&n));
        assert_eq!(list.len(), 3);
        let m = marks("It leaves at nine [2]. Maps [3, 2] [9].", &list);
        assert_eq!(m.iter().map(|x| (x.0, x.1.text.as_str())).collect::<Vec<_>>(), [(2, "Boat leaves at nine."), (3, "Bring maps.")]);
        assert_eq!(&n.text[m[0].1.at..m[0].1.at + 4], "Boat");
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6 && cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(object("Sure: {\"tags\":[\"a\"]} done").map(|v| strings(&v["tags"])), Some(vec!["a".to_string()]));
    }
}
