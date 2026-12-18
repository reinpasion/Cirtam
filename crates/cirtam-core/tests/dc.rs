use cirtam_core::{
    circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire},
    diagnostics::{Location, Severity},
    persistence, solver,
};

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
}

#[test]
fn voltage_divider_with_ideal_meters_round_trips() {
    let circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    let saved = persistence::encode(&circuit).unwrap();
    assert_eq!(circuit, persistence::decode(&saved).unwrap());
    let readings = solver::solve(&circuit).unwrap().readings;
    near(readings[0].current.unwrap(), -0.005);
    near(readings[3].voltage, 0.0);
    near(readings[3].current.unwrap(), 0.005);
    near(readings[4].voltage, 5.0);
    near(readings[4].current.unwrap(), 0.0);
    assert_eq!(readings[5].current, None);
}

#[test]
fn malformed_resistor_and_strict_v3_component_decoding() {
    let divider = include_str!("../../../examples/divider.crtm");
    let valid = persistence::decode(divider).unwrap();
    solver::solve(&valid).unwrap();
    persistence::encode(&valid).unwrap();

    // Repairable resistor error: sampled ohms without tolerance loads for repair, fails solve & save.
    let mut document: serde_json::Value = serde_json::from_str(divider).unwrap();
    document["circuit"]["components"][1]["params"]["actual_ohms"] = 1000.into();
    let malformed = persistence::decode(&document.to_string()).unwrap();
    let diagnostics = solver::solve(&malformed).unwrap_err();
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.severity == Severity::Serious
            && diagnostic.location == Some(Location::Component(1))
            && diagnostic
                .message
                .contains("A sampled resistance requires resistor tolerance")
    }));
    assert!(persistence::encode(&malformed)
        .unwrap_err()
        .contains("A sampled resistance requires resistor tolerance"));

    // Parameterless or mismatched variants reject extra/stray fields at decode time.
    for (index, field, value) in [
        (5, "actual_ohms", 1),
        (5, "volts", 1),
        (3, "amperes", 0),
        (4, "volts", 1),
    ] {
        let mut bad: serde_json::Value = serde_json::from_str(divider).unwrap();
        bad["circuit"]["components"][index]["params"][field] = value.into();
        assert!(
            persistence::decode(&bad.to_string()).is_err(),
            "component {index} should reject stray field {field}"
        );
    }
}

#[test]
fn signed_sources_solve_and_round_trip() {
    for (example, expected_current) in [
        (include_str!("../../../examples/divider.crtm"), -0.005),
        (include_str!("../../../examples/current-load.crtm"), -0.002),
    ] {
        let mut circuit = persistence::decode(example).unwrap();
        match &mut circuit.components[0].params {
            ComponentParams::Voltage { volts } => *volts *= -1.0,
            ComponentParams::Current { amperes } => *amperes *= -1.0,
            other => panic!("unexpected source {other:?}"),
        }
        let encoded = persistence::encode(&circuit).unwrap();
        let reopened = persistence::decode(&encoded).unwrap();
        assert_eq!(reopened, circuit);
        near(
            solver::solve(&reopened).unwrap().readings[1]
                .current
                .unwrap(),
            expected_current,
        );
    }
}

#[test]
fn current_source_drives_resistive_load() {
    let circuit = persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();
    let readings = solver::solve(&circuit).unwrap().readings;
    near(readings[0].voltage, -2.0);
    near(readings[1].current.unwrap(), 0.002);
}

#[test]
fn diagnoses_missing_ground_floating_and_short() {
    let mut circuit = Circuit {
        components: vec![Component::new(Kind::Voltage, Point(0, 0))],
        wires: vec![],
        ..Default::default()
    };
    circuit.connections.terminals.push(vec![0, 1]);
    assert!(solver::solve(&circuit)
        .unwrap_err()
        .iter()
        .any(|d| d.location.is_none() && d.message.contains("Missing ground")));
    circuit
        .components
        .push(Component::new(Kind::Ground, Point(0, 4)));
    circuit.connections.terminals.push(vec![2]);
    assert!(solver::solve(&circuit)
        .unwrap_err()
        .iter()
        .any(|d| d.location == Some(Location::Component(0)) && d.message.contains("floating")));
    circuit.wires.push(Wire(Point(-2, 0), Point(2, 0)));
    circuit.connections.wires.push([0, 1]);
    assert!(solver::solve(&circuit)
        .unwrap_err()
        .iter()
        .any(|d| d.location == Some(Location::Component(0)) && d.message.contains("shorted")));
}

#[test]
fn validates_si_prefixes_and_versions() {
    for (input, expected) in [("1k", 1000.0), ("2M", 2e6), ("3m", 0.003), ("4u", 4e-6)] {
        near(Kind::Resistor.parse_value(input).unwrap(), expected);
    }
    for input in ["0", "-10", "3kk", "Inf", "oops", "1pp", "1nn"] {
        assert!(Kind::Resistor.parse_value(input).is_err());
    }
    assert!(persistence::decode(r#"{"format":"cirtam","version":3,"circuit":{}}"#).is_err());
}

#[test]
fn legacy_v1_v2_and_cirmat_documents_are_rejected() {
    let divider: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/divider.crtm")).unwrap();

    for version in [1, 2] {
        let mut old = divider.clone();
        old["version"] = version.into();
        let err = persistence::decode(&old.to_string()).unwrap_err();
        assert!(err.contains(&format!("version {version}")), "{err}");
        assert!(err.contains("version 3"), "{err}");
    }

    for version in [1, 2, 3] {
        let mut cirmat = divider.clone();
        cirmat["format"] = "cirmat".into();
        cirmat["version"] = version.into();
        let err = persistence::decode(&cirmat.to_string()).unwrap_err();
        assert!(err.contains("cirmat"), "{err}");
        assert!(err.contains("version 3"), "{err}");
    }

    for version in [0, 4] {
        let mut other = divider.clone();
        other["version"] = version.into();
        let err = persistence::decode(&other.to_string()).unwrap_err();
        assert!(err.contains(&format!("version {version}")), "{err}");
        assert!(err.contains("version 3"), "{err}");
    }

    let mut missing_connections = divider;
    missing_connections["circuit"]
        .as_object_mut()
        .unwrap()
        .remove("connections");
    assert!(persistence::decode(&missing_connections.to_string())
        .unwrap_err()
        .contains("missing field `connections`"));
}

#[test]
fn unspecified_ratings_and_resistor_overloads_are_local() {
    let mut circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    assert!(circuit.components.iter().all(|c| match c.params {
        ComponentParams::Resistor {
            power_watts,
            tolerance_percent,
            ..
        } => power_watts.is_none() && tolerance_percent.is_none(),
        _ => true,
    }));
    let nominal = solver::solve(&circuit).unwrap();
    assert!(nominal.diagnostics.is_empty());
    near(nominal.readings[1].resistor_power.unwrap(), 0.025);
    assert!(nominal.readings[3].resistor_power.is_none());

    circuit.components[1].params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: Some(5.0),
        power_watts: Some(0.01),
        actual_ohms: None,
    };
    let result = solver::solve(&circuit).unwrap();
    assert_eq!(nominal.readings[1].voltage, result.readings[1].voltage);
    assert_eq!(nominal.readings[1].current, result.readings[1].current);
    assert_eq!(
        nominal.readings[1].resistor_power,
        result.readings[1].resistor_power
    );
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Serious
            && d.location == Some(Location::Component(1))
            && d.message.contains("exceeds")));
    let saved = persistence::encode(&circuit).unwrap();
    assert!(saved.contains("\"cirtam\""));
    assert_eq!(persistence::decode(&saved).unwrap(), circuit);
}

#[test]
fn invalid_rating_and_disconnected_wire_both_have_locations() {
    let mut circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    circuit.components[1].params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: Some(-1.0),
        power_watts: None,
        actual_ohms: None,
    };
    let wire_index = circuit.wires.len();
    let mut alloc = circuit.connections.node_allocator();
    let [a, b] = [alloc.allocate().unwrap(), alloc.allocate().unwrap()];
    circuit.wires.push(Wire(Point(100, 100), Point(103, 100)));
    circuit.connections.wires.push([a, b]);
    let diagnostics = solver::solve(&circuit).unwrap_err();
    assert!(diagnostics
        .iter()
        .any(|d| d.location == Some(Location::Component(1)) && d.message.contains("Tolerance")));
    assert!(diagnostics
        .iter()
        .any(|d| d.location == Some(Location::Wire(wire_index))));
    assert!(persistence::encode(&circuit).is_err());
}

#[test]
fn crossings_and_wire_interiors_do_not_join_explicit_nets() {
    let mut circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    let text = persistence::encode(&circuit).unwrap();
    assert!(text.contains("\"version\": 3"));
    assert_eq!(persistence::decode(&text).unwrap(), circuit);

    let index = circuit.wires.len();
    let links = &mut circuit.connections;
    let mut allocator = links.node_allocator();
    let start = allocator.allocate().unwrap();
    let end = allocator.allocate().unwrap();
    // The endpoint lies in the middle of an existing segment, and the stroke crosses another.
    circuit.wires.push(Wire(Point(-4, -5), Point(-8, -3)));
    links.wires.push([start, end]);
    let diagnostics = solver::solve(&circuit).unwrap_err();
    assert!(diagnostics
        .iter()
        .any(|issue| issue.location == Some(Location::Wire(index))
            && issue.message.contains("disconnected")));
}

#[test]
fn independent_coincident_nodes_stay_separate_across_save_and_reopen() {
    let source = 0;
    let load = 1;
    let mut circuit =
        persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();
    assert_eq!(circuit.components[source].kind(), Kind::Current);
    assert_eq!(
        circuit.components[load].effective_resistance(),
        Some(1000.0)
    );
    near(
        solver::solve(&circuit).unwrap().readings[load]
            .current
            .unwrap(),
        0.002,
    );

    let point = circuit.components[source].terminal(0);
    let links = &mut circuit.connections;
    assert_eq!(point, circuit.wires[1].0);
    assert_eq!(links.terminals[source][0], links.wires[1][0]);
    links.terminals[source][0] = links.node_allocator().allocate().unwrap();
    assert_ne!(links.terminals[source][0], links.wires[1][0]);

    let v3_text = persistence::encode(&circuit).unwrap();
    let v3: serde_json::Value = serde_json::from_str(&v3_text).unwrap();
    assert_eq!(v3["version"], 3);
    let reopened = persistence::decode(&v3_text).unwrap();
    assert_eq!(reopened, circuit);
    let floating = solver::solve(&reopened)
        .unwrap_err()
        .into_iter()
        .find(|diagnostic| {
            diagnostic.severity == Severity::Serious
                && diagnostic.location == Some(Location::Component(source))
                && diagnostic.message.starts_with("Terminal 1 is floating.")
        })
        .expect("source terminal 1 should be floating");
    assert!(floating.message.contains("Terminal 1 is floating."));
}

#[test]
fn empty_circuit_round_trips_and_invalid_connections_are_rejected() {
    let empty = Circuit::default();
    let encoded = persistence::encode(&empty).unwrap();
    assert_eq!(persistence::decode(&encoded).unwrap(), empty);
    solver::solve(&empty).unwrap_err();

    let base = persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();

    let mut wrong_terminal_count = base.clone();
    wrong_terminal_count.connections.terminals.pop();
    assert!(persistence::decode(
        &serde_json::to_string(&serde_json::json!({
            "format": "cirtam", "version": 3, "circuit": wrong_terminal_count
        }))
        .unwrap()
    )
    .is_err());

    let mut wrong_wire_count = base.clone();
    wrong_wire_count.connections.wires.pop();
    assert!(wrong_wire_count.validate_geometry().is_err());

    let mut conflicting_point = base.clone();
    conflicting_point.connections.wires[0][0] = conflicting_point.connections.terminals[0][0];
    assert!(conflicting_point.validate_geometry().is_err());

    let mut terminal_bend = base.clone();
    terminal_bend
        .connections
        .bends
        .insert(terminal_bend.connections.terminals[2][0]);
    assert!(terminal_bend.validate_geometry().is_err());

    let mut degree_one_bend = base;
    degree_one_bend
        .wires
        .push(Wire(Point(20, 20), Point(22, 20)));
    degree_one_bend.connections.wires.push([90, 91]);
    degree_one_bend.connections.bends.insert(90);
    assert!(degree_one_bend.validate_geometry().is_err());
}

#[test]
fn stored_resistance_drives_dc_and_round_trips_without_resampling() {
    let mut circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    let actual: f64 = 1050.1234567890123;
    circuit.components[1].params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: Some(10.0),
        power_watts: None,
        actual_ohms: Some(actual),
    };
    let nominal_other = circuit.components[2].effective_resistance().unwrap();
    let encoded = persistence::encode(&circuit).unwrap();
    let reopened = persistence::decode(&encoded).unwrap();
    let reopened_actual = match reopened.components[1].params {
        ComponentParams::Resistor { actual_ohms, .. } => actual_ohms.unwrap(),
        _ => panic!("expected resistor"),
    };
    assert_eq!(reopened_actual.to_bits(), actual.to_bits());

    let current = 10.0 / (actual + nominal_other);
    for circuit in [&circuit, &reopened, &reopened] {
        let results = solver::solve(circuit).unwrap();
        near(results.readings[1].current.unwrap(), current);
        near(results.readings[1].voltage, current * actual);
        near(
            results.readings[1].resistor_power.unwrap(),
            current * current * actual,
        );
    }
}

#[test]
fn boundary_component_opens_for_repair_and_saves_once_terminals_fit() {
    use cirtam_core::circuit::GRID_LIMIT;

    let mut document: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/divider.crtm")).unwrap();
    document["circuit"]["components"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "at": [GRID_LIMIT, 0],
            "rotation": 0,
            "label": "R_edge",
            "params": {
                "kind": "Resistor",
                "ohms": 1000.0
            }
        }));
    document["circuit"]["connections"]["terminals"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!([100, 101]));
    let mut circuit = persistence::decode(&document.to_string()).unwrap();
    let edge = circuit.components.len() - 1;
    assert_eq!(
        circuit.components[edge].terminal(1),
        Point(GRID_LIMIT + 2, 0)
    );

    let save_error = persistence::encode(&circuit).unwrap_err();
    assert!(
        save_error.contains("terminals must stay within the grid"),
        "{save_error}"
    );

    let mut rotated = circuit.clone();
    rotated.components[edge].rotation = 1;
    assert!(persistence::encode(&rotated).is_ok());

    circuit.components[edge].at = Point(GRID_LIMIT - 2, 0);
    assert!(persistence::encode(&circuit).is_ok());
}

#[test]
fn resistor_tolerance_overflow_is_rejected_at_validation_and_save_boundaries() {
    let mut resistor = Component::new(Kind::Resistor, Point(0, 0));
    resistor.params = ComponentParams::Resistor {
        ohms: 1.5e308,
        tolerance_percent: Some(0.0),
        power_watts: None,
        actual_ohms: None,
    };
    resistor.validate_values().unwrap();

    for actual_ohms in [None, Some(1.7e308)] {
        resistor.params = ComponentParams::Resistor {
            ohms: 1.5e308,
            tolerance_percent: Some(50.0),
            power_watts: None,
            actual_ohms,
        };
        let error = resistor.validate_values().unwrap_err();
        assert!(error.contains("exceeds the numeric range"), "{error}");

        let mut circuit = Circuit {
            components: vec![resistor.clone()],
            wires: vec![],
            ..Default::default()
        };
        circuit.connections.terminals = vec![vec![0, 1]];
        assert!(persistence::encode(&circuit)
            .unwrap_err()
            .contains("exceeds the numeric range"));
    }
}

#[test]
fn utf8_bom_prefixed_circuits_decode_without_emitting_a_bom_on_save() {
    let divider = include_str!("../../../examples/divider.crtm");
    let expected = persistence::decode(divider).unwrap();
    let with_bom = format!("\u{FEFF}{divider}");
    let decoded = persistence::decode(&with_bom).unwrap();
    assert_eq!(decoded, expected);

    let saved = persistence::encode(&decoded).unwrap();
    assert!(!saved.starts_with('\u{FEFF}'));

    assert!(persistence::decode(&format!("\u{FEFF}\u{FEFF}{divider}")).is_err());
    assert!(
        persistence::decode("\u{FEFF}{\"format\":\"cirtam\",\"version\":99,\"circuit\":{}}")
            .is_err()
    );
    assert!(persistence::decode("\u{FEFF}{not json").is_err());
}
