use cirtam_core::{
    circuit::{parse_seconds, Circuit, Kind, StepSettings},
    diagnostics::{Location, Severity},
    persistence, solver,
};
use serde_json::{json, Value};

const DIVIDER: &str = include_str!("../../../examples/divider.crtm");
const CURRENT_LOAD: &str = include_str!("../../../examples/current-load.crtm");

fn step_circuit() -> Circuit {
    let mut circuit = persistence::decode(DIVIDER).unwrap();
    circuit.components[0].kind = Kind::StepVoltage;
    circuit.components[0].value = 0.0;
    circuit.components[0].step = Some(StepSettings {
        final_volts: 10.0,
        transition_seconds: 0.0,
    });
    circuit
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}

#[test]
fn step_voltage_values_use_si_prefixes_and_validate_converted_values() {
    for (input, expected) in [
        ("0", 0.0),
        ("-2.5", -2.5),
        ("4.7k", 4700.0),
        ("10m", 0.01),
        ("1M", 1e6),
        ("2u", 2e-6),
    ] {
        near(Kind::StepVoltage.parse_value(input).unwrap(), expected);
    }
    for input in ["Inf", "NaN", "1e308 G", "oops", "1pp"] {
        assert!(Kind::StepVoltage.parse_value(input).is_err(), "{input}");
    }

    for (input, expected) in [
        ("0", 0.0),
        ("1", 1.0),
        ("10m", 0.01),
        ("250u", 250e-6),
        ("1G", 1e9),
    ] {
        near(parse_seconds(input).unwrap(), expected);
    }
    for input in ["-1m", "Inf", "NaN", "1e308 G", "oops", "1ss"] {
        assert!(parse_seconds(input).is_err(), "{input}");
    }
}

#[test]
fn step_settings_reject_nonfinite_and_negative_values_at_file_boundaries() {
    let circuit = step_circuit();
    circuit.validate().unwrap();

    for (final_volts, transition_seconds) in [
        (f64::NAN, 0.0),
        (f64::INFINITY, 0.0),
        (10.0, -1e-6),
        (10.0, f64::NAN),
        (10.0, f64::INFINITY),
    ] {
        let mut invalid = circuit.clone();
        invalid.components[0].step = Some(StepSettings {
            final_volts,
            transition_seconds,
        });
        let error = persistence::encode(&invalid).unwrap_err();
        assert!(error.starts_with("Step voltage source: "), "{error}");
    }

    let mut missing = circuit;
    missing.components[0].step = None;
    assert!(persistence::encode(&missing)
        .unwrap_err()
        .contains("requires final voltage and transition time"));

    let mut misplaced = persistence::decode(CURRENT_LOAD).unwrap();
    misplaced.components[0].step = Some(StepSettings::default());
    assert!(persistence::encode(&misplaced)
        .unwrap_err()
        .contains("Step settings apply only to step voltage sources"));
}

#[test]
fn step_voltage_source_saves_and_reopens_with_geometry_connections_and_settings() {
    let mut circuit = step_circuit();
    circuit.make_connections_explicit();
    let saved = persistence::encode(&circuit).unwrap();
    let document: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(document["version"], 2);
    let stored = &document["circuit"]["components"][0];
    assert_eq!(stored["kind"], "StepVoltage");
    assert_eq!(stored["value"].as_f64(), Some(0.0));
    assert_eq!(stored["step"]["final_volts"].as_f64(), Some(10.0));
    assert_eq!(stored["step"]["transition_seconds"].as_f64(), Some(0.0));

    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened, circuit);
    assert_eq!(reopened.components[0].step, circuit.components[0].step);
    assert_eq!(reopened.connections, circuit.connections);
    assert_eq!(persistence::encode(&reopened).unwrap(), saved);
}

#[test]
fn older_documents_keep_working_and_malformed_step_settings_load_for_repair() {
    for source in [DIVIDER, CURRENT_LOAD] {
        let circuit = persistence::decode(source).unwrap();
        assert!(circuit
            .components
            .iter()
            .all(|component| component.step.is_none()));
        assert!(!persistence::encode(&circuit).unwrap().contains("\"step\""));
    }

    let mut document: Value = serde_json::from_str(DIVIDER).unwrap();
    document["circuit"]["components"][0] = json!({
        "kind": "StepVoltage",
        "at": [-6, 0],
        "rotation": 1,
        "label": "V1",
        "value": 0,
        "step": {"final_volts": 10, "transition_seconds": -1}
    });
    let malformed = persistence::decode(&document.to_string()).unwrap();
    assert_eq!(malformed.components[0].kind, Kind::StepVoltage);
    assert_eq!(
        malformed.components[0].step.unwrap().transition_seconds,
        -1.0
    );
    assert!(persistence::encode(&malformed)
        .unwrap_err()
        .contains("Transition time must be finite and zero or greater"));
}

#[test]
fn inspector_directs_step_voltage_sources_to_desktop_timed_mode() {
    let path =
        std::env::temp_dir().join(format!("cirtam-inspect-step-{}.crtm", std::process::id()));
    std::fs::write(&path, persistence::encode(&step_circuit()).unwrap()).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_cirtam-inspect"))
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["dc_readings"], Value::Null);
    let diagnostic = &report["diagnostics"][0];
    assert_eq!(diagnostic["severity"], "serious");
    assert_eq!(
        diagnostic["location"],
        json!({"kind": "component", "index": 0})
    );
    let message = diagnostic["message"].as_str().unwrap();
    assert!(
        message.contains("Timed mode") && message.contains("desktop app"),
        "{message}"
    );
}

#[test]
fn step_voltage_sources_explain_timed_transient_analysis_while_dc_sources_still_run() {
    let circuit = step_circuit();
    let diagnostics = solver::solve(&circuit).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert_eq!(diagnostics[0].location, Some(Location::Component(0)));
    let message = &diagnostics[0].message;
    assert!(message.contains("Step voltage source"), "{message}");
    assert!(message.contains("transient analysis"), "{message}");
    assert!(message.contains("Timed mode"), "{message}");
    assert!(message.contains("desktop app"), "{message}");
    assert!(!message.contains("not available"), "{message}");

    let divider = persistence::decode(DIVIDER).unwrap();
    solver::solve(&divider).unwrap();
}

#[test]
fn dc_solve_and_inspector_report_invalid_transient_values_before_mode_error() {
    let mut missing_step = step_circuit();
    missing_step.components[0].step = None;
    let diagnostics = solver::solve(&missing_step).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| d.severity == Severity::Serious
            && d.location == Some(Location::Component(0))
            && d.message
                .contains("requires final voltage and transition time")),
        "{diagnostics:?}"
    );

    let mut negative_transition = step_circuit();
    negative_transition.components[0]
        .step
        .as_mut()
        .unwrap()
        .transition_seconds = -1.0;
    let diagnostics = solver::solve(&negative_transition).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| d.severity == Severity::Serious
            && d.location == Some(Location::Component(0))
            && d.message
                .contains("Transition time must be finite and zero or greater")),
        "{diagnostics:?}"
    );

    let mut document: Value = serde_json::from_str(DIVIDER).unwrap();
    document["circuit"]["components"][1] = json!({
        "kind": "Capacitor",
        "at": [-1, -5],
        "rotation": 0,
        "label": "C1",
        "value": -5.0
    });
    let path = std::env::temp_dir().join(format!(
        "cirtam-inspect-bad-cap-{}.crtm",
        std::process::id()
    ));
    std::fs::write(&path, document.to_string()).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_cirtam-inspect"))
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["dc_readings"], Value::Null);
    assert_eq!(
        report["diagnostics"][0]["location"],
        json!({"kind": "component", "index": 1})
    );
    let message = report["diagnostics"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("Capacitance must be greater than zero"),
        "{message}"
    );
    assert!(
        !message.contains("Capacitors require transient analysis"),
        "{message}"
    );
}
