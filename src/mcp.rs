use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::api::{OPS, Op};

fn tool(o: &Op) -> Value {
    let props: serde_json::Map<String, Value> = o.args.iter().map(|(k, about)| (k.to_string(), json!({ "type": "string", "description": about }))).collect();
    let need: Vec<&str> = o.args.iter().map(|a| a.0).filter(|k| !matches!(*k, "folder" | "text") || o.name == "write" || o.name == "append").collect();
    json!({ "name": o.name, "description": o.about, "inputSchema": { "type": "object", "properties": props, "required": need }, "annotations": { "readOnlyHint": !o.writes } })
}

pub fn answer(req: &Value, writes: bool, run: &mut dyn FnMut(&str, &Value) -> Result<Value, String>) -> Option<Value> {
    let id = req.get("id")?.clone();
    let allowed = || OPS.iter().filter(move |o| writes || !o.writes);
    let p = &req["params"];
    let result = match req["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({ "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": {} }, "serverInfo": { "name": "mike", "version": env!("CARGO_PKG_VERSION") } })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": allowed().map(tool).collect::<Vec<_>>() })),
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or("");
            let done = match allowed().any(|o| o.name == name) {
                true => run(name, &p["arguments"]),
                false => Err(format!("\"{name}\" is not allowed. Start Mike with --write to let it change notes.")),
            };
            let (text, failed) = match done {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
        }
        m => Err(json!({ "code": -32601, "message": format!("No method \"{m}\"") })),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    })
}

pub fn serve(writes: bool, mut run: impl FnMut(&str, &Value) -> Result<Value, String>) -> Result<(), String> {
    let out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(req) => answer(&req, writes, &mut run),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(r) = reply {
            let mut o = out.lock();
            writeln!(o, "{r}").and_then(|()| o.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: Value, writes: bool) -> Value {
        answer(&json!({ "id": 1, "method": method, "params": params }), writes, &mut |op, _| Ok(json!(op))).unwrap()["result"].clone()
    }

    #[test]
    fn notes_cannot_be_changed_without_permission() {
        let names = |writes| ask("tools/list", json!({}), writes)["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(false), ["list", "search", "read", "tasks"]);
        assert_eq!(names(true).len(), 7);
        let call = json!({ "name": "write", "arguments": { "note": "a", "text": "b" } });
        assert_eq!(ask("tools/call", call.clone(), false)["isError"], true);
        assert_eq!(ask("tools/call", call, true)["isError"], false);
    }

    #[test]
    fn notifications_get_no_answer() {
        assert_eq!(answer(&json!({ "method": "notifications/initialized" }), false, &mut |_, _| Ok(Value::Null)), None);
    }
}
