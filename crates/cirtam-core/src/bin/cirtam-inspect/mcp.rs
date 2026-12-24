use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;

const TOOL: &str = "inspect_circuit";
const PROTOCOL_VERSION: &str = "2025-11-25";

pub fn serve() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let response = match serde_json::from_str(&line) {
            Ok(request) => respond(&request),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            writeln!(stdout, "{response}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn respond(request: &Value) -> Option<Value> {
    let Some(method) = request["method"]
        .as_str()
        .filter(|_| request["jsonrpc"] == "2.0")
    else {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    };
    let id = request.get("id")?;
    if !id.is_string() && !id.is_number() {
        return Some(error(&Value::Null, -32600, "Invalid request ID"));
    }
    let params = &request["params"];
    let result = match method {
        "initialize" => {
            let Some(version) = params["protocolVersion"].as_str() else {
                return Some(error(id, -32602, "Expected a protocolVersion."));
            };
            let version = match version {
                "2025-06-18" | PROTOCOL_VERSION => version,
                _ => PROTOCOL_VERSION,
            };
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "cirtam-inspect", "version": env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": [{
            "name": TOOL,
            "description": "Inspect electrical nets, diagnostics, and DC operating-point readings (voltage, current, signed power, and inductor stored energy/winding loss when applicable) in one saved Cirtam circuit. DC operating-point analysis only; transient analysis is not supported in cirtam-inspect.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string", "description": "Local .crtm file path"}},
                "required": ["path"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        }]}),
        "tools/call" => {
            if params["name"] != TOOL {
                return Some(error(id, -32602, "Unknown tool."));
            }
            let args = &params["arguments"];
            let Some(path) = args["path"]
                .as_str()
                .filter(|_| args.as_object().is_some_and(|args| args.len() == 1))
            else {
                return Some(error(
                    id,
                    -32602,
                    "Expected a single path string. cirtam-inspect supports DC operating-point analysis only.",
                ));
            };
            match super::inspect(Path::new(path)) {
                Ok(report) => json!({
                    "content": [{"type": "text", "text": report.to_string()}],
                    "structuredContent": report
                }),
                Err(message) => json!({
                    "content": [{"type": "text", "text": message}],
                    "isError": true
                }),
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}
