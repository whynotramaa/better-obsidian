use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::clip;
use crate::vault::{data_dir, write_atomic};

pub const PORT: u16 = 27141;
const MOST: usize = 5_000_000;

pub fn key() -> Result<String, String> {
    let file = data_dir().join("api-key");
    if let Ok(k) = std::fs::read_to_string(&file)
        && !k.trim().is_empty()
    {
        return Ok(k.trim().to_string());
    }
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let k: String = b.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(data_dir()).and_then(|()| write_atomic(&file, k.as_bytes(), true)).map_err(|e| e.to_string())?;
    Ok(k)
}

pub fn listen(port: u16) -> Result<TcpListener, String> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| format!("Port {port} cannot be used. {e}"))
}

pub trait Run: FnMut(&str, &Value) -> Result<Value, String> {}

impl<F: FnMut(&str, &Value) -> Result<Value, String>> Run for F {}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).filter_map(|l| l.split_once(':')).find(|x| x.0.eq_ignore_ascii_case(name)).map(|x| x.1.trim())
}

fn answer(head: &str, body: &[u8], key: &str, port: u16, run: &mut impl Run) -> (u16, Value) {
    let fail = |code, why: &str| (code, json!({ "error": why }));
    if !header(head, "host").is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")) {
        return fail(403, "Only this computer can ask.");
    }
    let mut line = head.split_whitespace();
    let (method, path) = (line.next().unwrap_or(""), line.next().unwrap_or(""));
    if method == "OPTIONS" {
        return (204, Value::Null);
    }
    if header(head, "authorization").and_then(|a| a.strip_prefix("Bearer ")) != Some(key) {
        return fail(401, "The key is missing or wrong.");
    }
    if method != "POST" {
        return fail(405, "Use POST.");
    }
    let args = if body.is_empty() { Ok(json!({})) } else { serde_json::from_slice(body) };
    let done = args.map_err(|e| e.to_string()).and_then(|a| match path.trim_start_matches('/') {
        "clip" => run("new", &clip::note(&a)?),
        op => run(op, &a),
    });
    match done {
        Ok(v) => (200, json!({ "ok": v })),
        Err(e) => fail(400, &e),
    }
}

fn exchange(mut s: TcpStream, key: &str, port: u16, run: &mut impl Run) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let (mut got, mut buf) = (Vec::new(), [0u8; 8192]);
    let (head, at) = loop {
        let n = s.read(&mut buf)?;
        got.extend_from_slice(&buf[..n]);
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&got[..i]).into_owned(), i + 4);
        }
        if n == 0 || got.len() > 16_384 {
            return Ok(());
        }
    };
    let want = header(&head, "content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(MOST);
    while got.len() - at < want {
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
    }
    let (code, v) = answer(&head, &got[at..], key, port, run);
    let body = if v.is_null() { String::new() } else { v.to_string() };
    write!(s, "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\n\r\n{body}", body.len())
}

pub fn serve(l: TcpListener, key: String, stop: Arc<AtomicBool>, mut run: impl Run) {
    let port = l.local_addr().map_or(PORT, |a| a.port());
    for s in l.incoming().flatten() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let _ = exchange(s, &key, port, &mut run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(head: &str) -> u16 {
        answer(head, b"{}", "secret", 9, &mut |_: &str, _: &Value| Ok(Value::Null)).0
    }

    #[test]
    fn only_this_computer_with_the_key_gets_in() {
        assert_eq!(ask("POST /list HTTP/1.1\r\nHost: 127.0.0.1:9\r\nAuthorization: Bearer secret"), 200);
        assert_eq!(ask("POST /list HTTP/1.1\r\nHost: 127.0.0.1:9\r\nAuthorization: Bearer secre"), 401);
        assert_eq!(ask("POST /list HTTP/1.1\r\nHost: 127.0.0.1:9"), 401);
        assert_eq!(ask("POST /list HTTP/1.1\r\nHost: evil.example:9\r\nAuthorization: Bearer secret"), 403);
        assert_eq!(ask("GET /list HTTP/1.1\r\nHost: localhost:9\r\nAuthorization: Bearer secret"), 405);
    }
}
