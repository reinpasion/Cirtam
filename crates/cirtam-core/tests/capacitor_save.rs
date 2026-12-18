use cirtam_core::{
    circuit::{Circuit, Component, Kind, Point, Wire},
    diagnostics::{Location, Severity},
    persistence, solver,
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
    capacitor.value = 4.7e-6;
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;
    let mut circuit = Circuit {
        connections: None,
        components: vec![source, capacitor, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(4, -2)),
            Wire(Point(-6, 2), Point(-6, 4)),
            Wire(Point(-6, 4), Point(4, 4)),
            Wire(Point(4, 4), Point(4, 2)),
        ],
    };
    circuit.make_connections_explicit();
    circuit
}

#[test]
fn wired_capacitor_round_trips_with_values_geometry_and_terminal_ids() {
    let circuit = series_capacitor();
    let saved = persistence::encode(&circuit).unwrap();
    let document: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(document["version"], 2);
    let stored = &document["circuit"]["components"][1];
    assert_eq!(stored["kind"], "Capacitor");
    assert_eq!(stored["value"].as_f64(), Some(4.7e-6));
    assert!(stored.get("ratings").is_none() && stored.get("actual_ohms").is_none());

    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened, circuit);
    let capacitor = &reopened.components[1];
    assert_eq!(capacitor.kind, Kind::Capacitor);
    assert_eq!(
        (capacitor.at, capacitor.rotation, capacitor.label.as_str()),
        (Point(4, 0), 1, "C1")
    );
    assert_eq!(
        capacitor.value.to_bits(),
        circuit.components[1].value.to_bits()
    );
    let before = circuit.connections.as_ref().unwrap();
    let after = reopened.connections.as_ref().unwrap();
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
    for (field, value, expected) in [
        ("value", json!(0), "Capacitance must be greater than zero"),
        (
            "value",
            json!(-4.7e-6),
            "Capacitance must be greater than zero",
        ),
        (
            "ratings",
            json!({"tolerance_percent": 5}),
            "These ratings apply only to resistors",
        ),
        (
            "actual_ohms",
            json!(1000),
            "A sampled resistance requires resistor tolerance",
        ),
    ] {
        let mut document: Value = serde_json::from_str(&saved).unwrap();
        document["circuit"]["components"][1][field] = value;
        let circuit = persistence::decode(&document.to_string())
            .unwrap_or_else(|error| panic!("{field} should load for repair: {error}"));
        let error = persistence::encode(&circuit).unwrap_err();
        assert!(error.starts_with("Capacitor: "), "{field}: {error}");
        assert!(error.contains(expected), "{field}: {error}");
    }
}

#[test]
fn existing_version_one_files_keep_their_values_and_connectivity() {
    for source in [CURRENT_LOAD, DIVIDER] {
        let original: Value = serde_json::from_str(source).unwrap();
        assert_eq!(original["version"], 1);
        let circuit = persistence::decode(source).unwrap();
        assert!(circuit.connections.is_none());
        let stored = original["circuit"]["components"].as_array().unwrap();
        assert_eq!(stored.len(), circuit.components.len());
        for (part, stored) in circuit.components.iter().zip(stored) {
            assert_eq!(format!("{:?}", part.kind), stored["kind"].as_str().unwrap());
            assert_eq!(part.value, stored["value"].as_f64().unwrap());
            assert_eq!(stored["at"], json!([part.at.0, part.at.1]));
            assert_eq!(
                u64::from(part.rotation),
                stored["rotation"].as_u64().unwrap()
            );
        }

        let saved = persistence::encode(&circuit).unwrap();
        let resaved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(resaved["version"], 1);
        assert!(resaved["circuit"].get("connections").is_none());
        assert_eq!(persistence::decode(&saved).unwrap(), circuit);

        let mut explicit = circuit;
        explicit.make_connections_explicit();
        let saved = persistence::encode(&explicit).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()["version"], 2);
        assert_eq!(persistence::decode(&saved).unwrap(), explicit);
    }
}

#[test]
fn capacitor_is_an_additive_kind_in_coordinate_based_version_one_files() {
    let mut document: Value = serde_json::from_str(CURRENT_LOAD).unwrap();
    document["circuit"]["components"][1] =
        json!({"kind": "Capacitor", "at": [4, 0], "rotation": 1, "label": "C1", "value": 1e-5});
    let circuit = persistence::decode(&document.to_string()).unwrap();
    assert_eq!(circuit.components[1].kind, Kind::Capacitor);
    assert_eq!(circuit.components[1].value, 1e-5);

    let saved: Value = serde_json::from_str(&persistence::encode(&circuit).unwrap()).unwrap();
    assert_eq!(saved["version"], 1);
    assert_eq!(saved["circuit"]["components"][1]["kind"], "Capacitor");

    let mut explicit = circuit;
    explicit.make_connections_explicit();
    let links = explicit.connections.as_ref().unwrap();
    let [first, second] = [links.terminals[1][0], links.terminals[1][1]];
    assert_ne!(first, second);
    for node in [first, second] {
        assert!(links.wires.iter().any(|ends| ends.contains(&node)));
    }
}

#[test]
fn dc_solve_reports_invalid_capacitor_values_and_geometry_before_mode_error() {
    let mut bad_value = series_capacitor();
    bad_value.components[1].value = -5.0;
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
