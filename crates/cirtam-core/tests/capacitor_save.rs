use cirtam_core::{
    circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire},
    diagnostics::{Location, Severity},
    persistence, solver,
    topology::Connections,
};
use serde_json::{json, Value};

const CURRENT_LOAD: &str = include_str!("../../../examples/current-load.crtm");
const DIVIDER: &str = include_str!("../../../examples/divider.crtm");

fn series_capacitor() -> Circuit {
    let mut source = Component::new(Kind::Voltage, Point(-6, 0));
    source.rotation = 1;
    source.label = "V1".into();
    let mut capacitor = Component::new(Kind::Capacitor, Point(4, 0));
    capacitor.rotation = 1;
    capacitor.label = "C1".into();
    capacitor.params = ComponentParams::Capacitor { farads: 4.7e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;
    let mut circuit = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 5], [5, 4], [4, 6], [6, 3]],
            ..Default::default()
        },
        components: vec![source, capacitor, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(4, -2)),
            Wire(Point(-6, 2), Point(-6, 4)),
            Wire(Point(-6, 4), Point(0, 4)),
            Wire(Point(0, 4), Point(4, 4)),
            Wire(Point(4, 4), Point(4, 2)),
        ],
    };
    circuit.connections.bends.extend([5, 6]);
    circuit
}

#[test]
fn wired_capacitor_round_trips_with_values_geometry_and_terminal_ids() {
    let circuit = series_capacitor();
    let saved = persistence::encode(&circuit).unwrap();
    let document: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(document["version"], 3);
    let stored = &document["circuit"]["components"][1];
    assert_eq!(stored["params"]["kind"], "Capacitor");
    assert_eq!(stored["params"]["farads"].as_f64(), Some(4.7e-6));
    assert!(stored.get("kind").is_none() && stored.get("value").is_none());

    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened, circuit);
    let capacitor = &reopened.components[1];
    assert_eq!(capacitor.kind(), Kind::Capacitor);
    assert_eq!(
        (capacitor.at, capacitor.rotation, capacitor.label.as_str()),
        (Point(4, 0), 1, "C1")
    );
    assert_eq!(
        match capacitor.params {
            ComponentParams::Capacitor { farads } => farads.to_bits(),
            _ => panic!("expected capacitor"),
        },
        match circuit.components[1].params {
            ComponentParams::Capacitor { farads } => farads.to_bits(),
            _ => panic!("expected capacitor"),
        }
    );
    let before = &circuit.connections;
    let after = &reopened.connections;
    assert_ne!(after.terminals[1][0], after.terminals[1][1]);
    assert_eq!(after.terminals, before.terminals);
    assert_eq!(after.wires, before.wires);
    assert_eq!(persistence::encode(&reopened).unwrap(), saved);
}

#[test]
fn saved_capacitor_circuits_explain_timed_transient_analysis_in_dc_solve() {
    let saved = persistence::encode(&series_capacitor()).unwrap();
    let reopened = persistence::decode(&saved).unwrap();
    let diagnostics = solver::solve(&reopened).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert_eq!(diagnostics[0].location, Some(Location::Component(1)));
    let message = &diagnostics[0].message;
    assert!(message.contains("Capacitor"), "{message}");
    assert!(message.contains("transient analysis"), "{message}");
    assert!(message.contains("Timed mode"), "{message}");
    assert!(message.contains("desktop app"), "{message}");
    assert!(!message.contains("later release"), "{message}");
}

#[test]
fn invalid_capacitor_values_load_for_repair_but_cannot_be_saved() {
    let saved = persistence::encode(&series_capacitor()).unwrap();
    for (farads, expected) in [
        (json!(0), "Capacitance must be greater than zero"),
        (json!(-4.7e-6), "Capacitance must be greater than zero"),
    ] {
        let mut document: Value = serde_json::from_str(&saved).unwrap();
        document["circuit"]["components"][1]["params"]["farads"] = farads.clone();
        let circuit = persistence::decode(&document.to_string())
            .unwrap_or_else(|error| panic!("{farads} should load for repair: {error}"));
        let error = persistence::encode(&circuit).unwrap_err();
        assert!(error.starts_with("Capacitor: "), "{farads}: {error}");
        assert!(error.contains(expected), "{farads}: {error}");
    }

    for (field, value) in [
        ("ratings", json!({"tolerance_percent": 5})),
        ("actual_ohms", json!(1000)),
    ] {
        let mut document: Value = serde_json::from_str(&saved).unwrap();
        document["circuit"]["components"][1]["params"][field] = value;
        assert!(
            persistence::decode(&document.to_string()).is_err(),
            "{field} should be rejected on Capacitor params"
        );
    }
}

#[test]
fn bundled_examples_round_trip_with_explicit_connections() {
    for source in [
        CURRENT_LOAD,
        DIVIDER,
        include_str!("../../../examples/rc-charge.crtm"),
    ] {
        let original: Value = serde_json::from_str(source).unwrap();
        assert_eq!(original["version"], 3);
        let circuit = persistence::decode(source).unwrap();
        let saved = persistence::encode(&circuit).unwrap();
        let resaved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(resaved["version"], 3);
        assert_eq!(persistence::decode(&saved).unwrap(), circuit);
    }
}

#[test]
fn dc_solve_reports_invalid_capacitor_values_and_geometry_before_mode_error() {
    let mut bad_value = series_capacitor();
    bad_value.components[1].params = ComponentParams::Capacitor { farads: -5.0 };
    let diagnostics = solver::solve(&bad_value).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| d.severity == Severity::Serious
            && d.location == Some(Location::Component(1))
            && d.message.contains("Capacitance must be greater than zero")),
        "{diagnostics:?}"
    );
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.message.contains("Capacitors require transient analysis")),
        "{diagnostics:?}"
    );

    let mut bad_geometry = series_capacitor();
    bad_geometry.components[0].rotation = 9;
    let diagnostics = solver::solve(&bad_geometry).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].location, None);
    assert!(
        diagnostics[0]
            .message
            .contains("Invalid component position or rotation"),
        "{diagnostics:?}"
    );
}
