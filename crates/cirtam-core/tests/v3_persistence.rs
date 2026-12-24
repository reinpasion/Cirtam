use cirtam_core::{
    circuit::{Circuit, Component, ComponentParams, Kind, Point},
    persistence,
};
use serde_json::{json, Value};

#[test]
fn v3_round_trips_all_nine_component_kinds_with_exact_omission_and_float_bits() {
    let mut circuit = Circuit::default();
    let specs: [(ComponentParams, &str); 9] = [
        (
            ComponentParams::Resistor {
                ohms: 0.1 + 0.2,
                tolerance_percent: Some(5.0),
                power_watts: Some(0.25),
                actual_ohms: Some((0.1 + 0.2) * 1.01),
            },
            "R1",
        ),
        (
            ComponentParams::Capacitor {
                farads: f64::from_bits(1),
            },
            "C1",
        ),
        (
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: Some(2.0),
                rated_amperes: Some(0.5),
            },
            "L1",
        ),
        (ComponentParams::Voltage { volts: -1e307 }, "V1"),
        (
            ComponentParams::StepVoltage {
                initial_volts: -0.5,
                final_volts: 12.5,
                transition_seconds: 1e-12,
            },
            "S1",
        ),
        (
            ComponentParams::Current {
                amperes: f64::MIN_POSITIVE,
            },
            "I1",
        ),
        (ComponentParams::Ground {}, ""),
        (ComponentParams::Voltmeter {}, "VM1"),
        (ComponentParams::Ammeter {}, "A1"),
    ];

    let mut next_node = 0_u64;
    for (i, (params, label)) in specs.into_iter().enumerate() {
        let mut component = Component::new(params.kind(), Point(i as i32 * 10, 0));
        component.rotation = (i % 4) as u8;
        component.label = label.into();
        component.params = params;
        let terminals: Vec<_> = (0..component.terminals().count())
            .map(|_| {
                let id = next_node;
                next_node += 1;
                id
            })
            .collect();
        circuit.components.push(component);
        circuit.connections.terminals.push(terminals);
    }

    let encoded = persistence::encode(&circuit).unwrap();
    let doc: Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(doc["format"], "cirtam");
    assert_eq!(doc["version"], 3);
    let components = doc["circuit"]["components"].as_array().unwrap();
    assert!(components[6].get("label").is_none());
    assert_eq!(components[6]["params"], json!({"kind": "Ground"}));
    assert_eq!(components[7]["params"], json!({"kind": "Voltmeter"}));
    assert_eq!(components[8]["params"], json!({"kind": "Ammeter"}));

    // Verify optional resistor fields are omitted when absent.
    let mut plain_resistor = Circuit::default();
    plain_resistor
        .components
        .push(Component::new(Kind::Resistor, Point(0, 0)));
    plain_resistor.connections.terminals.push(vec![0, 1]);
    let plain_doc: Value =
        serde_json::from_str(&persistence::encode(&plain_resistor).unwrap()).unwrap();
    let r_params = plain_doc["circuit"]["components"][0]["params"]
        .as_object()
        .unwrap();
    assert!(!r_params.contains_key("tolerance_percent"));
    assert!(!r_params.contains_key("power_watts"));
    assert!(!r_params.contains_key("actual_ohms"));

    let (version, reopened) = persistence::decode_with_version(&encoded).unwrap();
    assert_eq!(version, persistence::FORMAT_VERSION);
    assert_eq!(reopened, circuit);
    assert_eq!(reopened.components[6].label, "");

    // Unordered keys inside ComponentParams decode identically.
    let unordered = r#"{
        "format": "cirtam",
        "version": 3,
        "circuit": {
            "connections": { "terminals": [[0, 1]], "wires": [] },
            "components": [{
                "params": { "ohms": 1000, "kind": "Resistor" },
                "label": "R1",
                "rotation": 0,
                "at": [0, 0]
            }],
            "wires": []
        }
    }"#;
    let decoded_unordered = persistence::decode(unordered).unwrap();
    let mut expected_resistor = Component::new(Kind::Resistor, Point(0, 0));
    expected_resistor.label = "R1".into();
    assert_eq!(decoded_unordered.components, vec![expected_resistor]);

    // Preserve signed -0.0 and f64::MAX bit patterns across JSON round-trip.
    let mut boundary_bits = Circuit::default();
    boundary_bits.components.push(Component {
        appearance: Default::default(),
        at: Point(0, 0),
        rotation: 0,
        label: String::new(),
        params: ComponentParams::StepVoltage {
            initial_volts: -0.0_f64,
            final_volts: f64::MAX,
            transition_seconds: 0.0_f64,
        },
    });
    boundary_bits.connections.terminals.push(vec![0, 1]);
    let reopened_bits = persistence::decode(&persistence::encode(&boundary_bits).unwrap()).unwrap();
    assert_eq!(
        match reopened_bits.components[0].params {
            ComponentParams::StepVoltage {
                initial_volts,
                final_volts,
                transition_seconds,
            } => (
                initial_volts.to_bits(),
                final_volts.to_bits(),
                transition_seconds.to_bits(),
            ),
            _ => panic!("expected step voltage"),
        },
        ((-0.0_f64).to_bits(), f64::MAX.to_bits(), 0.0_f64.to_bits(),)
    );
    for (before, after) in circuit.components.iter().zip(&reopened.components) {
        match (before.params, after.params) {
            (
                ComponentParams::Resistor {
                    ohms: o1,
                    tolerance_percent: t1,
                    power_watts: p1,
                    actual_ohms: a1,
                },
                ComponentParams::Resistor {
                    ohms: o2,
                    tolerance_percent: t2,
                    power_watts: p2,
                    actual_ohms: a2,
                },
            ) => {
                assert_eq!(o1.to_bits(), o2.to_bits());
                assert_eq!(t1.map(f64::to_bits), t2.map(f64::to_bits));
                assert_eq!(p1.map(f64::to_bits), p2.map(f64::to_bits));
                assert_eq!(a1.map(f64::to_bits), a2.map(f64::to_bits));
            }
            (
                ComponentParams::Capacitor { farads: f1 },
                ComponentParams::Capacitor { farads: f2 },
            ) => {
                assert_eq!(f1.to_bits(), f2.to_bits());
            }
            (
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
            ) => {
                assert_eq!(h1.to_bits(), h2.to_bits());
                assert_eq!(w1.map(f64::to_bits), w2.map(f64::to_bits));
                assert_eq!(r1.map(f64::to_bits), r2.map(f64::to_bits));
            }
            (ComponentParams::Voltage { volts: v1 }, ComponentParams::Voltage { volts: v2 }) => {
                assert_eq!(v1.to_bits(), v2.to_bits());
            }
            (
                ComponentParams::StepVoltage {
                    initial_volts: i1,
                    final_volts: f1,
                    transition_seconds: t1,
                },
                ComponentParams::StepVoltage {
                    initial_volts: i2,
                    final_volts: f2,
                    transition_seconds: t2,
                },
            ) => {
                assert_eq!(i1.to_bits(), i2.to_bits());
                assert_eq!(f1.to_bits(), f2.to_bits());
                assert_eq!(t1.to_bits(), t2.to_bits());
            }
            (
                ComponentParams::Current { amperes: a1 },
                ComponentParams::Current { amperes: a2 },
            ) => {
                assert_eq!(a1.to_bits(), a2.to_bits());
            }
            (p1, p2) => assert_eq!(p1, p2),
        }
    }
}

#[test]
fn v3_rejects_non_object_roots_and_invalid_version_types() {
    for raw in [
        "[]",
        "null",
        "123",
        r#"{"format":"cirtam","version":"3","circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3.0,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        r#"{"format":"cirtam","circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        r#"{"version":3,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
    ] {
        assert!(persistence::decode(raw).is_err(), "{raw}");
    }
}

#[test]
fn v3_rejects_unknown_fields_at_every_nesting_level() {
    let base = r#"{
        "format": "cirtam",
        "version": 3,
        "circuit": {
            "connections": { "terminals": [[0]], "wires": [] },
            "components": [{ "at": [0, 0], "rotation": 0, "params": { "kind": "Ground" } }],
            "wires": []
        }
    }"#;
    assert!(persistence::decode(base).is_ok());

    for invalid in [
        // Document level
        r#"{"format":"cirtam","version":3,"extra":1,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        // Circuit level
        r#"{"format":"cirtam","version":3,"circuit":{"extra":1,"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        // Connections level
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"extra":1,"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        // Component level
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0]],"wires":[]},"components":[{"extra":1,"at":[0,0],"rotation":0,"params":{"kind":"Ground"}}],"wires":[]}}"#,
        // Parameterless variants must strictly reject unexpected fields
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Ground","extra":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Voltmeter","ohms":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Ammeter","volts":5}}],"wires":[]}}"#,
        // Parameterized variants reject wrong-variant fields
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor","ohms":10,"farads":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Capacitor","farads":1e-5,"value":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Inductor","henries":0.01,"ohms":2}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Voltage","volts":5,"amperes":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Current","amperes":1,"volts":1}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"StepVoltage","initial_volts":0,"final_volts":10,"transition_seconds":0,"step":{}}}],"wires":[]}}"#,
        // Unsupported kind
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Transformer","turns_ratio":2}}],"wires":[]}}"#,
    ] {
        assert!(
            persistence::decode(invalid).is_err(),
            "should reject: {invalid}"
        );
    }
}

#[test]
fn v3_rejects_duplicate_json_keys_and_missing_required_parameters() {
    for invalid in [
        // Top-level duplicate keys
        r#"{"format":"cirtam","format":"cirtam","version":3,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"version":3,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]},"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[]}}"#,
        // Circuit & Connections duplicate keys
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[],"wires":[]},"components":[],"wires":[],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[],"wires":[],"bends":[],"bends":[]},"components":[],"wires":[]}}"#,
        // Component duplicate key
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"label":"G1","label":"G2","params":{"kind":"Ground"}}],"wires":[]}}"#,
        // Duplicate payload key and duplicate tag key in ComponentParams
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor","ohms":100,"ohms":200}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor","kind":"Resistor","ohms":100}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor","kind":"Capacitor","ohms":100}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Ground","kind":"Ground"}}],"wires":[]}}"#,
        // Missing required parameters on each parameterized variant
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Resistor"}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Capacitor"}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Inductor"}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Inductor","winding_ohms":2}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Voltage"}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"Current"}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"StepVoltage","final_volts":10,"transition_seconds":0}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"StepVoltage","initial_volts":0,"transition_seconds":0}}],"wires":[]}}"#,
        r#"{"format":"cirtam","version":3,"circuit":{"connections":{"terminals":[[0,1]],"wires":[]},"components":[{"at":[0,0],"rotation":0,"params":{"kind":"StepVoltage","initial_volts":0,"final_volts":10}}],"wires":[]}}"#,
    ] {
        assert!(
            persistence::decode(invalid).is_err(),
            "should reject: {invalid}"
        );
    }
}
