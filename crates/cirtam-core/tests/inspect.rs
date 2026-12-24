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
    let description = tools[0]["description"].as_str().unwrap();
    assert!(
        description.contains("DC operating-point analysis only")
            && description.contains("transient analysis is not supported"),
        "{description}"
    );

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

    assert_eq!(divider["analysis"], "dc_operating_point");
    assert_eq!(divider["format_version"], 3);
    assert_eq!(divider["wire_segments"], 11);
    assert_eq!(divider["nets"].as_array().unwrap().len(), 4);
    assert_eq!(divider["diagnostics"], json!([]));
    near(&divider["dc_readings"][0]["power_watts"], -0.05);
    near(&divider["dc_readings"][1]["power_watts"], 0.025);
    near(&divider["dc_readings"][2]["power_watts"], 0.025);
    near(&divider["dc_readings"][3]["current_amps"], 0.005);
    near(&divider["dc_readings"][3]["power_watts"], 0.0);
    near(&divider["dc_readings"][4]["voltage_volts"], 5.0);
    near(&divider["dc_readings"][4]["power_watts"], 0.0);
    assert_eq!(divider["dc_readings"][5]["current_amps"], Value::Null);
    assert_eq!(divider["dc_readings"][5]["power_watts"], Value::Null);

    assert_eq!(legacy["analysis"], "dc_operating_point");
    assert_eq!(legacy["format_version"], 3);
    assert_eq!(legacy["wire_segments"], 5);
    assert_eq!(legacy["nets"].as_array().unwrap().len(), 2);
    near(&legacy["dc_readings"][0]["power_watts"], -0.004);
    near(&legacy["dc_readings"][1]["voltage_volts"], 2.0);
    near(&legacy["dc_readings"][1]["current_amps"], 0.002);
    near(&legacy["dc_readings"][1]["power_watts"], 0.004);
    assert_eq!(legacy["dc_readings"][2]["current_amps"], Value::Null);
    assert_eq!(legacy["dc_readings"][2]["power_watts"], Value::Null);

    assert_eq!(rc_charge["analysis"], "dc_operating_point");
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
        rc_message.contains("Step voltage sources")
            && rc_message.contains("DC operating-point analysis")
            && rc_message.contains("Auto or Transient")
            && rc_message.contains("desktop app")
            && rc_message.contains("DC voltage source"),
        "{rc_message}"
    );

    assert_eq!(diagnostic["analysis"], "dc_operating_point");
    assert_eq!(diagnostic["format_version"], 3);
    assert_eq!(diagnostic["wire_segments"], 4);
    assert_eq!(diagnostic["dc_readings"], Value::Null);
    let diagnostics = diagnostic["diagnostics"].as_array().unwrap();
    assert!(
        diagnostics.iter().any(|entry| {
            entry["severity"] == "serious"
                && entry["location"].is_null()
                && entry["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("Missing ground"))
        }),
        "{diagnostics:?}"
    );
    assert!(
        !diagnostics.iter().any(|entry| {
            entry["message"]
                .as_str()
                .is_some_and(|message| message.contains("Capacitors require transient analysis"))
        }),
        "{diagnostics:?}"
    );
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

    let unsupported_arg = exchange(json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {
            "name": tool,
            "arguments": {"path": inputs[0], "analysis": "transient"}
        }
    }));
    assert_eq!(unsupported_arg["error"]["code"], -32602);
    assert!(unsupported_arg["error"]["message"]
        .as_str()
        .unwrap()
        .contains("DC operating-point analysis only"));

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

fn temp_crtm(tag: &str, circuit: &cirtam_core::circuit::Circuit) -> std::path::PathBuf {
    let path =
        std::env::temp_dir().join(format!("cirtam-inspect-{tag}-{}.crtm", std::process::id()));
    fs::write(&path, cirtam_core::persistence::encode(circuit).unwrap()).unwrap();
    path
}

fn inspect_cli_and_mcp(path: &Path) -> (String, Value) {
    let cli = Command::new(INSPECTOR).arg(path).output().unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let cli_text = String::from_utf8(cli.stdout).unwrap();
    let cli_json: Value = serde_json::from_str(&cli_text).unwrap();

    let mut server = Command::new(INSPECTOR)
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = server.stdin.take().unwrap();
    let stdout = server.stdout.take().unwrap();
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "inspect_circuit", "arguments": {"path": path}}
    });
    writeln!(stdin, "{request}").unwrap();
    stdin.flush().unwrap();
    drop(stdin);
    let line = BufReader::new(stdout).lines().next().unwrap().unwrap();
    assert!(server.wait().unwrap().success());
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["structuredContent"], cli_json);
    let mcp_text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<Value>(mcp_text).unwrap(), cli_json);
    (cli_text, cli_json)
}

#[test]
fn inspector_supports_capacitor_dc_readings_and_floating_node_diagnostics() {
    use cirtam_core::circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire};
    use cirtam_core::topology::Connections;

    // 1. Reference DC RC circuit: 10 V DC -> 1 kOhm -> 10 uF -> Ground.
    let mut rc =
        cirtam_core::persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
    rc.components[0].params = ComponentParams::Voltage { volts: 10.0 };
    let rc_path = temp_crtm("rc-dc", &rc);
    let (_, report) = inspect_cli_and_mcp(&rc_path);
    let _ = fs::remove_file(&rc_path);

    assert_eq!(report["analysis"], "dc_operating_point");
    assert_eq!(report["diagnostics"], json!([]));
    near(&report["dc_readings"][0]["voltage_volts"], 10.0);
    near(&report["dc_readings"][0]["current_amps"], 0.0);
    near(&report["dc_readings"][0]["power_watts"], 0.0);
    near(&report["dc_readings"][1]["voltage_volts"], 0.0);
    near(&report["dc_readings"][1]["current_amps"], 0.0);
    near(&report["dc_readings"][1]["power_watts"], 0.0);
    near(&report["dc_readings"][2]["voltage_volts"], 10.0);
    near(&report["dc_readings"][2]["current_amps"], 0.0);
    near(&report["dc_readings"][2]["power_watts"], 0.0);
    assert_eq!(report["dc_readings"][3]["current_amps"], Value::Null);
    assert_eq!(report["dc_readings"][3]["power_watts"], Value::Null);

    // 2. Reversed-polarity capacitor (-10 V, 0 A) and reversed source (0 / -1) must not emit "-0.0".
    let mut reversed = rc;
    reversed.components[0].params = ComponentParams::Voltage { volts: -10.0 };
    let rev_path = temp_crtm("rc-dc-rev", &reversed);
    let (rev_text, rev_report) = inspect_cli_and_mcp(&rev_path);
    let _ = fs::remove_file(&rev_path);
    let rev_core = cirtam_core::solver::solve(&reversed).unwrap();
    for (actual, expected) in rev_report["dc_readings"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&rev_core.readings)
    {
        near(&actual["voltage_volts"], expected.voltage);
        assert_eq!(actual["current_amps"].as_f64(), expected.current);
        assert_eq!(
            actual["power_watts"].as_f64(),
            expected.power().filter(|p| p.is_finite())
        );
    }
    near(&rev_report["dc_readings"][2]["voltage_volts"], -10.0);
    near(&rev_report["dc_readings"][2]["current_amps"], 0.0);
    near(&rev_report["dc_readings"][2]["power_watts"], 0.0);
    assert!(
        !rev_text.contains("-0.0"),
        "JSON output must normalize negative zero: {rev_text}"
    );

    // 3. Series capacitors creating a floating internal node match core diagnostics.
    let mut source = Component::new(Kind::Voltage, Point(-6, 0));
    source.rotation = 1;
    source.params = ComponentParams::Voltage { volts: 10.0 };
    let mut c1 = Component::new(Kind::Capacitor, Point(0, -2));
    c1.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut c2 = Component::new(Kind::Capacitor, Point(6, 0));
    c2.rotation = 1;
    c2.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;
    let floating = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
            wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
            ..Default::default()
        },
        components: vec![source, c1, c2, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    let core_diagnostics = cirtam_core::solver::solve(&floating).unwrap_err();
    let float_path = temp_crtm("rc-dc-floating", &floating);
    let (_, float_report) = inspect_cli_and_mcp(&float_path);
    let _ = fs::remove_file(&float_path);

    assert_eq!(float_report["analysis"], "dc_operating_point");
    assert_eq!(float_report["dc_readings"], Value::Null);
    let diagnostics = float_report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), core_diagnostics.len());
    for (actual, expected) in diagnostics.iter().zip(&core_diagnostics) {
        assert_eq!(actual["message"].as_str().unwrap(), expected.message);
    }
    assert!(diagnostics.iter().any(|d| {
        d["severity"] == "serious"
            && d["location"] == json!({"kind": "component", "index": 1})
            && d["message"]
                .as_str()
                .unwrap()
                .contains("Terminal 2 is floating")
    }));
    assert!(diagnostics.iter().any(|d| {
        d["severity"] == "serious"
            && d["location"] == json!({"kind": "component", "index": 2})
            && d["message"]
                .as_str()
                .unwrap()
                .contains("Terminal 1 is floating")
    }));
}

#[test]
fn inspector_distinguishes_power_overflow_from_undefined_ground_power() {
    use cirtam_core::circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire};
    use cirtam_core::topology::Connections;

    // V1 (1e200 V) in parallel with I1 (1e200 A) and Ground: V and I are finite,
    // but derived V * I overflows f64 on components 0 and 1 while Ground power is undefined.
    let mut voltage = Component::new(Kind::Voltage, Point(-4, 0));
    voltage.rotation = 1;
    voltage.params = ComponentParams::Voltage { volts: 1e200 };
    let mut current = Component::new(Kind::Current, Point(4, 0));
    current.rotation = 1;
    current.params = ComponentParams::Current { amperes: 1e200 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    let circuit = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![voltage, current, ground],
        wires: vec![
            Wire(Point(-4, -2), Point(4, -2)),
            Wire(Point(-4, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(4, 2)),
        ],
    };

    let path = temp_crtm("power-overflow", &circuit);
    let (raw_text, report) = inspect_cli_and_mcp(&path);
    let _ = fs::remove_file(&path);

    assert_eq!(report["analysis"], "dc_operating_point");
    assert!(
        !raw_text.contains("Infinity") && !raw_text.contains("NaN"),
        "{raw_text}"
    );
    let readings = report["dc_readings"].as_array().unwrap();
    assert_eq!(readings.len(), 3);
    // Overflowing components keep finite V and I, report null power_watts, and carry diagnostics.
    assert_eq!(readings[0]["voltage_volts"].as_f64(), Some(1e200));
    assert_eq!(readings[0]["current_amps"].as_f64(), Some(-1e200));
    assert_eq!(readings[0]["power_watts"], Value::Null);
    assert_eq!(readings[1]["voltage_volts"].as_f64(), Some(1e200));
    assert_eq!(readings[1]["current_amps"].as_f64(), Some(1e200));
    assert_eq!(readings[1]["power_watts"], Value::Null);
    // Ground has electrically undefined current and power, with NO diagnostic.
    assert_eq!(readings[2]["voltage_volts"].as_f64(), Some(0.0));
    assert_eq!(readings[2]["current_amps"], Value::Null);
    assert_eq!(readings[2]["power_watts"], Value::Null);

    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    for index in [0, 1] {
        assert!(
            diagnostics.iter().any(|d| {
                d["severity"] == "serious"
                    && d["location"] == json!({"kind": "component", "index": index})
                    && d["message"]
                        .as_str()
                        .unwrap()
                        .contains("power exceeds the numeric range")
            }),
            "missing overflow diagnostic for component {index}: {diagnostics:?}"
        );
    }
    assert!(
        !diagnostics
            .iter()
            .any(|d| d["location"] == json!({"kind": "component", "index": 2})),
        "ground must not receive an overflow diagnostic: {diagnostics:?}"
    );
}

#[test]
fn inspector_cli_communicates_dc_only_scope_and_rejects_unsupported_flags() {
    let help = Command::new(INSPECTOR).arg("--help").output().unwrap();
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(
        stdout.contains("DC operating-point")
            && stdout.contains("transient analysis is not supported"),
        "{stdout}"
    );

    let divider = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/divider.crtm");
    for args in [
        vec![],
        vec!["--transient".to_owned()],
        vec![
            "--analysis".to_owned(),
            "transient".to_owned(),
            divider.display().to_string(),
        ],
    ] {
        let output = Command::new(INSPECTOR).args(&args).output().unwrap();
        assert!(!output.status.success(), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("DC operating-point")
                && stderr.contains("transient analysis is not supported"),
            "{args:?}: {stderr}"
        );
    }
}

#[test]
fn inspector_cli_and_mcp_report_inductor_dc_fields_diagnostics_and_overflow() {
    use cirtam_core::circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire};
    use cirtam_core::persistence;
    use cirtam_core::topology::Connections;

    let series_rl = |volts: f64, ohms: f64, inductor_params: ComponentParams| {
        let mut src = Component::new(Kind::Voltage, Point(-6, 0));
        src.rotation = 1;
        src.params = ComponentParams::Voltage { volts };
        let mut r = Component::new(Kind::Resistor, Point(0, -2));
        r.params = ComponentParams::Resistor {
            ohms,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        let mut l = Component::new(Kind::Inductor, Point(6, 0));
        l.rotation = 1;
        l.label = "L1".into();
        l.params = inductor_params;
        let mut g = Component::new(Kind::Ground, Point(0, 6));
        g.rotation = 1;
        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
                wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
                ..Default::default()
            },
            components: vec![src, r, l, g],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    };

    // Start one MCP stdio server to verify exact CLI == MCP parity across all inductor fixtures.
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
    let mut next_id = 1_u64;
    let mut mcp_inspect = |path: &Path| -> Value {
        let id = next_id;
        next_id += 1;
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {"name": "inspect_circuit", "arguments": {"path": path}}
        });
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let response: Value = serde_json::from_str(
            &receive
                .recv_timeout(Duration::from_secs(10))
                .expect("MCP response"),
        )
        .unwrap();
        assert_eq!(response["id"], id);
        response["result"].clone()
    };

    let pid = std::process::id();
    let temp = std::env::temp_dir();
    let mut inspect_both = |tag: &str, circuit: &Circuit| -> Value {
        let path = temp.join(format!("cirtam-inspect-ind-{tag}-{pid}.crtm"));
        fs::write(&path, persistence::encode(circuit).unwrap()).unwrap();
        let cli_out = Command::new(INSPECTOR).arg(&path).output().unwrap();
        assert!(
            cli_out.status.success(),
            "{tag}: {}",
            String::from_utf8_lossy(&cli_out.stderr)
        );
        let cli: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
        let mcp = mcp_inspect(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(mcp["structuredContent"], cli, "{tag}");
        let text = mcp["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), cli, "{tag}");

        // Cross-check CLI/MCP JSON directly against cirtam_core::solver::solve.
        let (core_readings, core_diagnostics) = match cirtam_core::solver::solve(circuit) {
            Ok(sol) => (Some(sol.readings), sol.diagnostics),
            Err(diags) => (None, diags),
        };
        assert_eq!(
            cli["diagnostics"].as_array().unwrap().len(),
            core_diagnostics.len(),
            "{tag}: diagnostics length mismatch"
        );
        for (json_d, core_d) in cli["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&core_diagnostics)
        {
            assert_eq!(json_d["message"].as_str(), Some(core_d.message.as_str()));
        }
        match core_readings {
            None => assert_eq!(cli["dc_readings"], Value::Null, "{tag}"),
            Some(readings) => {
                let arr = cli["dc_readings"].as_array().unwrap();
                assert_eq!(arr.len(), readings.len(), "{tag}");
                let opt_finite = |v: Option<f64>| v.filter(|x| x.is_finite());
                for (idx, (item, reading)) in arr.iter().zip(&readings).enumerate() {
                    assert_eq!(
                        item["voltage_volts"].as_f64(),
                        opt_finite(Some(reading.voltage)),
                        "{tag} idx {idx} voltage"
                    );
                    assert_eq!(
                        item["current_amps"].as_f64(),
                        opt_finite(reading.current),
                        "{tag} idx {idx} current"
                    );
                    assert_eq!(
                        item["power_watts"].as_f64(),
                        opt_finite(reading.power()),
                        "{tag} idx {idx} power"
                    );
                    if let ComponentParams::Inductor { winding_ohms, .. } =
                        circuit.components[idx].params
                    {
                        assert_eq!(
                            item["stored_energy_joules"].as_f64(),
                            opt_finite(reading.inductor_energy),
                            "{tag} idx {idx} stored_energy"
                        );
                        if winding_ohms.is_some() {
                            assert_eq!(
                                item["winding_power_watts"].as_f64(),
                                opt_finite(reading.inductor_winding_power),
                                "{tag} idx {idx} winding_power"
                            );
                        }
                    }
                }
            }
        }
        cli
    };

    // 1. Reference Circuit A (ideal 10 mH): stored_energy_joules present, winding_power_watts omitted,
    //    and non-inductor readings omit both inductor-specific fields.
    let ideal_a = series_rl(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let rep_a = inspect_both("ideal-a", &ideal_a);
    assert_eq!(rep_a["analysis"], "dc_operating_point");
    assert_eq!(rep_a["diagnostics"], json!([]));
    let r_a = rep_a["dc_readings"].as_array().unwrap();
    for idx in [0, 1, 3] {
        let obj = r_a[idx].as_object().unwrap();
        assert!(!obj.contains_key("stored_energy_joules"), "idx {idx}");
        assert!(!obj.contains_key("winding_power_watts"), "idx {idx}");
    }
    near(&r_a[2]["voltage_volts"], 0.0);
    near(&r_a[2]["current_amps"], 0.1);
    near(&r_a[2]["power_watts"], 0.0);
    near(&r_a[2]["stored_energy_joules"], 50e-6);
    assert!(!r_a[2]
        .as_object()
        .unwrap()
        .contains_key("winding_power_watts"));

    // 2. Explicit 0 Ω winding resistance reports winding_power_watts: 0.0 distinctly from blank.
    let explicit_zero = series_rl(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(0.0),
            rated_amperes: None,
        },
    );
    let rep_zero = inspect_both("explicit-zero", &explicit_zero);
    assert_eq!(rep_zero["diagnostics"], json!([]));
    let l_zero = &rep_zero["dc_readings"][2];
    near(&l_zero["stored_energy_joules"], 50e-6);
    assert_eq!(l_zero["winding_power_watts"].as_f64(), Some(0.0));

    // 3. Reference Circuit B (Rw = 25 Ω): 2 V, 80 mA, 160 mW terminal & winding, 32 µJ energy.
    let non_ideal_b = series_rl(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );
    let rep_b = inspect_both("non-ideal-b", &non_ideal_b);
    assert_eq!(rep_b["diagnostics"], json!([]));
    let l_b = &rep_b["dc_readings"][2];
    near(&l_b["voltage_volts"], 2.0);
    near(&l_b["current_amps"], 0.08);
    near(&l_b["power_watts"], 0.16);
    near(&l_b["stored_energy_joules"], 32e-6);
    near(&l_b["winding_power_watts"], 0.16);

    // 4. Reference Circuit D (rated 50 mA): unclamped 100 mA + serious overcurrent diagnostic.
    let rated_d = series_rl(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.05),
        },
    );
    let rep_d = inspect_both("rated-d", &rated_d);
    near(&rep_d["dc_readings"][2]["current_amps"], 0.1);
    near(&rep_d["dc_readings"][2]["stored_energy_joules"], 50e-6);
    assert!(rep_d["diagnostics"].as_array().unwrap().iter().any(|d| {
        d["severity"] == "serious"
            && d["location"] == json!({"kind": "component", "index": 2})
            && d["message"].as_str().unwrap().contains("exceeds")
    }));

    // 5. Parallel ideal inductors (undetermined DC branch current): dc_readings is null + diagnostic.
    let mut par_ideal = ideal_a.clone();
    let mut l2 = Component::new(Kind::Inductor, Point(12, 0));
    l2.rotation = 1;
    par_ideal.components.push(l2);
    par_ideal.connections.terminals.push(vec![7, 8]);
    par_ideal.wires.push(Wire(Point(6, -2), Point(12, -2)));
    par_ideal.wires.push(Wire(Point(6, 2), Point(12, 2)));
    par_ideal.connections.wires.push([4, 7]);
    par_ideal.connections.wires.push([5, 8]);
    let rep_par = inspect_both("parallel-ideal", &par_ideal);
    assert_eq!(rep_par["dc_readings"], Value::Null);
    assert!(rep_par["diagnostics"].as_array().unwrap().iter().any(|d| {
        d["severity"] == "serious"
            && d["location"] == json!({"kind": "component", "index": 4})
            && d["message"].as_str().unwrap().contains("closes a loop")
    }));

    // 6. Derived overflow serializes non-finite power/energy/winding_power as JSON null with diagnostics.
    let mut ov_v = Component::new(Kind::Voltage, Point(-6, 0));
    ov_v.rotation = 1;
    ov_v.params = ComponentParams::Voltage { volts: 1e200 };
    let mut ov_l = Component::new(Kind::Inductor, Point(6, 0));
    ov_l.rotation = 1;
    ov_l.params = ComponentParams::Inductor {
        henries: 1.0,
        winding_ohms: Some(1.0),
        rated_amperes: None,
    };
    let mut ov_g = Component::new(Kind::Ground, Point(0, 6));
    ov_g.rotation = 1;
    let ov_circuit = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![ov_v, ov_l, ov_g],
        wires: vec![
            Wire(Point(-6, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    let rep_ov = inspect_both("overflow", &ov_circuit);
    let l_ov = &rep_ov["dc_readings"][1];
    assert_eq!(l_ov["voltage_volts"].as_f64(), Some(1e200));
    assert_eq!(l_ov["current_amps"].as_f64(), Some(1e200));
    assert_eq!(l_ov["power_watts"], Value::Null);
    assert_eq!(l_ov["stored_energy_joules"], Value::Null);
    assert_eq!(l_ov["winding_power_watts"], Value::Null);
    let ov_diags = rep_ov["diagnostics"].as_array().unwrap();
    for needle in ["power", "stored magnetic energy", "winding dissipation"] {
        assert!(
            ov_diags.iter().any(|d| {
                d["severity"] == "serious"
                    && d["location"] == json!({"kind": "component", "index": 1})
                    && d["message"].as_str().unwrap().contains(needle)
            }),
            "missing {needle}: {ov_diags:?}"
        );
    }

    drop(input);
    assert!(server.wait().unwrap().success());
    reader.join().unwrap();
}

fn near(actual: &Value, expected: f64) {
    assert!((actual.as_f64().unwrap() - expected).abs() < 1e-9);
}
