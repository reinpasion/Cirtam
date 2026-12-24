use cirtam_core::{
    circuit::{
        parse_optional_rated_current, parse_optional_winding_resistance, Circuit, Component,
        ComponentParams, Kind, Point, Wire,
    },
    diagnostics::{Location, Severity},
    persistence, solver,
    topology::Connections,
    transient::{TransientConfig, TransientInitialization, TransientState},
};
use serde_json::{json, Value};

fn near(actual: f64, expected: f64) {
    let scale = actual.abs().max(expected.abs()).max(1.0);
    assert!(
        (actual - expected).abs() <= 1e-12 * scale,
        "{actual} != {expected}"
    );
}

#[test]
fn inductor_defaults_metadata_and_two_terminal_geometry() {
    assert!(Kind::ALL.contains(&Kind::Inductor));
    assert_eq!(Kind::Inductor.name(), "Inductor");
    assert_eq!(Kind::Inductor.unit(), Some("H"));
    assert_eq!(Kind::Inductor.default_value(), 0.01);

    let inductor = Component::new(Kind::Inductor, Point(4, -2));
    assert_eq!(inductor.kind(), Kind::Inductor);
    assert_eq!(
        inductor.params,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        }
    );
    assert!(inductor.validate_values().is_ok());
    let terminals: Vec<_> = inductor.terminals().collect();
    assert_eq!(terminals, vec![Point(2, -2), Point(6, -2)]);
}

#[test]
fn inductor_si_parsing_accepts_prefixes_and_optional_unit_suffixes() {
    for (input, expected) in [
        ("1", 1.0),
        ("1 H", 1.0),
        ("10m", 0.01),
        ("10 mH", 0.01),
        ("10mH", 0.01),
        ("100 uH", 1e-4),
        ("100 µH", 1e-4),
        ("100 μH", 1e-4),
        ("470 nH", 4.7e-7),
        ("25 pH", 2.5e-11),
        ("2.5 kH", 2500.0),
        ("1.2 MH", 1.2e6),
        ("3 GH", 3e9),
    ] {
        near(Kind::Inductor.parse_value(input).unwrap(), expected);
    }

    assert_eq!(parse_optional_winding_resistance("").unwrap(), None);
    assert_eq!(parse_optional_winding_resistance("   ").unwrap(), None);
    let explicit_zero = parse_optional_winding_resistance("0").unwrap().unwrap();
    assert_eq!(explicit_zero.to_bits(), 0.0_f64.to_bits());
    let normalized_zero = parse_optional_winding_resistance("-0 Ω").unwrap().unwrap();
    assert_eq!(normalized_zero.to_bits(), 0.0_f64.to_bits());
    for (input, expected) in [
        ("0 Ω", 0.0),
        ("25", 25.0),
        ("25 Ω", 25.0),
        ("250 mΩ", 0.25),
        ("250m", 0.25),
        ("10 uΩ", 1e-5),
        ("10 µΩ", 1e-5),
        ("4.7 kΩ", 4700.0),
        ("1 MΩ", 1e6),
        ("2 Ω", 2.0),
    ] {
        near(
            parse_optional_winding_resistance(input).unwrap().unwrap(),
            expected,
        );
    }

    assert_eq!(parse_optional_rated_current("").unwrap(), None);
    assert_eq!(parse_optional_rated_current(" \t ").unwrap(), None);
    for (input, expected) in [
        ("1", 1.0),
        ("1.5 A", 1.5),
        ("50m", 0.05),
        ("50 mA", 0.05),
        ("250 uA", 2.5e-4),
        ("250 µA", 2.5e-4),
        ("100 nA", 1e-7),
        ("2 kA", 2000.0),
    ] {
        near(
            parse_optional_rated_current(input).unwrap().unwrap(),
            expected,
        );
    }
}

#[test]
fn inductor_rejects_invalid_nonfinite_overflow_and_underflow_inputs() {
    for invalid in [
        "", "H", "mH", "0", "0 H", "-10 mH", "NaN", "Inf", "-Inf", "1e308k", "1e308 MH", "1e-320p",
        "1e-400", "10 HH", "10 mmH", "oops",
    ] {
        assert!(
            Kind::Inductor.parse_value(invalid).is_err(),
            "inductance should reject: {invalid:?}"
        );
    }

    for invalid in [
        "-1",
        "-0.01 Ω",
        "Ω",
        "mΩ",
        "NaN",
        "Inf",
        "-Inf",
        "1e308k",
        "1e308 MΩ",
        "1e-320p",
        "1e-400",
        "0.5e-325 Ω",
        "10 ΩΩ",
        "bad",
    ] {
        assert!(
            parse_optional_winding_resistance(invalid).is_err(),
            "winding resistance should reject: {invalid:?}"
        );
    }

    for invalid in [
        "0", "0 A", "-0.5 A", "A", "mA", "NaN", "Inf", "-Inf", "1e308k", "1e308 MA", "1e-320p",
        "1e-400", "50 AA", "nope",
    ] {
        assert!(
            parse_optional_rated_current(invalid).is_err(),
            "rated current should reject: {invalid:?}"
        );
    }

    for invalid in [
        ComponentParams::Inductor {
            henries: 0.0,
            winding_ohms: None,
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: -0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: f64::NAN,
            winding_ohms: None,
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: f64::INFINITY,
            winding_ohms: None,
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(-0.1),
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(f64::INFINITY),
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(f64::NAN),
            rated_amperes: None,
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.0),
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(-0.5),
        },
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(f64::NAN),
        },
    ] {
        assert!(invalid.validate().is_err(), "should reject: {invalid:?}");
    }
}

#[test]
fn v3_persistence_preserves_ideal_explicit_zero_and_non_ideal_inductors() {
    let cases = [
        (
            "L1",
            Point(0, 0),
            0_u8,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: None,
            },
            json!({"kind": "Inductor", "henries": 0.01}),
        ),
        (
            "L2",
            Point(10, 0),
            1_u8,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: Some(0.0),
                rated_amperes: None,
            },
            json!({"kind": "Inductor", "henries": 0.01, "winding_ohms": 0.0}),
        ),
        (
            "L3",
            Point(20, 0),
            2_u8,
            ComponentParams::Inductor {
                henries: 0.1 + 0.2,
                winding_ohms: Some(25.0),
                rated_amperes: None,
            },
            json!({"kind": "Inductor", "henries": 0.1 + 0.2, "winding_ohms": 25.0}),
        ),
        (
            "Filter coil",
            Point(30, 0),
            3_u8,
            ComponentParams::Inductor {
                henries: 4.7e-7,
                winding_ohms: None,
                rated_amperes: Some(0.05),
            },
            json!({"kind": "Inductor", "henries": 4.7e-7, "rated_amperes": 0.05}),
        ),
        (
            "Choke",
            Point(40, 0),
            0_u8,
            ComponentParams::Inductor {
                henries: f64::MIN_POSITIVE,
                winding_ohms: Some(2.0),
                rated_amperes: Some(0.5),
            },
            json!({
                "kind": "Inductor",
                "henries": f64::MIN_POSITIVE,
                "winding_ohms": 2.0,
                "rated_amperes": 0.5
            }),
        ),
        (
            "L4",
            Point(50, 0),
            1_u8,
            ComponentParams::Inductor {
                henries: 1e-4,
                winding_ohms: Some(0.0),
                rated_amperes: Some(1.25),
            },
            json!({
                "kind": "Inductor",
                "henries": 1e-4,
                "winding_ohms": 0.0,
                "rated_amperes": 1.25
            }),
        ),
    ];

    let mut components = Vec::new();
    let mut terminals = Vec::new();
    let mut next_node = 0_u64;
    for &(label, at, rotation, params, _) in &cases {
        let mut part = Component::new(Kind::Inductor, at);
        part.rotation = rotation;
        part.label = label.into();
        part.params = params;
        components.push(part);
        terminals.push(vec![next_node, next_node + 1]);
        next_node += 2;
    }
    let wire = Wire(components[0].terminal(1), components[1].terminal(0));
    let circuit = Circuit {
        connections: Connections {
            terminals,
            wires: vec![[1, 2]],
            ..Default::default()
        },
        components,
        wires: vec![wire],
    };

    let encoded = persistence::encode(&circuit).unwrap();
    let doc: Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(doc["format"], "cirtam");
    assert_eq!(doc["version"], 3);

    for (index, (_, _, _, _, expected_json)) in cases.iter().enumerate() {
        assert_eq!(
            &doc["circuit"]["components"][index]["params"], expected_json,
            "case {index}"
        );
    }

    let reopened = persistence::decode(&encoded).unwrap();
    assert_eq!(reopened, circuit);
    assert_eq!(reopened.connections, circuit.connections);
    for (before, after) in circuit.components.iter().zip(&reopened.components) {
        let (
            ComponentParams::Inductor {
                henries: h1,
                winding_ohms: w1,
                rated_amperes: r1,
            },
            ComponentParams::Inductor {
                henries: h2,
                winding_ohms: w2,
                rated_amperes: r2,
            },
        ) = (before.params, after.params)
        else {
            panic!("expected inductor");
        };
        assert_eq!(h1.to_bits(), h2.to_bits());
        assert_eq!(w1.map(f64::to_bits), w2.map(f64::to_bits));
        assert_eq!(r1.map(f64::to_bits), r2.map(f64::to_bits));
    }

    // Existing v3 example circuits without inductors continue round-tripping identically.
    for example in [
        include_str!("../../../examples/divider.crtm"),
        include_str!("../../../examples/current-load.crtm"),
        include_str!("../../../examples/rc-charge.crtm"),
    ] {
        let decoded = persistence::decode(example).unwrap();
        let reencoded = persistence::encode(&decoded).unwrap();
        assert_eq!(persistence::decode(&reencoded).unwrap(), decoded);
    }

    // Repairable invalid electrical values open for editing but fail save and solve.
    let repairable = r#"{
        "format": "cirtam",
        "version": 3,
        "circuit": {
            "connections": { "terminals": [[0, 1]], "wires": [] },
            "components": [{
                "at": [0, 0],
                "rotation": 0,
                "params": {
                    "kind": "Inductor",
                    "henries": -0.01,
                    "winding_ohms": -2.0,
                    "rated_amperes": 0.0
                }
            }],
            "wires": []
        }
    }"#;
    let decoded = persistence::decode(repairable).unwrap();
    assert!(persistence::encode(&decoded).is_err());
    let diagnostics = solver::solve(&decoded).unwrap_err();
    assert!(diagnostics.iter().any(|d| {
        d.severity == Severity::Serious
            && d.location == Some(Location::Component(0))
            && d.message.contains("Inductance must be greater than zero")
    }));
}

/// Builds `V (volts) -- R (ohms) -- L (params) -- Ground`.
/// Components: 0 = Voltage, 1 = Resistor, 2 = Inductor, 3 = Ground.
fn series_rl_dc(volts: f64, ohms: f64, inductor_params: ComponentParams) -> Circuit {
    let mut source = Component::new(Kind::Voltage, Point(-6, 0));
    source.rotation = 1;
    source.params = ComponentParams::Voltage { volts };
    let mut resistor = Component::new(Kind::Resistor, Point(0, -2));
    resistor.params = ComponentParams::Resistor {
        ohms,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut inductor = Component::new(Kind::Inductor, Point(6, 0));
    inductor.rotation = 1;
    inductor.params = inductor_params;
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
            wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
            ..Default::default()
        },
        components: vec![source, resistor, inductor, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    }
}

#[test]
fn reference_circuit_a_ideal_rl_dc_and_explicit_zero_winding_resistance() {
    // Reference circuit A: 10 V -- 100 Ω -- 10 mH (blank winding resistance) -- Ground.
    let ideal_circuit = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let solution = solver::solve(&ideal_circuit).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    let source = solution.readings[0];
    let resistor = solution.readings[1];
    let inductor = solution.readings[2];
    let ground = solution.readings[3];

    near(source.voltage, 10.0);
    near(source.current.unwrap(), -0.1);
    near(source.power().unwrap(), -1.0);

    near(resistor.voltage, 10.0);
    near(resistor.current.unwrap(), 0.1);
    near(resistor.resistor_power.unwrap(), 1.0);
    near(resistor.power().unwrap(), 1.0);

    near(inductor.voltage, 0.0);
    assert!(!inductor.voltage.is_sign_negative());
    near(inductor.current.unwrap(), 0.1);
    assert_eq!(inductor.resistor_power, None);
    let term_power = inductor.power().unwrap();
    assert_eq!(term_power, 0.0);
    assert!(!term_power.is_sign_negative());
    near(inductor.inductor_energy.unwrap(), 50e-6);
    assert_eq!(inductor.inductor_winding_power, None);

    near(ground.voltage, 0.0);
    assert_eq!(ground.current, None);
    assert_eq!(ground.inductor_energy, None);
    assert_eq!(ground.inductor_winding_power, None);

    // Power conservation: source + resistor + inductor terminal = 0.
    near(
        source.power().unwrap() + resistor.power().unwrap() + inductor.power().unwrap(),
        0.0,
    );

    // Explicit 0 Ω winding resistance behaves electrically identically in DC,
    // while reporting Some(0.0) winding dissipation distinct from omitted None.
    let zero_rw_circuit = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(0.0),
            rated_amperes: None,
        },
    );
    let zero_sol = solver::solve(&zero_rw_circuit).unwrap();
    assert!(zero_sol.diagnostics.is_empty());
    let zero_l = zero_sol.readings[2];
    near(zero_l.voltage, 0.0);
    near(zero_l.current.unwrap(), 0.1);
    near(zero_l.power().unwrap(), 0.0);
    near(zero_l.inductor_energy.unwrap(), 50e-6);
    assert_eq!(zero_l.inductor_winding_power, Some(0.0));
    assert!(!zero_l.inductor_winding_power.unwrap().is_sign_negative());
}

#[test]
fn reference_circuit_b_non_ideal_rl_dc_matches_external_series_resistor() {
    // Reference circuit B: 10 V -- 100 Ω -- 10 mH (Rw = 25 Ω) -- Ground.
    let non_ideal = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );
    let solution = solver::solve(&non_ideal).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    let source = solution.readings[0];
    let resistor = solution.readings[1];
    let inductor = solution.readings[2];

    near(source.voltage, 10.0);
    near(source.current.unwrap(), -0.08);
    near(source.power().unwrap(), -0.8);

    near(resistor.voltage, 8.0);
    near(resistor.current.unwrap(), 0.08);
    near(resistor.resistor_power.unwrap(), 0.64);
    near(resistor.power().unwrap(), 0.64);

    near(inductor.voltage, 2.0);
    near(inductor.current.unwrap(), 0.08);
    assert_eq!(inductor.resistor_power, None);
    near(inductor.power().unwrap(), 0.16);
    near(inductor.inductor_winding_power.unwrap(), 0.16);
    near(inductor.inductor_energy.unwrap(), 32e-6);

    // Power conservation: -800 mW + 640 mW + 160 mW = 0 W.
    near(
        source.power().unwrap() + resistor.power().unwrap() + inductor.power().unwrap(),
        0.0,
    );

    // Equivalence check: ideal 10 mH inductor in series with an external 25 Ω resistor.
    let mut src = Component::new(Kind::Voltage, Point(-6, 0));
    src.rotation = 1;
    src.params = ComponentParams::Voltage { volts: 10.0 };
    let mut r_ext = Component::new(Kind::Resistor, Point(0, -2));
    r_ext.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut r_wind = Component::new(Kind::Resistor, Point(6, -2));
    r_wind.params = ComponentParams::Resistor {
        ohms: 25.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut l_ideal = Component::new(Kind::Inductor, Point(10, 0));
    l_ideal.rotation = 1;
    let mut gnd = Component::new(Kind::Ground, Point(0, 6));
    gnd.rotation = 1;

    let equivalent = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
            wires: vec![[0, 2], [3, 4], [5, 6], [1, 8], [8, 7]],
            ..Default::default()
        },
        components: vec![src, r_ext, r_wind, l_ideal, gnd],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(4, -2)),
            Wire(Point(8, -2), Point(10, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(10, 2)),
        ],
    };
    let eq_sol = solver::solve(&equivalent).unwrap();
    assert!(eq_sol.diagnostics.is_empty());

    near(eq_sol.readings[0].current.unwrap(), source.current.unwrap());
    near(eq_sol.readings[1].voltage, resistor.voltage);
    near(
        eq_sol.readings[1].power().unwrap(),
        resistor.power().unwrap(),
    );
    near(
        eq_sol.readings[2].voltage + eq_sol.readings[3].voltage,
        inductor.voltage,
    );
    near(
        eq_sol.readings[3].current.unwrap(),
        inductor.current.unwrap(),
    );
    near(
        eq_sol.readings[2].resistor_power.unwrap(),
        inductor.inductor_winding_power.unwrap(),
    );
    near(
        eq_sol.readings[3].inductor_energy.unwrap(),
        inductor.inductor_energy.unwrap(),
    );
}

#[test]
fn reference_circuit_d_rated_current_boundaries_and_negative_overload() {
    // Reference circuit D: Circuit A (100 mA) with rated current = 50 mA.
    let overcurrent = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.05),
        },
    );
    let sol = solver::solve(&overcurrent).unwrap();
    near(sol.readings[2].current.unwrap(), 0.1);
    near(sol.readings[2].voltage, 0.0);
    near(sol.readings[2].inductor_energy.unwrap(), 50e-6);
    assert!(
        sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("DC current")
                && d.message.contains("exceeds")
                && d.message.contains("0.05")
        }),
        "{:?}",
        sol.diagnostics
    );

    // Exact equality (|i| == rated_amperes) is permitted in both polarities.
    for volts in [10.0, -10.0] {
        let exact = series_rl_dc(
            volts,
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: Some(0.1),
            },
        );
        let exact_sol = solver::solve(&exact).unwrap();
        assert!(
            exact_sol.diagnostics.is_empty(),
            "exact equality should be permitted: {:?}",
            exact_sol.diagnostics
        );
        near(exact_sol.readings[2].current.unwrap(), volts / 100.0);
    }

    // Below rating emits no diagnostic.
    let within = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.15),
        },
    );
    assert!(solver::solve(&within).unwrap().diagnostics.is_empty());

    // Negative current exceeding rating emits a diagnostic and does not clamp current.
    let negative_over = series_rl_dc(
        -10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.05),
        },
    );
    let neg_sol = solver::solve(&negative_over).unwrap();
    near(neg_sol.readings[2].current.unwrap(), -0.1);
    near(neg_sol.readings[2].inductor_energy.unwrap(), 50e-6);
    assert!(
        neg_sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("exceeds")
        }),
        "{:?}",
        neg_sol.diagnostics
    );
}

#[test]
fn reversed_inductor_terminals_negate_voltage_and_current_while_preserving_power_and_energy() {
    // Swap inductor terminals: terminal 1 to Ground, terminal 2 to Resistor.
    for (winding_ohms, expected_v, expected_i, expected_p, expected_e) in [
        (None, 0.0, -0.1, 0.0, 50e-6),
        (Some(25.0), -2.0, -0.08, 0.16, 32e-6),
    ] {
        let mut circuit = series_rl_dc(
            10.0,
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms,
                rated_amperes: None,
            },
        );
        circuit.components[2].rotation = 3;
        circuit.connections.wires[1] = [3, 5];
        circuit.connections.wires[3] = [6, 4];

        let sol = solver::solve(&circuit).unwrap();
        assert!(sol.diagnostics.is_empty(), "{:?}", sol.diagnostics);
        let l = sol.readings[2];
        near(l.voltage, expected_v);
        if expected_v == 0.0 {
            assert!(!l.voltage.is_sign_negative());
        }
        near(l.current.unwrap(), expected_i);
        near(l.power().unwrap(), expected_p);
        assert!(!l.power().unwrap().is_sign_negative());
        near(l.inductor_energy.unwrap(), expected_e);
        match winding_ohms {
            None => assert_eq!(l.inductor_winding_power, None),
            Some(_) => near(l.inductor_winding_power.unwrap(), expected_p),
        }
    }
}

#[test]
fn multiple_inductors_valid_parallel_series_current_source_and_mixed_dc_topologies() {
    // 1. Two non-ideal inductors in parallel directly across 10 V: L1 (25 Ω) || L2 (50 Ω).
    let mut v1 = Component::new(Kind::Voltage, Point(-6, 0));
    v1.rotation = 1;
    v1.params = ComponentParams::Voltage { volts: 10.0 };
    let mut l1 = Component::new(Kind::Inductor, Point(0, 0));
    l1.rotation = 1;
    l1.params = ComponentParams::Inductor {
        henries: 0.01,
        winding_ohms: Some(25.0),
        rated_amperes: None,
    };
    let mut l2 = Component::new(Kind::Inductor, Point(6, 0));
    l2.rotation = 1;
    l2.params = ComponentParams::Inductor {
        henries: 0.02,
        winding_ohms: Some(50.0),
        rated_amperes: None,
    };
    let mut gnd = Component::new(Kind::Ground, Point(0, 6));
    gnd.rotation = 1;

    let parallel_non_ideal = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
            wires: vec![[0, 2], [2, 4], [1, 3], [3, 5], [3, 6]],
            ..Default::default()
        },
        components: vec![v1, l1, l2, gnd],
        wires: vec![
            Wire(Point(-6, -2), Point(0, -2)),
            Wire(Point(0, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 2)),
            Wire(Point(0, 2), Point(6, 2)),
            Wire(Point(0, 2), Point(0, 4)),
        ],
    };
    let sol = solver::solve(&parallel_non_ideal).unwrap();
    assert!(sol.diagnostics.is_empty(), "{:?}", sol.diagnostics);
    near(sol.readings[0].current.unwrap(), -0.6);
    near(sol.readings[1].current.unwrap(), 0.4);
    near(sol.readings[1].inductor_winding_power.unwrap(), 4.0);
    near(sol.readings[1].inductor_energy.unwrap(), 8e-4);
    near(sol.readings[2].current.unwrap(), 0.2);
    near(sol.readings[2].inductor_winding_power.unwrap(), 2.0);
    near(sol.readings[2].inductor_energy.unwrap(), 4e-4);

    // 2. Ideal inductor in parallel with a non-ideal inductor fed through 100 Ω:
    //    ideal L1 clamps the node to 0 V and carries all 100 mA; non-ideal L2 carries 0 A.
    let mut mixed_parallel = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut l_rw = Component::new(Kind::Inductor, Point(12, 0));
    l_rw.rotation = 1;
    l_rw.params = ComponentParams::Inductor {
        henries: 0.02,
        winding_ohms: Some(25.0),
        rated_amperes: None,
    };
    mixed_parallel.components.push(l_rw);
    mixed_parallel.connections.terminals.push(vec![7, 8]);
    mixed_parallel.wires.push(Wire(Point(6, -2), Point(12, -2)));
    mixed_parallel.wires.push(Wire(Point(6, 2), Point(12, 2)));
    mixed_parallel.connections.wires.push([4, 7]);
    mixed_parallel.connections.wires.push([5, 8]);
    let mixed_sol = solver::solve(&mixed_parallel).unwrap();
    assert!(
        mixed_sol.diagnostics.is_empty(),
        "{:?}",
        mixed_sol.diagnostics
    );
    near(mixed_sol.readings[2].current.unwrap(), 0.1);
    near(mixed_sol.readings[4].voltage, 0.0);
    near(mixed_sol.readings[4].current.unwrap(), 0.0);
    near(mixed_sol.readings[4].inductor_winding_power.unwrap(), 0.0);
    near(mixed_sol.readings[4].inductor_energy.unwrap(), 0.0);

    // 3. Two ideal inductors in series with a resistor and ammeter.
    let mut s_v = Component::new(Kind::Voltage, Point(-6, 0));
    s_v.rotation = 1;
    s_v.params = ComponentParams::Voltage { volts: 10.0 };
    let mut s_r = Component::new(Kind::Resistor, Point(0, -2));
    s_r.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let s_a = Component::new(Kind::Ammeter, Point(6, -2));
    let s_l1 = Component::new(Kind::Inductor, Point(12, -2));
    let mut s_l2 = Component::new(Kind::Inductor, Point(16, 0));
    s_l2.rotation = 1;
    s_l2.params = ComponentParams::Inductor {
        henries: 0.02,
        winding_ohms: None,
        rated_amperes: None,
    };
    let mut s_g = Component::new(Kind::Ground, Point(0, 6));
    s_g.rotation = 1;

    let series_chain = Circuit {
        connections: Connections {
            terminals: vec![
                vec![0, 1],
                vec![2, 3],
                vec![4, 5],
                vec![6, 7],
                vec![8, 9],
                vec![10],
            ],
            wires: vec![[0, 2], [3, 4], [5, 6], [7, 8], [1, 10], [10, 9]],
            ..Default::default()
        },
        components: vec![s_v, s_r, s_a, s_l1, s_l2, s_g],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(4, -2)),
            Wire(Point(8, -2), Point(10, -2)),
            Wire(Point(14, -2), Point(16, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(16, 2)),
        ],
    };
    let chain_sol = solver::solve(&series_chain).unwrap();
    assert!(chain_sol.diagnostics.is_empty());
    near(chain_sol.readings[2].current.unwrap(), 0.1);
    near(chain_sol.readings[3].current.unwrap(), 0.1);
    near(chain_sol.readings[3].inductor_energy.unwrap(), 50e-6);
    near(chain_sol.readings[4].current.unwrap(), 0.1);
    near(chain_sol.readings[4].inductor_energy.unwrap(), 100e-6);

    // 4. Current source driving an ideal inductor (and a non-ideal inductor) to Ground is valid in DC.
    for (winding_ohms, expected_v) in [(None, 0.0), (Some(25.0), 50.0)] {
        let mut isrc = Component::new(Kind::Current, Point(-6, 0));
        isrc.rotation = 3; // terminal 1 at bottom (Ground), terminal 2 at top (pushes +2 A into top)
        isrc.params = ComponentParams::Current { amperes: 2.0 };
        let mut ind = Component::new(Kind::Inductor, Point(6, 0));
        ind.rotation = 1;
        ind.params = ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms,
            rated_amperes: None,
        };
        let mut ground = Component::new(Kind::Ground, Point(0, 6));
        ground.rotation = 1;
        let current_fed = Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
                wires: vec![[1, 2], [0, 4], [4, 3]],
                ..Default::default()
            },
            components: vec![isrc, ind, ground],
            wires: vec![
                Wire(Point(-6, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        };
        let csol = solver::solve(&current_fed).unwrap();
        assert!(csol.diagnostics.is_empty(), "{:?}", csol.diagnostics);
        near(csol.readings[1].voltage, expected_v);
        near(csol.readings[1].current.unwrap(), 2.0);
        near(csol.readings[1].inductor_energy.unwrap(), 0.02);
    }

    // 5. Mixed capacitor + non-ideal inductor in parallel fed through 100 Ω:
    //    capacitor opens at DC and reads 2 V / 0 A while inductor carries 80 mA.
    let mut mixed_rlc = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );
    let mut cap = Component::new(Kind::Capacitor, Point(12, 0));
    cap.rotation = 1;
    mixed_rlc.components.push(cap);
    mixed_rlc.connections.terminals.push(vec![7, 8]);
    mixed_rlc.wires.push(Wire(Point(6, -2), Point(12, -2)));
    mixed_rlc.wires.push(Wire(Point(6, 2), Point(12, 2)));
    mixed_rlc.connections.wires.push([4, 7]);
    mixed_rlc.connections.wires.push([5, 8]);
    let rlc_sol = solver::solve(&mixed_rlc).unwrap();
    assert!(rlc_sol.diagnostics.is_empty());
    near(rlc_sol.readings[2].voltage, 2.0);
    near(rlc_sol.readings[2].current.unwrap(), 0.08);
    near(rlc_sol.readings[4].voltage, 2.0);
    assert_eq!(rlc_sol.readings[4].current, Some(0.0));
    assert_eq!(rlc_sol.readings[4].power(), Some(0.0));

    // 6. Bypassed non-ideal inductor emits a warning and solves cleanly to 0 V, 0 A.
    let mut bypassed = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );
    bypassed.wires.push(Wire(Point(6, -2), Point(6, 2)));
    bypassed.connections.wires.push([4, 5]);
    let bp_sol = solver::solve(&bypassed).unwrap();
    assert!(bp_sol.diagnostics.iter().any(|d| {
        d.severity == Severity::Warning
            && d.location == Some(Location::Component(2))
            && d.message.contains("bypassed")
    }));
    near(bp_sol.readings[2].voltage, 0.0);
    near(bp_sol.readings[2].current.unwrap(), 0.0);
    near(bp_sol.readings[2].inductor_winding_power.unwrap(), 0.0);
    near(bp_sol.readings[2].inductor_energy.unwrap(), 0.0);
}

#[test]
fn dc_diagnostics_reject_ideal_inductor_shorts_loops_floating_and_step_sources() {
    // 1. Shorted ideal inductor (both blank and explicit 0 Ω).
    for winding_ohms in [None, Some(0.0)] {
        let mut ind = Component::new(Kind::Inductor, Point(0, 0));
        ind.params = ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms,
            rated_amperes: None,
        };
        let mut gnd = Component::new(Kind::Ground, Point(0, 6));
        gnd.rotation = 1;
        let shorted = Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2]],
                wires: vec![[0, 1], [1, 2]],
                ..Default::default()
            },
            components: vec![ind, gnd],
            wires: vec![
                Wire(Point(-2, 0), Point(2, 0)),
                Wire(Point(2, 0), Point(0, 4)),
            ],
        };
        let err = solver::solve(&shorted).unwrap_err();
        assert!(
            err.iter().any(|d| {
                d.severity == Severity::Serious
                    && d.location == Some(Location::Component(0))
                    && d.message.contains("Ideal inductor is shorted")
            }),
            "{winding_ohms:?}: {err:?}"
        );
    }

    // 2. Parallel ideal inductors (undetermined DC current division), including blank + explicit 0 Ω.
    for second_rw in [None, Some(0.0)] {
        let mut parallel_ideal = series_rl_dc(
            10.0,
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let mut l2 = Component::new(Kind::Inductor, Point(12, 0));
        l2.rotation = 1;
        l2.params = ComponentParams::Inductor {
            henries: 0.02,
            winding_ohms: second_rw,
            rated_amperes: None,
        };
        parallel_ideal.components.push(l2);
        parallel_ideal.connections.terminals.push(vec![7, 8]);
        parallel_ideal.wires.push(Wire(Point(6, -2), Point(12, -2)));
        parallel_ideal.wires.push(Wire(Point(6, 2), Point(12, 2)));
        parallel_ideal.connections.wires.push([4, 7]);
        parallel_ideal.connections.wires.push([5, 8]);
        let err = solver::solve(&parallel_ideal).unwrap_err();
        assert!(
            err.iter().any(|d| {
                d.severity == Severity::Serious
                    && d.location == Some(Location::Component(4))
                    && d.message.contains("closes a loop")
                    && d.message.contains("ideal inductors")
            }),
            "{second_rw:?}: {err:?}"
        );
    }

    // 3. Ideal inductor directly across a voltage source (both 10 V and 0 V, and both component orders).
    for volts in [10.0, 0.0] {
        for inductor_first in [false, true] {
            let mut v = Component::new(Kind::Voltage, Point(-6, 0));
            v.rotation = 1;
            v.params = ComponentParams::Voltage { volts };
            let mut l = Component::new(Kind::Inductor, Point(6, 0));
            l.rotation = 1;
            let mut g = Component::new(Kind::Ground, Point(0, 6));
            g.rotation = 1;

            let (components, terminals, wires_conn) = if inductor_first {
                (
                    vec![l, v, g],
                    vec![vec![2, 3], vec![0, 1], vec![4]],
                    vec![[0, 2], [1, 4], [4, 3]],
                )
            } else {
                (
                    vec![v, l, g],
                    vec![vec![0, 1], vec![2, 3], vec![4]],
                    vec![[0, 2], [1, 4], [4, 3]],
                )
            };
            let circuit = Circuit {
                connections: Connections {
                    terminals,
                    wires: wires_conn,
                    ..Default::default()
                },
                components,
                wires: vec![
                    Wire(Point(-6, -2), Point(6, -2)),
                    Wire(Point(-6, 2), Point(0, 4)),
                    Wire(Point(0, 4), Point(6, 2)),
                ],
            };
            let err = solver::solve(&circuit).unwrap_err();
            assert!(
                err.iter().any(|d| {
                    d.severity == Severity::Serious
                        && d.location == Some(Location::Component(1))
                        && d.message.contains("closes a loop")
                        && d.message.contains("ideal inductors")
                }),
                "volts={volts}, inductor_first={inductor_first}: {err:?}"
            );
        }
    }

    // 4. Ideal inductor in parallel with an ideal ammeter.
    let mut with_ammeter = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut ammeter = Component::new(Kind::Ammeter, Point(12, 0));
    ammeter.rotation = 1;
    with_ammeter.components.push(ammeter);
    with_ammeter.connections.terminals.push(vec![7, 8]);
    with_ammeter.wires.push(Wire(Point(6, -2), Point(12, -2)));
    with_ammeter.wires.push(Wire(Point(6, 2), Point(12, 2)));
    with_ammeter.connections.wires.push([4, 7]);
    with_ammeter.connections.wires.push([5, 8]);
    let amm_err = solver::solve(&with_ammeter).unwrap_err();
    assert!(amm_err.iter().any(|d| {
        d.severity == Severity::Serious
            && d.location == Some(Location::Component(4))
            && d.message.contains("closes a loop")
    }));

    // 5. Floating inductor behind open-circuit capacitors in DC.
    let mut v = Component::new(Kind::Voltage, Point(-6, 0));
    v.rotation = 1;
    let c1 = Component::new(Kind::Capacitor, Point(0, -2));
    let l_float = Component::new(Kind::Inductor, Point(6, -2));
    let mut c2 = Component::new(Kind::Capacitor, Point(12, 0));
    c2.rotation = 1;
    let mut g = Component::new(Kind::Ground, Point(0, 6));
    g.rotation = 1;
    let floating = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
            wires: vec![[0, 2], [3, 4], [5, 6], [1, 8], [8, 7]],
            ..Default::default()
        },
        components: vec![v, c1, l_float, c2, g],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(4, -2)),
            Wire(Point(8, -2), Point(12, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(12, 2)),
        ],
    };
    let float_err = solver::solve(&floating).unwrap_err();
    assert!(
        float_err.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("floating")
                && d.message.contains("DC path to ground")
        }),
        "{float_err:?}"
    );

    // 6. Standalone DC still rejects StepVoltage even when an inductor is present.
    let mut step_rl = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    step_rl.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    };
    let step_err = solver::solve(&step_rl).unwrap_err();
    assert!(
        step_err.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(0))
                && d.message.contains("Step voltage sources")
        }),
        "{step_err:?}"
    );
}

#[test]
fn dc_inductor_derived_overflow_preserves_finite_voltage_and_current() {
    // 1. Stored energy overflow with finite V and I: 10 V / 1 Ω = 10 A, L = 1e308 H -> E = inf.
    let energy_overflow = series_rl_dc(
        10.0,
        1.0,
        ComponentParams::Inductor {
            henries: 1e308,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let sol = solver::solve(&energy_overflow).unwrap();
    near(sol.readings[2].voltage, 0.0);
    near(sol.readings[2].current.unwrap(), 10.0);
    assert!(sol.readings[2].inductor_energy.unwrap().is_infinite());
    assert!(
        sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("stored magnetic energy")
        }),
        "{:?}",
        sol.diagnostics
    );

    // 2. Terminal power, winding dissipation, and energy overflow with finite V and I:
    //    1e200 V directly across non-ideal inductor with Rw = 1 Ω, L = 1 H -> V = 1e200, I = 1e200.
    let mut v = Component::new(Kind::Voltage, Point(-6, 0));
    v.rotation = 1;
    v.params = ComponentParams::Voltage { volts: 1e200 };
    let mut l = Component::new(Kind::Inductor, Point(6, 0));
    l.rotation = 1;
    l.params = ComponentParams::Inductor {
        henries: 1.0,
        winding_ohms: Some(1.0),
        rated_amperes: None,
    };
    let mut g = Component::new(Kind::Ground, Point(0, 6));
    g.rotation = 1;
    let power_overflow = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![v, l, g],
        wires: vec![
            Wire(Point(-6, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    let psol = solver::solve(&power_overflow).unwrap();
    assert!(psol.readings[1].voltage.is_finite());
    assert!(psol.readings[1].current.unwrap().is_finite());
    assert!(psol.readings[1].power().unwrap().is_infinite());
    assert!(psol.readings[1]
        .inductor_winding_power
        .unwrap()
        .is_infinite());
    assert!(psol.readings[1].inductor_energy.unwrap().is_infinite());
    for expected in ["power", "stored magnetic energy", "winding dissipation"] {
        assert!(
            psol.diagnostics.iter().any(|d| {
                d.severity == Severity::Serious
                    && d.location == Some(Location::Component(1))
                    && d.message.contains(expected)
            }),
            "missing diagnostic for {expected}: {:?}",
            psol.diagnostics
        );
    }
}

#[test]
fn transient_state_inductor_history_companion_validation_and_rollback() {
    let mut circuit = Circuit {
        components: vec![
            Component::new(Kind::Inductor, Point(0, 0)),
            Component::new(Kind::Resistor, Point(0, 5)),
            Component::new(Kind::Inductor, Point(0, 10)),
        ],
        ..Circuit::default()
    };
    circuit.connections.terminals = vec![vec![0, 1], vec![2, 3], vec![4, 5]];
    circuit.components[2].params = ComponentParams::Inductor {
        henries: 0.01,
        winding_ohms: Some(25.0),
        rated_amperes: None,
    };

    let mut state = TransientState::initial(&circuit);
    assert_eq!(state.time_seconds, 0.0);
    assert_eq!(state.inductor_current(0), Some(0.0));
    assert_eq!(state.inductor_current(1), None);
    assert_eq!(state.inductor_current(2), Some(0.0));
    assert_eq!(state.inductor_current(3), None);

    // Companion evaluation does not mutate history and respects R_eff = L/h + R_w.
    state.commit_inductor_current(2, 0.08).unwrap();
    let config = TransientConfig::new(10e-6).unwrap();
    let terms = state.backward_euler_inductor(&circuit, config, 2).unwrap();
    near(terms.effective_ohms, 1025.0);
    near(terms.history_volts, -80.0);
    assert_eq!(state.inductor_current(2), Some(0.08));

    // Invalid indices and non-finite writes are rejected without mutating state.
    assert!(state.commit_inductor_current(1, 0.5).is_err());
    assert!(state.commit_inductor_current(9, 0.5).is_err());
    assert!(state.commit_inductor_current(2, f64::NAN).is_err());
    assert!(state.commit_inductor_current(2, f64::INFINITY).is_err());
    assert_eq!(state.inductor_current(2), Some(0.08));
    assert!(state.backward_euler_inductor(&circuit, config, 1).is_err());

    // Overflow, R_eff sum overflow, history overflow, and L/h underflow fail cleanly.
    let mut overflow_circuit = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: f64::MAX,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut ov_state = TransientState::initial(&overflow_circuit);
    ov_state.time_seconds = 2e-5;
    ov_state.commit_inductor_current(2, 2.0).unwrap();
    let before = ov_state.clone();
    for dt in [0.5, 1.0] {
        let err = ov_state
            .step_backward_euler(&overflow_circuit, TransientConfig::new(dt).unwrap())
            .unwrap_err();
        assert!(
            err.iter().any(|d| {
                d.severity == Severity::Serious
                    && d.location == Some(Location::Component(2))
                    && d.message.contains("inductor terms")
                    && d.message.contains("numeric range")
            }),
            "dt={dt}: {err:?}"
        );
        assert_eq!(ov_state, before);
    }

    // L/h + R_w overflow: both terms finite individually, sum overflows f64.
    overflow_circuit.components[2].params = ComponentParams::Inductor {
        henries: f64::MAX * 0.6,
        winding_ohms: Some(f64::MAX * 0.6),
        rated_amperes: None,
    };
    ov_state.commit_inductor_current(2, 0.0).unwrap();
    let before = ov_state.clone();
    let err = ov_state
        .step_backward_euler(&overflow_circuit, TransientConfig::new(1.0).unwrap())
        .unwrap_err();
    assert!(err.iter().any(|d| d.message.contains("inductor terms")));
    assert_eq!(ov_state, before);

    // L/h underflow to 0.0 fails cleanly without mutating state.
    overflow_circuit.components[2].params = ComponentParams::Inductor {
        henries: f64::MIN_POSITIVE,
        winding_ohms: None,
        rated_amperes: None,
    };
    let err = ov_state
        .step_backward_euler(&overflow_circuit, TransientConfig::new(f64::MAX).unwrap())
        .unwrap_err();
    assert!(err.iter().any(|d| d.message.contains("inductor terms")));
    assert_eq!(ov_state, before);

    // Mixed RC+RL failed step rolls back BOTH capacitor voltages and inductor currents.
    let mut mixed = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut cap = Component::new(Kind::Capacitor, Point(12, 0));
    cap.rotation = 1;
    mixed.components.push(cap);
    mixed.connections.terminals.push(vec![7, 8]);
    mixed.wires.push(Wire(Point(6, -2), Point(12, -2)));
    mixed.wires.push(Wire(Point(6, 2), Point(12, 2)));
    mixed.connections.wires.push([4, 7]);
    mixed.connections.wires.push([5, 8]);

    let mut mixed_state = TransientState::initial(&mixed);
    let dt = TransientConfig::new(10e-6).unwrap();
    mixed_state.step_backward_euler(&mixed, dt).unwrap();
    let saved_state = mixed_state.clone();
    assert!(saved_state.inductor_current(2).unwrap() > 0.0);
    assert!(saved_state.capacitor_voltage(4).unwrap() > 0.0);

    let mut broken = mixed.clone();
    broken.components[1].params = ComponentParams::Resistor {
        ohms: f64::MIN_POSITIVE,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    assert!(mixed_state.step_backward_euler(&broken, dt).is_err());
    assert_eq!(mixed_state, saved_state);
    assert!(mixed_state
        .step_backward_euler_to(&broken, saved_state.time_seconds + 5e-6)
        .is_err());
    assert_eq!(mixed_state, saved_state);
}

#[test]
fn reference_circuit_a_ideal_rl_charging_recurrence_energy_balance_and_convergence() {
    // Reference Circuit A: 10 V -- 100 Ω -- 10 mH -- Ground, dt = 10 µs, Start at zero.
    let circuit = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let dt = TransientConfig::new(10e-6).unwrap();
    let mut state =
        TransientState::with_initialization(&circuit, TransientInitialization::Zero).unwrap();
    assert_eq!(state.inductor_current(2), Some(0.0));

    let q: f64 = 10.0 / 11.0; // tau / (tau + h) = 100 us / 110 us
    let mut prev_i = 0.0_f64;
    let mut prev_e = 0.0_f64;
    for step in 1..=150 {
        let sol = state.step_backward_euler(&circuit, dt).unwrap();
        assert!(
            sol.diagnostics.is_empty(),
            "step {step}: {:?}",
            sol.diagnostics
        );
        let l = sol.readings[2];
        let r = sol.readings[1];
        let src = sol.readings[0];
        let expected_i = 0.1 * (1.0 - q.powi(step));
        let expected_v = 10.0 - 100.0 * expected_i;
        let expected_e = 0.5 * 0.01 * expected_i * expected_i;

        near(l.current.unwrap(), expected_i);
        near(l.voltage, expected_v);
        near(l.power().unwrap(), expected_v * expected_i);
        near(l.inductor_energy.unwrap(), expected_e);
        assert_eq!(l.inductor_winding_power, None);
        near(state.inductor_current(2).unwrap(), expected_i);

        // Instantaneous power conservation at every step.
        near(
            src.power().unwrap() + r.power().unwrap() + l.power().unwrap(),
            0.0,
        );
        // Exact Backward Euler discrete energy balance including numerical damping:
        // P_terminal * h = (E[k] - E[k-1]) + 0.5 * L * (i[k] - i[k-1])^2.
        let di = l.current.unwrap() - prev_i;
        let numerical_damping_j = 0.5 * 0.01 * di * di;
        near(
            l.power().unwrap() * 10e-6,
            (l.inductor_energy.unwrap() - prev_e) + numerical_damping_j,
        );

        if step == 1 {
            near(l.current.unwrap(), 0.1 / 11.0); // 9.090909 mA
            near(l.voltage, 100.0 / 11.0); // 9.090909 V
        }
        prev_i = l.current.unwrap();
        prev_e = l.inductor_energy.unwrap();
    }
    // After 150 steps (1.5 ms = 15*tau), current approaches 100 mA and energy approaches 50 µJ.
    assert!((prev_i - 0.1).abs() < 1e-6, "steady-state i = {prev_i}");
    assert!((prev_e - 50e-6).abs() < 1e-9, "steady-state E = {prev_e}");

    // Analytical convergence check at 100 µs, 200 µs, and 500 µs as dt decreases.
    let tau = 100e-6_f64;
    for target_t in [100e-6_f64, 200e-6, 500e-6] {
        let analytical = 0.1 * (1.0 - (-target_t / tau).exp());
        let mut previous_error = f64::INFINITY;
        for (dt_val, steps) in [
            (20e-6, (target_t / 20e-6).round() as usize),
            (10e-6, (target_t / 10e-6).round() as usize),
            (1e-6, (target_t / 1e-6).round() as usize),
        ] {
            let mut s = TransientState::initial(&circuit);
            let cfg = TransientConfig::new(dt_val).unwrap();
            let mut last_i = 0.0;
            for _ in 0..steps {
                last_i = s.step_backward_euler(&circuit, cfg).unwrap().readings[2]
                    .current
                    .unwrap();
            }
            let error = (last_i - analytical).abs();
            assert!(
                error < previous_error,
                "t={target_t}, dt={dt_val}: error {error} did not shrink below {previous_error}"
            );
            previous_error = error;
        }
        // At dt = 1 µs (tau / 100), Backward Euler is within 0.25 mA of continuous analytical.
        assert!(
            previous_error < 2.5e-4,
            "t={target_t}: err={previous_error}"
        );
    }
}

#[test]
fn reference_circuit_b_non_ideal_rl_charging_and_external_resistor_equivalence() {
    // Reference Circuit B: 10 V -- 100 Ω -- 10 mH (Rw = 25 Ω) -- Ground, dt = 10 µs.
    let non_ideal = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );

    // Equivalent circuit: 10 V -- 100 Ω -- 25 Ω (external) -- 10 mH (ideal) -- Ground.
    let mut src = Component::new(Kind::Voltage, Point(-6, 0));
    src.rotation = 1;
    src.params = ComponentParams::Voltage { volts: 10.0 };
    let mut r_ext = Component::new(Kind::Resistor, Point(0, -2));
    r_ext.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut r_wind = Component::new(Kind::Resistor, Point(6, -2));
    r_wind.params = ComponentParams::Resistor {
        ohms: 25.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut l_ideal = Component::new(Kind::Inductor, Point(10, 0));
    l_ideal.rotation = 1;
    let mut gnd = Component::new(Kind::Ground, Point(0, 6));
    gnd.rotation = 1;
    let equivalent = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
            wires: vec![[0, 2], [3, 4], [5, 6], [1, 8], [8, 7]],
            ..Default::default()
        },
        components: vec![src, r_ext, r_wind, l_ideal, gnd],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(4, -2)),
            Wire(Point(8, -2), Point(10, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(10, 2)),
        ],
    };

    let dt = TransientConfig::new(10e-6).unwrap();
    let mut state = TransientState::initial(&non_ideal);
    let mut eq_state = TransientState::initial(&equivalent);
    let q: f64 = 8.0 / 9.0; // tau = 80 us, q = 80 / (80 + 10) = 8/9

    let mut last_i = 0.0;
    let mut last_pw = 0.0;
    let mut last_e = 0.0;
    for step in 1..=100 {
        let sol = state.step_backward_euler(&non_ideal, dt).unwrap();
        let eq_sol = eq_state.step_backward_euler(&equivalent, dt).unwrap();
        assert!(sol.diagnostics.is_empty());
        assert!(eq_sol.diagnostics.is_empty());

        let l = sol.readings[2];
        let expected_i = 0.08 * (1.0 - q.powi(step));
        near(l.current.unwrap(), expected_i);
        if step == 1 {
            near(l.current.unwrap(), 10.0 / 1125.0); // 8.888889 mA
                                                     // Terminal power exceeds winding dissipation while charging the magnetic field.
            assert!(l.power().unwrap() > l.inductor_winding_power.unwrap());
        }

        // Exact step-by-step equivalence with ideal inductor + external 25 Ω series resistor.
        near(l.current.unwrap(), eq_sol.readings[3].current.unwrap());
        near(
            l.voltage,
            eq_sol.readings[2].voltage + eq_sol.readings[3].voltage,
        );
        near(
            l.inductor_winding_power.unwrap(),
            eq_sol.readings[2].resistor_power.unwrap(),
        );
        near(
            l.inductor_energy.unwrap(),
            eq_sol.readings[3].inductor_energy.unwrap(),
        );
        near(
            l.power().unwrap(),
            eq_sol.readings[2].power().unwrap() + eq_sol.readings[3].power().unwrap(),
        );

        last_i = l.current.unwrap();
        last_pw = l.inductor_winding_power.unwrap();
        last_e = l.inductor_energy.unwrap();
    }
    // Approaches 80 mA, 160 mW winding dissipation, 32 µJ stored energy.
    assert!((last_i - 0.08).abs() < 1e-6, "steady i = {last_i}");
    assert!((last_pw - 0.16).abs() < 1e-5, "steady Pw = {last_pw}");
    assert!((last_e - 32e-6).abs() < 1e-9, "steady E = {last_e}");
}

#[test]
fn reference_circuit_c_inductor_discharge_from_dc_init_reverses_voltage_and_releases_energy() {
    // Reference Circuit C: StepVoltage(10 V -> 0 V, T = 0 s) -- 100 Ω -- 10 mH -- Ground.
    let mut circuit = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    circuit.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };

    // Standalone DC still rejects StepVoltage.
    assert!(solver::solve(&circuit).is_err());

    let mut state =
        TransientState::with_initialization(&circuit, TransientInitialization::DcOperatingPoint)
            .unwrap();
    near(state.inductor_current(2).unwrap(), 0.1);

    let dt = TransientConfig::new(10e-6).unwrap();
    let q: f64 = 10.0 / 11.0;
    let mut prev_e = 50e-6_f64;
    for step in 1..=100 {
        let sol = state.step_backward_euler(&circuit, dt).unwrap();
        assert!(sol.diagnostics.is_empty(), "{:?}", sol.diagnostics);
        let l = sol.readings[2];
        let r = sol.readings[1];
        let expected_i = 0.1 * q.powi(step);
        let expected_v = -100.0 * expected_i;

        near(l.current.unwrap(), expected_i);
        near(l.voltage, expected_v);
        assert!(l.voltage < 0.0, "inductor voltage must reverse polarity");
        assert!(
            l.power().unwrap() < 0.0,
            "inductor must deliver power during discharge"
        );
        assert!(r.resistor_power.unwrap() > 0.0);
        near(r.power().unwrap() + l.power().unwrap(), 0.0);
        assert!(l.inductor_energy.unwrap() < prev_e);
        prev_e = l.inductor_energy.unwrap();

        if step == 1 {
            near(l.current.unwrap(), 1.0 / 11.0); // 90.909091 mA
            near(l.voltage, -100.0 / 11.0); // -9.090909 V
        }
    }
    assert!(state.inductor_current(2).unwrap() < 1e-5);
    assert!(prev_e < 1e-12);

    // Non-ideal discharge distinguishes negative terminal power from positive winding heating.
    circuit.components[2].params = ComponentParams::Inductor {
        henries: 0.01,
        winding_ohms: Some(25.0),
        rated_amperes: None,
    };
    let mut ni_state =
        TransientState::with_initialization(&circuit, TransientInitialization::DcOperatingPoint)
            .unwrap();
    near(ni_state.inductor_current(2).unwrap(), 0.08);
    let step1 = ni_state.step_backward_euler(&circuit, dt).unwrap();
    let l1 = step1.readings[2];
    near(l1.current.unwrap(), 0.08 * (8.0 / 9.0));
    assert!(l1.voltage < 0.0);
    assert!(l1.power().unwrap() < 0.0);
    assert!(l1.inductor_winding_power.unwrap() > 0.0);
}

#[test]
fn reference_circuit_d_transient_rated_current_triggers_continues_and_recovers() {
    // 1. Charging Circuit A with rated_amperes = 50 mA: starts within rating, exceeds later, never clamps.
    let charging = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: Some(0.05),
        },
    );
    let dt = TransientConfig::new(10e-6).unwrap();
    let mut state = TransientState::initial(&charging);
    let mut saw_ok = false;
    let mut saw_overcurrent = false;
    for step in 1..=20 {
        let sol = state.step_backward_euler(&charging, dt).unwrap();
        let i = sol.readings[2].current.unwrap();
        let expected_i = 0.1 * (1.0 - (10.0_f64 / 11.0).powi(step));
        near(i, expected_i);
        let has_over = sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("Transient current")
                && d.message.contains("exceeds")
        });
        if i <= 0.05 {
            assert!(
                !has_over,
                "step {step} (i={i}) should not trigger overcurrent"
            );
            saw_ok = true;
        } else {
            assert!(has_over, "step {step} (i={i}) should trigger overcurrent");
            saw_overcurrent = true;
        }
    }
    assert!(saw_ok && saw_overcurrent);

    // 2. Discharging Circuit C with rated_amperes = 50 mA: starts overcurrent and recovers cleanly.
    let mut discharging = charging.clone();
    discharging.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    let mut dstate = TransientState::with_initialization(
        &discharging,
        TransientInitialization::DcOperatingPoint,
    )
    .unwrap();
    near(dstate.inductor_current(2).unwrap(), 0.1);
    let mut saw_overload = false;
    let mut saw_recovered = false;
    for _ in 1..=20 {
        let sol = dstate.step_backward_euler(&discharging, dt).unwrap();
        let i = sol.readings[2].current.unwrap();
        let has_over = sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("exceeds")
        });
        if i > 0.05 {
            assert!(has_over);
            saw_overload = true;
        } else {
            assert!(
                !has_over,
                "overcurrent diagnostic must clear after recovery (i={i})"
            );
            saw_recovered = true;
        }
    }
    assert!(saw_overload && saw_recovered);

    // 3. v0.0.21 pre-switch diagnostic lifecycle: non-fatal t = 0⁻ overcurrent (100 mA > 95 mA)
    //    does not block initialization and does not leak into step 1 once current drops to 90.91 mA.
    discharging.components[2].params = ComponentParams::Inductor {
        henries: 0.01,
        winding_ohms: None,
        rated_amperes: Some(0.095),
    };
    let mut lifecycle = TransientState::with_initialization(
        &discharging,
        TransientInitialization::DcOperatingPoint,
    )
    .unwrap();
    let step1 = lifecycle.step_backward_euler(&discharging, dt).unwrap();
    near(step1.readings[2].current.unwrap(), 1.0 / 11.0);
    assert!(step1.diagnostics.is_empty(), "{:?}", step1.diagnostics);
}

#[test]
fn transient_reversed_polarity_dc_steady_state_parallel_inductors_mixed_rlc_and_shortened_step() {
    let dt = TransientConfig::new(10e-6).unwrap();

    // 1. Constant 10 V RL with Start from DC operating point stays in exact steady state.
    let constant_rl = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut dc_steady = TransientState::with_initialization(
        &constant_rl,
        TransientInitialization::DcOperatingPoint,
    )
    .unwrap();
    near(dc_steady.inductor_current(2).unwrap(), 0.1);
    for _ in 0..5 {
        let sol = dc_steady.step_backward_euler(&constant_rl, dt).unwrap();
        assert!(sol.diagnostics.is_empty());
        near(sol.readings[2].current.unwrap(), 0.1);
        near(sol.readings[2].voltage, 0.0);
        near(sol.readings[2].inductor_energy.unwrap(), 50e-6);
    }

    // 2. Reversed inductor terminals negate voltage and current in both charging and discharging.
    let mut rev_discharge = constant_rl.clone();
    rev_discharge.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    rev_discharge.components[2].rotation = 3;
    rev_discharge.connections.wires[1] = [3, 5];
    rev_discharge.connections.wires[3] = [6, 4];
    let mut rev_state = TransientState::with_initialization(
        &rev_discharge,
        TransientInitialization::DcOperatingPoint,
    )
    .unwrap();
    near(rev_state.inductor_current(2).unwrap(), -0.1);
    let step1 = rev_state.step_backward_euler(&rev_discharge, dt).unwrap();
    near(step1.readings[2].current.unwrap(), -1.0 / 11.0);
    near(step1.readings[2].voltage, 100.0 / 11.0);
    assert!(step1.readings[2].power().unwrap() < 0.0);

    // 3. Parallel ideal inductors (invalid in DC / DC-init, VALID in zero-start transient!).
    //    10 V -- 100 Ω -- (L1 = 10 mH || L2 = 30 mH) -- Ground: L_eq = 7.5 mH, currents split 3:1.
    let mut parallel_ideal = constant_rl.clone();
    let mut l2 = Component::new(Kind::Inductor, Point(12, 0));
    l2.rotation = 1;
    l2.params = ComponentParams::Inductor {
        henries: 0.03,
        winding_ohms: None,
        rated_amperes: None,
    };
    parallel_ideal.components.push(l2);
    parallel_ideal.connections.terminals.push(vec![7, 8]);
    parallel_ideal.wires.push(Wire(Point(6, -2), Point(12, -2)));
    parallel_ideal.wires.push(Wire(Point(6, 2), Point(12, 2)));
    parallel_ideal.connections.wires.push([4, 7]);
    parallel_ideal.connections.wires.push([5, 8]);

    assert!(TransientState::with_initialization(
        &parallel_ideal,
        TransientInitialization::DcOperatingPoint
    )
    .is_err());
    let mut par_state =
        TransientState::with_initialization(&parallel_ideal, TransientInitialization::Zero)
            .unwrap();
    let par_step1 = par_state.step_backward_euler(&parallel_ideal, dt).unwrap();
    assert!(par_step1.diagnostics.is_empty());
    // L_eq = 7.5 mH -> L_eq/h = 750 Ω -> i_total = 10 / 850 A, i1 = 3/4, i2 = 1/4.
    let i_total = 10.0 / 850.0;
    near(par_step1.readings[2].current.unwrap(), 0.75 * i_total);
    near(par_step1.readings[4].current.unwrap(), 0.25 * i_total);
    near(par_step1.readings[2].voltage, par_step1.readings[4].voltage);

    // 4. Ideal inductor directly across DC voltage source (invalid in DC, VALID in zero-start transient!).
    //    V = 10 V, L = 10 mH -> di/dt = 1000 A/s -> i[k] = k * 10 mA at dt = 10 µs.
    let mut v_src = Component::new(Kind::Voltage, Point(-6, 0));
    v_src.rotation = 1;
    v_src.params = ComponentParams::Voltage { volts: 10.0 };
    let mut l_direct = Component::new(Kind::Inductor, Point(6, 0));
    l_direct.rotation = 1;
    let mut g = Component::new(Kind::Ground, Point(0, 6));
    g.rotation = 1;
    let direct_vl = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![v_src, l_direct, g],
        wires: vec![
            Wire(Point(-6, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    assert!(solver::solve(&direct_vl).is_err());
    let mut vl_state = TransientState::initial(&direct_vl);
    for step in 1..=5 {
        let sol = vl_state.step_backward_euler(&direct_vl, dt).unwrap();
        assert!(sol.diagnostics.is_empty());
        near(sol.readings[1].voltage, 10.0);
        near(sol.readings[1].current.unwrap(), f64::from(step) * 0.01);
    }

    // 5. Mixed RLC: Step(10 -> 0 V) -- 100 Ω -- (L = 10 mH (Rw = 25 Ω) || C = 1 µF) -- Ground
    //    under DC operating-point init initializes BOTH capacitor voltage (2 V) and inductor current (80 mA).
    let mut rlc = series_rl_dc(
        10.0,
        100.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: Some(25.0),
            rated_amperes: None,
        },
    );
    rlc.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    let mut cap = Component::new(Kind::Capacitor, Point(12, 0));
    cap.rotation = 1;
    cap.params = ComponentParams::Capacitor { farads: 1e-6 };
    rlc.components.push(cap);
    rlc.connections.terminals.push(vec![7, 8]);
    rlc.wires.push(Wire(Point(6, -2), Point(12, -2)));
    rlc.wires.push(Wire(Point(6, 2), Point(12, 2)));
    rlc.connections.wires.push([4, 7]);
    rlc.connections.wires.push([5, 8]);

    let mut rlc_state =
        TransientState::with_initialization(&rlc, TransientInitialization::DcOperatingPoint)
            .unwrap();
    near(rlc_state.inductor_current(2).unwrap(), 0.08);
    near(rlc_state.capacitor_voltage(4).unwrap(), 2.0);
    // At t = 10 µs: KCL at node (V_src = 0):
    // V/100 + (1e-6/10e-6)*(V - 2) + (V + 80)/1025 = 0  =>  (0.01 + 0.1 + 1/1025)*V = 0.2 - 80/1025.
    let expected_v = (0.2 - 80.0 / 1025.0) / (0.11 + 1.0 / 1025.0);
    let expected_il = (expected_v + 80.0) / 1025.0;
    let rlc_step1 = rlc_state.step_backward_euler(&rlc, dt).unwrap();
    assert!(rlc_step1.diagnostics.is_empty());
    near(rlc_step1.readings[4].voltage, expected_v);
    near(rlc_step1.readings[2].current.unwrap(), expected_il);

    // 6. Series inductors (L1 = 4 mH + L2 = 6 mH = 10 mH equivalent) match Reference Circuit A.
    let mut sv = Component::new(Kind::Voltage, Point(-6, 0));
    sv.rotation = 1;
    sv.params = ComponentParams::Voltage { volts: 10.0 };
    let mut sr = Component::new(Kind::Resistor, Point(0, -2));
    sr.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut sl1 = Component::new(Kind::Inductor, Point(6, -2));
    sl1.params = ComponentParams::Inductor {
        henries: 0.004,
        winding_ohms: None,
        rated_amperes: None,
    };
    let mut sl2 = Component::new(Kind::Inductor, Point(10, 0));
    sl2.rotation = 1;
    sl2.params = ComponentParams::Inductor {
        henries: 0.006,
        winding_ohms: None,
        rated_amperes: None,
    };
    let mut sg = Component::new(Kind::Ground, Point(0, 6));
    sg.rotation = 1;
    let series_l = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
            wires: vec![[0, 2], [3, 4], [5, 6], [1, 8], [8, 7]],
            ..Default::default()
        },
        components: vec![sv, sr, sl1, sl2, sg],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(4, -2)),
            Wire(Point(8, -2), Point(10, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(10, 2)),
        ],
    };
    let mut sl_state = TransientState::initial(&series_l);
    let sl_step1 = sl_state.step_backward_euler(&series_l, dt).unwrap();
    assert!(sl_step1.diagnostics.is_empty());
    near(sl_step1.readings[2].current.unwrap(), 0.1 / 11.0);
    near(sl_step1.readings[3].current.unwrap(), 0.1 / 11.0);
    near(sl_step1.readings[2].voltage, 40.0 / 11.0);
    near(sl_step1.readings[3].voltage, 60.0 / 11.0);

    // 7. Two independent RL branches sharing ground (one charging 0 -> 10 V, one discharging 10 -> 0 V).
    let mut b1_v = Component::new(Kind::StepVoltage, Point(-12, 0));
    b1_v.rotation = 1;
    b1_v.params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    };
    let mut b1_r = Component::new(Kind::Resistor, Point(-6, -2));
    b1_r.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut b1_l = Component::new(Kind::Inductor, Point(-2, 0));
    b1_l.rotation = 1;
    let mut b2_v = Component::new(Kind::StepVoltage, Point(4, 0));
    b2_v.rotation = 1;
    b2_v.params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    let mut b2_r = Component::new(Kind::Resistor, Point(10, -2));
    b2_r.params = ComponentParams::Resistor {
        ohms: 100.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut b2_l = Component::new(Kind::Inductor, Point(14, 0));
    b2_l.rotation = 1;
    let mut bg = Component::new(Kind::Ground, Point(0, 6));
    bg.rotation = 1;
    let two_branches = Circuit {
        connections: Connections {
            terminals: vec![
                vec![0, 1],
                vec![2, 3],
                vec![4, 5],
                vec![6, 7],
                vec![8, 9],
                vec![10, 11],
                vec![12],
            ],
            wires: vec![
                [0, 2],
                [3, 4],
                [6, 8],
                [9, 10],
                [1, 12],
                [5, 12],
                [7, 12],
                [11, 12],
            ],
            ..Default::default()
        },
        components: vec![b1_v, b1_r, b1_l, b2_v, b2_r, b2_l, bg],
        wires: vec![
            Wire(Point(-12, -2), Point(-8, -2)),
            Wire(Point(-4, -2), Point(-2, -2)),
            Wire(Point(4, -2), Point(8, -2)),
            Wire(Point(12, -2), Point(14, -2)),
            Wire(Point(-12, 2), Point(0, 4)),
            Wire(Point(-2, 2), Point(0, 4)),
            Wire(Point(4, 2), Point(0, 4)),
            Wire(Point(14, 2), Point(0, 4)),
        ],
    };
    let mut tb_state = TransientState::with_initialization(
        &two_branches,
        TransientInitialization::DcOperatingPoint,
    )
    .unwrap();
    near(tb_state.inductor_current(2).unwrap(), 0.0);
    near(tb_state.inductor_current(5).unwrap(), 0.1);
    let tb_step1 = tb_state.step_backward_euler(&two_branches, dt).unwrap();
    assert!(tb_step1.diagnostics.is_empty());
    near(tb_step1.readings[2].current.unwrap(), 0.1 / 11.0);
    near(tb_step1.readings[5].current.unwrap(), 1.0 / 11.0);

    // 8. Shortened final step via step_backward_euler_to uses the exact remaining duration.
    let mut s_short = TransientState::initial(&constant_rl);
    s_short.step_backward_euler(&constant_rl, dt).unwrap();
    s_short.step_backward_euler(&constant_rl, dt).unwrap();
    let i_after_2 = s_short.inductor_current(2).unwrap();
    let sol_final = s_short.step_backward_euler_to(&constant_rl, 25e-6).unwrap();
    assert_eq!(s_short.time_seconds, 25e-6);
    // Remaining h = 5 µs: L/h = 2000 Ω, (2000 + 100) * i_final = 10 + 2000 * i_after_2.
    let expected_final_i = (10.0 + 2000.0 * i_after_2) / 2100.0;
    near(sol_final.readings[2].current.unwrap(), expected_final_i);
    near(s_short.inductor_current(2).unwrap(), expected_final_i);
}

#[test]
fn impulse_warnings_detect_il_cutsets_and_vc_loops_without_false_positives() {
    // Helper: I (amps) -- L (params) -- Ground.
    let current_inductor = |amps: f64, ind_params: ComponentParams| {
        let mut isrc = Component::new(Kind::Current, Point(-6, 0));
        isrc.rotation = 3; // pushes +amps from Ground into top node
        isrc.params = ComponentParams::Current { amperes: amps };
        let mut ind = Component::new(Kind::Inductor, Point(6, 0));
        ind.rotation = 1;
        ind.params = ind_params;
        let mut g = Component::new(Kind::Ground, Point(0, 6));
        g.rotation = 1;
        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
                wires: vec![[1, 2], [0, 4], [4, 3]],
                ..Default::default()
            },
            components: vec![isrc, ind, g],
            wires: vec![
                Wire(Point(-6, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    };

    // 1. Incompatible I-L cutset under Start at zero (ideal AND with series winding resistance):
    //    produces timestep-dependent voltage spike and a run-retained warning without duplicates.
    for winding_ohms in [None, Some(25.0)] {
        let circuit = current_inductor(
            2.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms,
                rated_amperes: None,
            },
        );
        let rw = winding_ohms.unwrap_or(0.0);

        for dt_val in [1e-3, 100e-6] {
            let mut state = TransientState::initial(&circuit);
            let dt = TransientConfig::new(dt_val).unwrap();
            let step1 = state.step_backward_euler(&circuit, dt).unwrap();
            // Step 1 voltage scales inversely with timestep: L * 2 / h + 2 * Rw.
            near(step1.readings[1].current.unwrap(), 2.0);
            near(step1.readings[1].voltage, 0.01 * 2.0 / dt_val + 2.0 * rw);
            let il_warnings: Vec<_> = step1
                .diagnostics
                .iter()
                .filter(|d| {
                    d.severity == Severity::Warning
                        && d.location == Some(Location::Component(1))
                        && d.message.contains("cutset")
                        && d.message.contains("timestep")
                })
                .collect();
            assert_eq!(il_warnings.len(), 1, "{:?}", step1.diagnostics);

            // Steps 2 and 3 retain the warning exactly once (never dropped, never duplicated).
            for _ in 2..=3 {
                let later = state.step_backward_euler(&circuit, dt).unwrap();
                near(later.readings[1].current.unwrap(), 2.0);
                near(later.readings[1].voltage, 2.0 * rw);
                let retained: Vec<_> = later
                    .diagnostics
                    .iter()
                    .filter(|d| {
                        d.severity == Severity::Warning
                            && d.location == Some(Location::Component(1))
                            && d.message.contains("cutset")
                    })
                    .collect();
                assert_eq!(retained.len(), 1, "{:?}", later.diagnostics);
            }
        }

        // Same I-L circuit under Start from DC operating point has compatible i_L(0⁻) = 2 A -> NO warning!
        let mut dc_state = TransientState::with_initialization(
            &circuit,
            TransientInitialization::DcOperatingPoint,
        )
        .unwrap();
        near(dc_state.inductor_current(1).unwrap(), 2.0);
        let s1 = dc_state
            .step_backward_euler(&circuit, TransientConfig::new(1e-3).unwrap())
            .unwrap();
        assert!(s1.diagnostics.is_empty(), "{:?}", s1.diagnostics);
        near(s1.readings[1].voltage, 2.0 * rw);
    }

    // 2. Compatible I-L variations that must NOT produce false positives:
    //    (a) 0 A current source into inductor under Start at zero.
    let zero_i = current_inductor(
        0.0,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        },
    );
    let mut s_zero = TransientState::initial(&zero_i);
    assert!(s_zero
        .step_backward_euler(&zero_i, TransientConfig::new(1e-3).unwrap())
        .unwrap()
        .diagnostics
        .is_empty());

    //    (b) Parallel resistor OR parallel capacitor across L breaks the I-L cutset.
    for shunt_kind in [Kind::Resistor, Kind::Capacitor] {
        let mut shunted = current_inductor(
            2.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let mut shunt = Component::new(shunt_kind, Point(12, 0));
        shunt.rotation = 1;
        shunted.components.push(shunt);
        shunted.connections.terminals.push(vec![5, 6]);
        shunted.wires.push(Wire(Point(6, -2), Point(12, -2)));
        shunted.wires.push(Wire(Point(6, 2), Point(12, 2)));
        shunted.connections.wires.push([2, 5]);
        shunted.connections.wires.push([3, 6]);

        let mut s = TransientState::initial(&shunted);
        let sol = s
            .step_backward_euler(&shunted, TransientConfig::new(10e-6).unwrap())
            .unwrap();
        assert!(
            sol.diagnostics.is_empty(),
            "parallel {shunt_kind:?} should avoid I-L cutset warning: {:?}",
            sol.diagnostics
        );
    }

    //    (c) Selective cutset: I1 -- (L1 || R1) -- L2 -- Ground under Start at zero
    //        flags ONLY L2 (crossing the cutset), NOT L1 (shunted by R1).
    let mut isrc = Component::new(Kind::Current, Point(-6, 0));
    isrc.rotation = 3;
    isrc.params = ComponentParams::Current { amperes: 2.0 };
    let l1_shunted = Component::new(Kind::Inductor, Point(0, -2));
    let r_shunt = Component::new(Kind::Resistor, Point(0, -6));
    let mut l2_cutset = Component::new(Kind::Inductor, Point(6, 0));
    l2_cutset.rotation = 1;
    let mut g = Component::new(Kind::Ground, Point(0, 6));
    g.rotation = 1;
    let selective = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
            wires: vec![[1, 2], [1, 4], [3, 6], [5, 6], [0, 8], [8, 7]],
            ..Default::default()
        },
        components: vec![isrc, l1_shunted, r_shunt, l2_cutset, g],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(-6, -2), Point(-2, -6)),
            Wire(Point(2, -2), Point(6, -2)),
            Wire(Point(2, -6), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    let mut sel_state = TransientState::initial(&selective);
    let sel_sol = sel_state
        .step_backward_euler(&selective, TransientConfig::new(1e-3).unwrap())
        .unwrap();
    let flagged: Vec<_> = sel_sol
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning && d.message.contains("cutset"))
        .map(|d| d.location)
        .collect();
    assert_eq!(
        flagged,
        vec![Some(Location::Component(3))],
        "{:?}",
        sel_sol.diagnostics
    );

    //    (d) Extreme voltage magnitude (0.9e308 V) across tiny capacitor still triggers V-C warning
    //        without additive scale overflow masking the mismatch.
    let mut big_v = Component::new(Kind::Voltage, Point(-6, 0));
    big_v.rotation = 1;
    big_v.params = ComponentParams::Voltage { volts: 0.9e308 };
    let mut tiny_c = Component::new(Kind::Capacitor, Point(6, 0));
    tiny_c.rotation = 1;
    tiny_c.params = ComponentParams::Capacitor { farads: 1e-305 };
    let mut big_g = Component::new(Kind::Ground, Point(0, 6));
    big_g.rotation = 1;
    let extreme_vc = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[0, 2], [1, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![big_v, tiny_c, big_g],
        wires: vec![
            Wire(Point(-6, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };
    let mut ext_state = TransientState::initial(&extreme_vc);
    let ext_sol = ext_state
        .step_backward_euler(&extreme_vc, TransientConfig::new(1.0).unwrap())
        .unwrap();
    assert!(
        ext_sol.diagnostics.iter().any(|d| {
            d.severity == Severity::Warning
                && d.location == Some(Location::Component(1))
                && d.message.contains("capacitor")
        }),
        "{:?}",
        ext_sol.diagnostics
    );

    // 3. Incompatible V-C loop (StepVoltage 0 -> 10 V, T = 0 s directly across C = 10 µF):
    //    warns under BOTH Zero and DC init, retained once across steps, scales as C * ΔV / dt.
    let direct_vc = |source_params: ComponentParams| {
        let mut src = Component::new(Kind::Voltage, Point(-6, 0));
        src.rotation = 1;
        src.params = source_params;
        let mut cap = Component::new(Kind::Capacitor, Point(6, 0));
        cap.rotation = 1;
        cap.params = ComponentParams::Capacitor { farads: 10e-6 };
        let mut g = Component::new(Kind::Ground, Point(0, 6));
        g.rotation = 1;
        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
                wires: vec![[0, 2], [1, 4], [4, 3]],
                ..Default::default()
            },
            components: vec![src, cap, g],
            wires: vec![
                Wire(Point(-6, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    };

    let step_vc = direct_vc(ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    });
    for init in [
        TransientInitialization::Zero,
        TransientInitialization::DcOperatingPoint,
    ] {
        let mut state = TransientState::with_initialization(&step_vc, init).unwrap();
        let dt = TransientConfig::new(1e-3).unwrap();
        let s1 = state.step_backward_euler(&step_vc, dt).unwrap();
        near(s1.readings[1].voltage, 10.0);
        near(s1.readings[1].current.unwrap(), 10e-6 * 10.0 / 1e-3); // 100 mA spike
        let vc_warnings: Vec<_> = s1
            .diagnostics
            .iter()
            .filter(|d| {
                d.severity == Severity::Warning
                    && d.location == Some(Location::Component(1))
                    && d.message.contains("capacitor")
                    && d.message.contains("timestep")
            })
            .collect();
        assert_eq!(vc_warnings.len(), 1, "{init:?}: {:?}", s1.diagnostics);

        // Step 2 keeps the warning exactly once even though current is now 0 A.
        let s2 = state.step_backward_euler(&step_vc, dt).unwrap();
        near(s2.readings[1].current.unwrap(), 0.0);
        assert_eq!(
            s2.diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Warning && d.message.contains("capacitor"))
                .count(),
            1
        );
    }

    // 4. Compatible V-C configurations that must NOT produce false positives:
    //    (a) Constant 10 V DC across C under Start from DC operating point.
    let dc_vc = direct_vc(ComponentParams::Voltage { volts: 10.0 });
    let mut dc_vc_state =
        TransientState::with_initialization(&dc_vc, TransientInitialization::DcOperatingPoint)
            .unwrap();
    assert!(dc_vc_state
        .step_backward_euler(&dc_vc, TransientConfig::new(1e-3).unwrap())
        .unwrap()
        .diagnostics
        .is_empty());
    //    Whereas under Start at zero, DC 10 V across C DOES jump from 0 to 10 V -> warns!
    let mut zero_vc_state = TransientState::initial(&dc_vc);
    assert!(zero_vc_state
        .step_backward_euler(&dc_vc, TransientConfig::new(1e-3).unwrap())
        .unwrap()
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning && d.location == Some(Location::Component(1))));

    //    (b) Ramped StepVoltage (0 -> 10 V, T = 2 ms) directly across C: smooth 50 mA, NO warning!
    let ramped_vc = direct_vc(ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 2e-3,
    });
    for init in [
        TransientInitialization::Zero,
        TransientInitialization::DcOperatingPoint,
    ] {
        let mut s = TransientState::with_initialization(&ramped_vc, init).unwrap();
        let sol = s
            .step_backward_euler(&ramped_vc, TransientConfig::new(1e-3).unwrap())
            .unwrap();
        assert!(
            sol.diagnostics.is_empty(),
            "{init:?}: {:?}",
            sol.diagnostics
        );
        near(sol.readings[1].voltage, 5.0);
        near(sol.readings[1].current.unwrap(), 0.05);
    }
}

#[test]
fn numerical_robustness_handles_extreme_valid_regimes_and_rejects_unconditioned_cutset() {
    // 1. Voltage-driven RL handles both tiny R_eff (1 pH / 1000 s = 1e-15 Ω)
    //    and huge R_eff (10 mH / 1e-18 s = 1e16 Ω) accurately without false singularity.
    for (henries, dt_val) in [(1e-12, 1000.0), (0.01, 1e-12), (0.01, 1e-18), (100.0, 1e-6)] {
        let circuit = series_rl_dc(
            10.0,
            100.0,
            ComponentParams::Inductor {
                henries,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let mut state = TransientState::initial(&circuit);
        let sol = state
            .step_backward_euler(&circuit, TransientConfig::new(dt_val).unwrap())
            .unwrap();
        let r_eff = henries / dt_val;
        let expected_i = 10.0 / (100.0 + r_eff);
        let actual_i = sol.readings[2].current.unwrap();
        assert!(
            (actual_i - expected_i).abs() <= 1e-11 * expected_i.abs().max(1e-30),
            "L={henries}, dt={dt_val}: actual={actual_i}, expected={expected_i}"
        );
    }

    // 2. Pure current-driven I-L cutset solves accurately when R_eff <= 1e12 Ω,
    //    and fails cleanly (rolling back state) when R_eff exceeds the solver's 1e13 conditioning limit.
    let mut isrc = Component::new(Kind::Current, Point(-6, 0));
    isrc.rotation = 3;
    isrc.params = ComponentParams::Current { amperes: 1.0 };
    let mut ind = Component::new(Kind::Inductor, Point(6, 0));
    ind.rotation = 1;
    ind.params = ComponentParams::Inductor {
        henries: 10.0,
        winding_ohms: None,
        rated_amperes: None,
    };
    let mut g = Component::new(Kind::Ground, Point(0, 6));
    g.rotation = 1;
    let il_circuit = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[1, 2], [0, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![isrc, ind, g],
        wires: vec![
            Wire(Point(-6, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    };

    // R_eff = 10 H / 1e-11 s = 1e12 Ω -> solves accurately.
    let mut ok_state =
        TransientState::with_initialization(&il_circuit, TransientInitialization::DcOperatingPoint)
            .unwrap();
    let ok_sol = ok_state
        .step_backward_euler(&il_circuit, TransientConfig::new(1e-11).unwrap())
        .unwrap();
    near(ok_sol.readings[1].current.unwrap(), 1.0);
    near(ok_sol.readings[1].voltage, 0.0);

    // R_eff = 10 H / 1e-13 s = 1e14 Ω -> exceeds pivot threshold; rejected cleanly without corrupting state.
    let before = ok_state.clone();
    let err = ok_state
        .step_backward_euler(&il_circuit, TransientConfig::new(1e-13).unwrap())
        .unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.severity == Severity::Serious && d.message.contains("singular")),
        "{err:?}"
    );
    assert_eq!(ok_state, before);
}

fn assert_readings_bit_eq(left: &[solver::Reading], right: &[solver::Reading]) {
    assert_eq!(left.len(), right.len());
    for (a, b) in left.iter().zip(right) {
        assert_eq!(a.voltage.to_bits(), b.voltage.to_bits());
        assert_eq!(a.current.map(f64::to_bits), b.current.map(f64::to_bits));
        assert_eq!(
            a.resistor_power.map(f64::to_bits),
            b.resistor_power.map(f64::to_bits)
        );
        assert_eq!(
            a.inductor_energy.map(f64::to_bits),
            b.inductor_energy.map(f64::to_bits)
        );
        assert_eq!(
            a.inductor_winding_power.map(f64::to_bits),
            b.inductor_winding_power.map(f64::to_bits)
        );
    }
}

#[test]
fn saved_rl_charge_example_round_trips_and_matches_analytical_and_backward_euler_references() {
    use cirtam_core::analysis::{auto_analysis, AnalysisKind};
    use cirtam_core::circuit::Appearance;
    use cirtam_core::persistence;

    let raw = include_str!("../../../examples/rl-charge.crtm");
    let circuit = persistence::decode(raw).unwrap();
    circuit.validate_geometry().unwrap();
    for component in &circuit.components {
        component.validate_values().unwrap();
    }
    assert_eq!(auto_analysis(&circuit), AnalysisKind::Transient);

    // Save/reopen round-trip preserves exact topology, parameters, and appearance.
    let reencoded = persistence::encode(&circuit).unwrap();
    let reopened = persistence::decode(&reencoded).unwrap();
    assert_eq!(reopened, circuit);

    // Standalone DC analysis intentionally rejects StepVoltage (inspector stays DC-only).
    let dc_err = solver::solve(&circuit).unwrap_err();
    assert!(dc_err
        .iter()
        .any(|d| d.severity == Severity::Serious && d.location == Some(Location::Component(0))));

    // Both initialization modes succeed cleanly and agree identically (initial_volts = 0 V).
    let dt_1ms = TransientConfig::new(1e-3).unwrap();
    let mut zero_state =
        TransientState::with_initialization(&circuit, TransientInitialization::Zero).unwrap();
    let mut dc_state =
        TransientState::with_initialization(&circuit, TransientInitialization::DcOperatingPoint)
            .unwrap();

    // Appearance changes never alter electrical results.
    let mut plain = circuit.clone();
    for component in &mut plain.components {
        component.appearance = Appearance::default();
    }
    let mut plain_state = TransientState::initial(&plain);

    // tau = L / R = 1 H / 100 Ω = 10 ms; with dt = 1 ms, q = 10 / 11.
    let q = 10.0 / 11.0_f64;
    let mut last_sol = None;
    for step in 1..=100_u32 {
        let s_zero = zero_state.step_backward_euler(&circuit, dt_1ms).unwrap();
        let s_dc = dc_state.step_backward_euler(&circuit, dt_1ms).unwrap();
        let s_plain = plain_state.step_backward_euler(&plain, dt_1ms).unwrap();
        assert!(
            s_zero.diagnostics.is_empty(),
            "step {step}: {:?}",
            s_zero.diagnostics
        );
        assert!(
            s_dc.diagnostics.is_empty(),
            "step {step}: {:?}",
            s_dc.diagnostics
        );
        assert_readings_bit_eq(&s_zero.readings, &s_dc.readings);
        assert_readings_bit_eq(&s_zero.readings, &s_plain.readings);

        let expected_i = 0.1 * (1.0 - q.powi(step as i32));
        let expected_vl = 10.0 * q.powi(step as i32);
        // Component indices: 0=V1, 1=R1, 2=A1, 3=L1, 4=VM1, 5=Ground.
        near(s_zero.readings[3].current.unwrap(), expected_i);
        near(s_zero.readings[3].voltage, expected_vl);
        near(s_zero.readings[2].current.unwrap(), expected_i); // A1 in series
        near(s_zero.readings[4].voltage, expected_vl); // VM1 across L1

        if step == 1 {
            // First sample at 1 ms: 10 / 1100 = 9.090909 mA, 100 / 11 = 9.090909 V.
            assert!((s_zero.readings[3].current.unwrap() - 10.0 / 1100.0).abs() < 1e-12);
            assert!((s_zero.readings[3].voltage - 100.0 / 11.0).abs() < 1e-12);
        }
        last_sol = Some(s_zero);
    }

    // At t = 100 ms (10 * tau): steady-state current ~100 mA, v_L ~0 V, stored energy ~5 mJ.
    let final_sol = last_sol.unwrap();
    let i_final = final_sol.readings[3].current.unwrap();
    let v_final = final_sol.readings[3].voltage;
    let e_final = final_sol.readings[3].inductor_energy.unwrap();
    assert!((i_final - 0.1).abs() < 1e-4, "i_final={i_final}");
    assert!(v_final.abs() < 1e-3, "v_final={v_final}");
    assert!((e_final - 5e-3).abs() < 1e-6, "e_final={e_final}");

    // Finer 0.1 ms timestep at t = 10 ms (1 * tau) moves closer to analytical 0.1 * (1 - e^-1).
    let analytical_tau = 0.1 * (1.0 - (-1.0_f64).exp());
    let coarse_tau = 0.1 * (1.0 - q.powi(10));
    let dt_fine = TransientConfig::new(1e-4).unwrap();
    let mut fine_state = TransientState::initial(&circuit);
    let mut fine_tau = 0.0;
    for _ in 0..100 {
        let s = fine_state.step_backward_euler(&circuit, dt_fine).unwrap();
        fine_tau = s.readings[3].current.unwrap();
    }
    assert!(
        (fine_tau - analytical_tau).abs() < (coarse_tau - analytical_tau).abs() / 5.0,
        "fine={fine_tau}, coarse={coarse_tau}, analytical={analytical_tau}"
    );
}

#[test]
fn saved_rlc_series_example_round_trips_and_demonstrates_underdamped_convergence() {
    use cirtam_core::analysis::{auto_analysis, AnalysisKind};
    use cirtam_core::circuit::Appearance;
    use cirtam_core::persistence;

    let raw = include_str!("../../../examples/rlc-series.crtm");
    let circuit = persistence::decode(raw).unwrap();
    circuit.validate_geometry().unwrap();
    for component in &circuit.components {
        component.validate_values().unwrap();
    }
    assert_eq!(auto_analysis(&circuit), AnalysisKind::Transient);

    // Save/reopen round-trip preserves exact topology, parameters, and appearance.
    let reopened = persistence::decode(&persistence::encode(&circuit).unwrap()).unwrap();
    assert_eq!(reopened, circuit);

    // Standalone DC rejects StepVoltage unchanged.
    let dc_err = solver::solve(&circuit).unwrap_err();
    assert!(dc_err
        .iter()
        .any(|d| d.severity == Severity::Serious && d.location == Some(Location::Component(0))));

    // Both initialization modes succeed cleanly and match (initial_volts = 0 V).
    // Component indices: 0=V1, 1=R1, 2=L1, 3=A1, 4=C1, 5=VM1, 6=Ground.
    let dt_1ms = TransientConfig::new(1e-3).unwrap();
    let mut zero_state =
        TransientState::with_initialization(&circuit, TransientInitialization::Zero).unwrap();
    let mut dc_state =
        TransientState::with_initialization(&circuit, TransientInitialization::DcOperatingPoint)
            .unwrap();

    // Appearance invariance check.
    let mut plain = circuit.clone();
    for component in &mut plain.components {
        component.appearance = Appearance::default();
    }
    let mut plain_state = TransientState::initial(&plain);

    // 1 ms Backward Euler over 200 ms.
    let mut coarse_peak_vc = 0.0_f64;
    let mut coarse_min_i = 0.0_f64;
    let mut final_vc = 0.0_f64;
    let mut final_i = 0.0_f64;
    for step in 1..=200_u32 {
        let s_zero = zero_state.step_backward_euler(&circuit, dt_1ms).unwrap();
        let s_dc = dc_state.step_backward_euler(&circuit, dt_1ms).unwrap();
        let s_plain = plain_state.step_backward_euler(&plain, dt_1ms).unwrap();
        assert!(
            s_zero.diagnostics.is_empty(),
            "step {step}: {:?}",
            s_zero.diagnostics
        );
        assert_readings_bit_eq(&s_zero.readings, &s_dc.readings);
        assert_readings_bit_eq(&s_zero.readings, &s_plain.readings);

        let i_l = s_zero.readings[2].current.unwrap();
        let v_l = s_zero.readings[2].voltage;
        let i_a = s_zero.readings[3].current.unwrap();
        let v_c = s_zero.readings[4].voltage;
        let v_m = s_zero.readings[5].voltage;
        near(i_a, i_l);
        near(v_m, v_c);

        if step == 1 {
            // R + L/h + h/C = 100 + 1000 + 10 = 1110 Ω.
            assert!((i_l - 10.0 / 1110.0).abs() < 1e-12, "i[1]={i_l}");
            assert!((v_c - 10.0 / 111.0).abs() < 1e-12, "v_c[1]={v_c}");
            assert!((v_l - 1000.0 / 111.0).abs() < 1e-12, "v_l[1]={v_l}");
        }
        coarse_peak_vc = coarse_peak_vc.max(v_c);
        coarse_min_i = coarse_min_i.min(i_l);
        final_vc = v_c;
        final_i = i_l;
    }

    // Analytical: omega0 = 100 rad/s, zeta = 0.5, omega_d = 50*sqrt(3) rad/s,
    // analytical capacitor peak = 10 * (1 + exp(-pi / sqrt(3))) ≈ 11.630335 V.
    let analytical_peak_vc = 10.0 * (1.0 + (-std::f64::consts::PI / 3.0_f64.sqrt()).exp());
    assert!((analytical_peak_vc - 11.630335).abs() < 1e-5);

    assert!(
        (coarse_peak_vc - 11.365120).abs() < 1e-5,
        "coarse 1 ms Backward Euler peak mismatch: {coarse_peak_vc}"
    );
    assert!(
        coarse_peak_vc > 10.0 && coarse_peak_vc < analytical_peak_vc,
        "coarse peak should overshoot 10 V while showing Backward Euler damping: {coarse_peak_vc}"
    );
    assert!(
        coarse_min_i < -1e-3,
        "inductor current should reverse during oscillation: min_i={coarse_min_i}"
    );
    assert!((final_vc - 10.0).abs() < 1e-3, "final_vc={final_vc}");
    assert!(final_i.abs() < 1e-4, "final_i={final_i}");
    let final_cap_energy = 0.5 * 100e-6 * final_vc * final_vc;
    assert!(
        (final_cap_energy - 5e-3).abs() < 2e-6,
        "E_C={final_cap_energy}"
    );

    // Finer 0.1 ms timestep over 200 ms reduces artificial numerical damping and moves
    // strictly closer to the analytical underdamped peak (~11.6303 V).
    let dt_fine = TransientConfig::new(1e-4).unwrap();
    let mut fine_state = TransientState::initial(&circuit);
    let mut fine_peak_vc = 0.0_f64;
    let mut fine_min_i = 0.0_f64;
    for _ in 0..2000 {
        let s = fine_state.step_backward_euler(&circuit, dt_fine).unwrap();
        assert!(s.diagnostics.is_empty());
        fine_peak_vc = fine_peak_vc.max(s.readings[4].voltage);
        fine_min_i = fine_min_i.min(s.readings[2].current.unwrap());
    }
    assert!(
        (fine_peak_vc - 11.601099).abs() < 1e-5,
        "fine 0.1 ms Backward Euler peak mismatch: {fine_peak_vc}"
    );
    assert!(
        fine_peak_vc > coarse_peak_vc && fine_peak_vc < analytical_peak_vc,
        "fine peak ({fine_peak_vc}) should be closer to analytical ({analytical_peak_vc}) than coarse ({coarse_peak_vc})"
    );
    assert!(
        (analytical_peak_vc - fine_peak_vc) < (analytical_peak_vc - coarse_peak_vc) / 5.0,
        "fine error={}, coarse error={}",
        analytical_peak_vc - fine_peak_vc,
        analytical_peak_vc - coarse_peak_vc
    );
    assert!(
        fine_min_i < coarse_min_i,
        "fine_min_i={fine_min_i}, coarse_min_i={coarse_min_i}"
    );
}
