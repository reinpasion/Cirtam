use cirtam_core::{
    circuit::{Circuit, Component, Kind, Point, Wire},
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
fn malformed_fixed_component_fields_load_but_are_local_solve_and_save_errors() {
    let divider = include_str!("../../../examples/divider.crtm");
    let valid = persistence::decode(divider).unwrap();
    solver::solve(&valid).unwrap();
    persistence::encode(&valid).unwrap();

    for (kind, field, value, expected_error) in [
        (
            "Ground",
            "actual_ohms",
            1,
            "A sampled resistance requires resistor tolerance",
        ),
        ("Ground", "value", 1, "stored value must be zero"),
        ("Ammeter", "value", -1, "stored value must be zero"),
        ("Voltmeter", "value", 1, "stored value must be zero"),
    ] {
        let mut document: serde_json::Value = serde_json::from_str(divider).unwrap();
        let components = document["circuit"]["components"].as_array_mut().unwrap();
        let index = components
            .iter()
            .position(|component| component["kind"] == kind)
            .unwrap();
        components[index][field] = value.into();

        let malformed = persistence::decode(&document.to_string()).unwrap();
        let component = &malformed.components[index];
        if field == "actual_ohms" {
            assert_eq!(component.actual_ohms, Some(f64::from(value)));
        } else {
            assert_eq!(component.value, f64::from(value));
        }
        let diagnostics = solver::solve(&malformed).unwrap_err();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity == Severity::Serious
                    && diagnostic.location == Some(Location::Component(index))
                    && diagnostic.message.contains(expected_error)),
            "{kind} with malformed {field} should have a local diagnostic"
        );
        assert!(persistence::encode(&malformed)
            .unwrap_err()
            .contains(expected_error));
    }
}

#[test]
fn signed_sources_solve_and_round_trip() {
    for (example, expected_current) in [
        (include_str!("../../../examples/divider.crtm"), -0.005),
        (include_str!("../../../examples/current-load.crtm"), -0.002),
    ] {
        let mut circuit = persistence::decode(example).unwrap();
        assert!(matches!(
            circuit.components[0].kind,
            Kind::Voltage | Kind::Current
        ));
        circuit.components[0].value *= -1.0;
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
    assert!(persistence::decode(r#"{"format":"cirtam","version":2,"circuit":{}}"#).is_err());
}

#[test]
fn legacy_v1_and_cirmat_documents_are_rejected() {
    let divider: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/divider.crtm")).unwrap();

    let mut v1_explicit = divider.clone();
    v1_explicit["version"] = 1.into();
    assert!(persistence::decode(&v1_explicit.to_string())
        .unwrap_err()
        .contains("version 2"));

    let mut v1_coord = v1_explicit.clone();
    v1_coord["circuit"]
        .as_object_mut()
        .unwrap()
        .remove("connections");
    assert!(persistence::decode(&v1_coord.to_string())
        .unwrap_err()
        .contains("version 2"));

    for version in [1, 2] {
        let mut cirmat = divider.clone();
        cirmat["format"] = "cirmat".into();
        cirmat["version"] = version.into();
        assert!(persistence::decode(&cirmat.to_string())
            .unwrap_err()
            .contains("Unsupported circuit file format or version"));
    }

    for version in [0, 3] {
        let mut other = divider.clone();
        other["version"] = version.into();
        assert!(persistence::decode(&other.to_string())
            .unwrap_err()
            .contains("version 2"));
    }

    let mut missing_connections = divider;
    missing_connections["circuit"]
        .as_object_mut()
        .unwrap()
        .remove("connections");
    assert_eq!(
        persistence::decode(&missing_connections.to_string()).unwrap_err(),
        "Version 2 requires explicit connection records."
    );
    missing_connections["circuit"]["connections"] = serde_json::Value::Null;
    assert_eq!(
        persistence::decode(&missing_connections.to_string()).unwrap_err(),
        "Version 2 requires explicit connection records."
    );
}

#[test]
fn unspecified_ratings_and_resistor_overloads_are_local() {
    let mut circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
    assert!(circuit
        .components
        .iter()
        .all(|c| c.ratings.power_watts.is_none() && c.ratings.tolerance_percent.is_none()));
    let nominal = solver::solve(&circuit).unwrap();
    assert!(nominal.diagnostics.is_empty());
    near(nominal.readings[1].resistor_power.unwrap(), 0.025);
    assert!(nominal.readings[3].resistor_power.is_none());

    circuit.components[1].ratings.power_watts = Some(0.01);
    circuit.components[1].ratings.tolerance_percent = Some(5.0);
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
    circuit.components[1].ratings.tolerance_percent = Some(-1.0);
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
    assert!(text.contains("\"version\": 2"));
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
    assert_eq!(circuit.components[source].kind, Kind::Current);
    assert_eq!(circuit.components[load].value, 1000.0);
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

    let v2_text = persistence::encode(&circuit).unwrap();
    let v2: serde_json::Value = serde_json::from_str(&v2_text).unwrap();
    assert_eq!(v2["version"], 2);
    let reopened = persistence::decode(&v2_text).unwrap();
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
            "format": "cirtam", "version": 2, "circuit": wrong_terminal_count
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
    let resistor = &mut circuit.components[1];
    resistor.ratings.tolerance_percent = Some(10.0);
    let actual: f64 = 1050.1234567890123;
    resistor.actual_ohms = Some(actual);
    let nominal_other = circuit.components[2].value;
    let encoded = persistence::encode(&circuit).unwrap();
    let reopened = persistence::decode(&encoded).unwrap();
    assert_eq!(
        reopened.components[1].actual_ohms.unwrap().to_bits(),
        actual.to_bits()
    );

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
            "kind": "Resistor",
            "at": [GRID_LIMIT, 0],
            "rotation": 0,
            "label": "R_edge",
            "value": 1000.0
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
    resistor.value = 1.5e308;
    resistor.ratings.tolerance_percent = Some(0.0);
    resistor.validate_values().unwrap();

    resistor.ratings.tolerance_percent = Some(50.0);
    for actual in [None, Some(1.7e308)] {
        resistor.actual_ohms = actual;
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
