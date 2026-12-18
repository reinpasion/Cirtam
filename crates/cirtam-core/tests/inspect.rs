use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const INSPECTOR: &str = env!("CARGO_BIN_EXE_cirtam-inspect");

#[test]
fn cli_and_stdio_inspect_the_same_saved_circuits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let inputs = [
        root.join("../../examples/divider.crtm"),
        root.join("../../examples/current-load.crtm"),
        root.join("../../examples/rc-charge.crtm"),
        root.join("tests/fixtures/crossing-dc-error.crtm"),
    ];
    let originals = inputs.each_ref().map(|path| fs::read(path).unwrap());

    let mut server = Command::new(INSPECTOR)
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let stdout = server.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if send.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let mut exchange = |request: Value| -> Value {
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        if request.get("id").is_none() {
            return Value::Null;
        }
        let response: Value = serde_json::from_str(
            &receive
                .recv_timeout(Duration::from_secs(10))
                .expect("MCP response"),
        )
        .unwrap();
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], request["id"]);
        response
    };

    let initialize = exchange(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "cirtam-smoke-test", "version": "1"}
        }
    }));
    assert_eq!(initialize["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(
        initialize["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(initialize["result"]["capabilities"]["tools"], json!({}));
    exchange(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    let list = exchange(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    let tool = &tools[0]["name"];
    assert_eq!(tool, "inspect_circuit");
    assert_eq!(tools[0]["inputSchema"]["required"], json!(["path"]));

    let [divider, legacy, rc_charge, diagnostic] = inputs.each_ref().map(|path| {
        let cli = Command::new(INSPECTOR).arg(path).output().unwrap();
        assert!(
            cli.status.success(),
            "{}",
            String::from_utf8_lossy(&cli.stderr)
        );
        let cli: Value = serde_json::from_slice(&cli.stdout).unwrap();
        let call = exchange(json!({
            "jsonrpc": "2.0", "id": "inspect", "method": "tools/call",
            "params": {"name": tool, "arguments": {"path": path}}
        }));
        let result = &call["result"];
        assert_eq!(result["structuredContent"], cli);
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), cli);
        cli
    });

    assert_eq!(divider["format_version"], 3);
    assert_eq!(divider["wire_segments"], 11);
    assert_eq!(divider["nets"].as_array().unwrap().len(), 4);
    assert_eq!(divider["diagnostics"], json!([]));
    near(&divider["dc_readings"][4]["voltage_volts"], 5.0);
    near(&divider["dc_readings"][3]["current_amps"], 0.005);

    assert_eq!(legacy["format_version"], 3);
    assert_eq!(legacy["wire_segments"], 5);
    assert_eq!(legacy["nets"].as_array().unwrap().len(), 2);
    near(&legacy["dc_readings"][1]["voltage_volts"], 2.0);
    near(&legacy["dc_readings"][1]["current_amps"], 0.002);

    assert_eq!(rc_charge["format_version"], 3);
    assert_eq!(rc_charge["wire_segments"], 6);
    assert_eq!(rc_charge["nets"].as_array().unwrap().len(), 3);
    assert_eq!(rc_charge["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(rc_charge["dc_readings"], Value::Null);
    let rc_error = &rc_charge["diagnostics"][0];
    assert_eq!(rc_error["severity"], "serious");
    assert_eq!(
        rc_error["location"],
        json!({"kind": "component", "index": 0})
    );
    let rc_message = rc_error["message"].as_str().unwrap();
    assert!(
        rc_message.contains("Step voltage")
            && rc_message.contains("transient analysis")
            && rc_message.contains("Timed mode")
            && rc_message.contains("desktop app"),
        "{rc_message}"
    );

    assert_eq!(diagnostic["format_version"], 3);
    assert_eq!(diagnostic["wire_segments"], 4);
    assert_eq!(diagnostic["dc_readings"], Value::Null);
    let error = &diagnostic["diagnostics"][0];
    assert_eq!(error["severity"], "serious");
    assert_eq!(error["location"], json!({"kind": "component", "index": 1}));
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("Capacitor"), "{message}");
    assert!(message.contains("transient analysis"), "{message}");
    assert!(message.contains("Timed mode"), "{message}");
    assert!(message.contains("desktop app"), "{message}");
    assert!(!message.contains("later release"), "{message}");
    let nets = diagnostic["nets"].as_array().unwrap();
    assert_eq!(nets.len(), 4);
    for (nodes, wires, component, label) in [
        ([11, 12, 13], [0, 1], 0, "R1"),
        ([21, 22, 23], [2, 3], 1, "C1"),
    ] {
        let net = nets
            .iter()
            .find(|net| net["node_ids"] == json!(nodes))
            .unwrap();
        assert_eq!(net["wire_indices"], json!(wires));
        assert_eq!(
            net["terminals"],
            json!([{"component_index": component, "label": label, "terminal": 2}])
        );
    }

    let missing = exchange(json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": tool, "arguments": {"path": root.join("missing.crtm")}}
    }));
    assert_eq!(missing["result"]["isError"], true);

    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let invalid_cases = [
        (
            temp_dir.join(format!("cirtam-inspect-v2-{pid}.crtm")),
            r#"{"format":"cirtam","version":2,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
            "version 2",
        ),
        (
            temp_dir.join(format!("cirtam-inspect-cirmat-{pid}.crtm")),
            r#"{"format":"cirmat","version":1,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
            "cirmat",
        ),
        (
            temp_dir.join(format!("cirtam-inspect-extra-{pid}.crtm")),
            r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Ground","extra":1}}],"wires":[]}}"#,
            "unknown field",
        ),
        (
            temp_dir.join(format!("cirtam-inspect-dup-{pid}.crtm")),
            r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor","ohms":10,"ohms":20}}],"wires":[]}}"#,
            "duplicate field",
        ),
        (
            temp_dir.join(format!("cirtam-inspect-ext-{pid}.txt")),
            "{}",
            ".crtm",
        ),
    ];
    for (path, content, _) in &invalid_cases {
        fs::write(path, content).unwrap();
    }
    let results: Vec<_> = invalid_cases
        .iter()
        .enumerate()
        .map(|(idx, (path, _, expected))| {
            let cli = Command::new(INSPECTOR).arg(path).output().unwrap();
            let mcp = exchange(json!({
                "jsonrpc": "2.0", "id": 10 + idx, "method": "tools/call",
                "params": {"name": tool, "arguments": {"path": path}}
            }));
            (cli, mcp, *expected)
        })
        .collect();
    for (path, _, _) in &invalid_cases {
        let _ = fs::remove_file(path);
    }
    for (cli, mcp, expected) in results {
        assert!(!cli.status.success());
        let stderr = String::from_utf8_lossy(&cli.stderr);
        assert!(stderr.contains(expected), "{stderr}");
        assert_eq!(mcp["result"]["isError"], true);
        let text = mcp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(expected), "{text}");
    }

    let ping = exchange(json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}));
    assert_eq!(ping["result"], json!({}));

    for (path, original) in inputs.iter().zip(originals) {
        assert_eq!(fs::read(path).unwrap(), original, "{}", path.display());
    }
    drop(input);
    assert!(server.wait().unwrap().success());
    reader.join().unwrap();
    assert!(receive.try_recv().is_err());
}

fn near(actual: &Value, expected: f64) {
    assert!((actual.as_f64().unwrap() - expected).abs() < 1e-9);
}
