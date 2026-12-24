use cirtam_core::{
    analysis::{auto_analysis, AnalysisKind, AnalysisPreference},
    circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire},
    diagnostics::{Location, Severity},
    persistence,
    solver::{self, Reading},
    topology::Connections,
    transient::{TransientConfig, TransientState},
};

const DIVIDER: &str = include_str!("../../../examples/divider.crtm");
const CURRENT_LOAD: &str = include_str!("../../../examples/current-load.crtm");
const RC_CHARGE: &str = include_str!("../../../examples/rc-charge.crtm");

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}

/// Reference RC circuit: 10 V DC source -> 1 kOhm resistor -> 10 uF capacitor -> Ground.
fn dc_rc_reference() -> Circuit {
    let mut circuit = persistence::decode(RC_CHARGE).unwrap();
    circuit.components[0].params = ComponentParams::Voltage { volts: 10.0 };
    circuit
}

/// 10 V DC source across 1 kOhm resistor in parallel with 10 uF capacitor, grounded.
fn parallel_rc_dc() -> Circuit {
    let mut source = Component::new(Kind::Voltage, Point(-6, 0));
    source.rotation = 1;
    source.params = ComponentParams::Voltage { volts: 10.0 };
    let mut resistor = Component::new(Kind::Resistor, Point(0, 0));
    resistor.rotation = 1;
    resistor.params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let mut capacitor = Component::new(Kind::Capacitor, Point(6, 0));
    capacitor.rotation = 1;
    capacitor.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
            wires: vec![[0, 2], [2, 4], [1, 3], [3, 5], [3, 6]],
            ..Default::default()
        },
        components: vec![source, resistor, capacitor, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(0, -2)),
            Wire(Point(0, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 2)),
            Wire(Point(0, 2), Point(6, 2)),
            Wire(Point(0, 2), Point(0, 4)),
        ],
    }
}

/// Two grounded DC voltage sources (10 V and 4 V) with a capacitor bridged between their + terminals.
fn capacitor_between_independent_nodes() -> Circuit {
    let mut v1 = Component::new(Kind::Voltage, Point(-6, 0));
    v1.rotation = 1;
    v1.params = ComponentParams::Voltage { volts: 10.0 };
    let mut v2 = Component::new(Kind::Voltage, Point(6, 0));
    v2.rotation = 1;
    v2.params = ComponentParams::Voltage { volts: 4.0 };
    let mut cap = Component::new(Kind::Capacitor, Point(0, -2));
    cap.rotation = 0;
    cap.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
            wires: vec![[0, 4], [5, 2], [1, 6], [6, 3]],
            ..Default::default()
        },
        components: vec![v1, v2, cap, ground],
        wires: vec![
            Wire(Point(-6, -2), Point(-2, -2)),
            Wire(Point(2, -2), Point(6, -2)),
            Wire(Point(-6, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(6, 2)),
        ],
    }
}

/// 10 V DC source -> C1 -> internal node -> C2 -> Ground (floating internal node in DC).
fn series_capacitors_floating_midpoint() -> Circuit {
    let mut source = Component::new(Kind::Voltage, Point(-6, 0));
    source.rotation = 1;
    source.params = ComponentParams::Voltage { volts: 10.0 };
    let mut c1 = Component::new(Kind::Capacitor, Point(0, -2));
    c1.rotation = 0;
    c1.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut c2 = Component::new(Kind::Capacitor, Point(6, 0));
    c2.rotation = 1;
    c2.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    Circuit {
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
    }
}

#[test]
fn analysis_preference_defaults_to_auto_and_resolves_centralized_policy() {
    assert_eq!(AnalysisPreference::default(), AnalysisPreference::Auto);

    let empty = Circuit::default();
    let divider = persistence::decode(DIVIDER).unwrap();
    let current_load = persistence::decode(CURRENT_LOAD).unwrap();
    let rc_dc = dc_rc_reference();
    let rc_step = persistence::decode(RC_CHARGE).unwrap();

    let mut step_only = divider.clone();
    step_only.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 5.0,
        transition_seconds: 0.0,
    };

    for dc_circuit in [&empty, &divider, &current_load] {
        assert_eq!(auto_analysis(dc_circuit), AnalysisKind::DcOperatingPoint);
        assert_eq!(
            AnalysisPreference::Auto.resolve(dc_circuit),
            AnalysisKind::DcOperatingPoint
        );
        assert_eq!(
            AnalysisPreference::DcOperatingPoint.resolve(dc_circuit),
            AnalysisKind::DcOperatingPoint
        );
        assert_eq!(
            AnalysisPreference::Transient.resolve(dc_circuit),
            AnalysisKind::Transient
        );
    }

    for transient_circuit in [&rc_dc, &rc_step, &step_only] {
        assert_eq!(auto_analysis(transient_circuit), AnalysisKind::Transient);
        assert_eq!(
            AnalysisPreference::Auto.resolve(transient_circuit),
            AnalysisKind::Transient
        );
        assert_eq!(
            AnalysisPreference::DcOperatingPoint.resolve(transient_circuit),
            AnalysisKind::DcOperatingPoint
        );
        assert_eq!(
            AnalysisPreference::Transient.resolve(transient_circuit),
            AnalysisKind::Transient
        );
    }
}

#[test]
fn auto_analysis_updates_when_transient_components_are_added_and_removed() {
    let mut circuit = persistence::decode(DIVIDER).unwrap();
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );

    // Adding a capacitor switches Auto to Transient while manual DC stays DC.
    circuit
        .components
        .push(Component::new(Kind::Capacitor, Point(20, 0)));
    circuit.connections.terminals.push(vec![50, 51]);
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::Transient
    );
    assert_eq!(
        AnalysisPreference::DcOperatingPoint.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );

    // Removing the capacitor switches Auto back to DC Operating Point.
    circuit.components.pop();
    circuit.connections.terminals.pop();
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );

    // Adding a StepVoltage switches Auto to Transient; removing restores DC.
    circuit
        .components
        .push(Component::new(Kind::StepVoltage, Point(20, 4)));
    circuit.connections.terminals.push(vec![52, 53]);
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::Transient
    );
    circuit.components.pop();
    circuit.connections.terminals.pop();
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );

    // Adding an Inductor switches Auto to Transient while manual DC stays DC; removing restores DC.
    circuit
        .components
        .push(Component::new(Kind::Inductor, Point(20, 8)));
    circuit.connections.terminals.push(vec![54, 55]);
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::Transient
    );
    assert_eq!(
        AnalysisPreference::DcOperatingPoint.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );
    circuit.components.pop();
    circuit.connections.terminals.pop();
    assert_eq!(
        AnalysisPreference::Auto.resolve(&circuit),
        AnalysisKind::DcOperatingPoint
    );
}

#[test]
fn reference_rc_circuit_solves_as_ideal_open_circuit_at_dc() {
    let circuit = dc_rc_reference();
    let solution = solver::solve(&circuit).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    let source = solution.readings[0];
    let resistor = solution.readings[1];
    let capacitor = solution.readings[2];
    let ground = solution.readings[3];

    near(source.voltage, 10.0);
    near(source.current.unwrap(), 0.0);
    near(source.power().unwrap(), 0.0);

    near(resistor.voltage, 0.0);
    near(resistor.current.unwrap(), 0.0);
    near(resistor.resistor_power.unwrap(), 0.0);
    near(resistor.power().unwrap(), 0.0);

    near(capacitor.voltage, 10.0);
    assert_eq!(capacitor.current, Some(0.0));
    assert_eq!(capacitor.resistor_power, None);
    let cap_power = capacitor.power().unwrap();
    assert_eq!(cap_power, 0.0);
    assert!(!cap_power.is_sign_negative());

    near(ground.voltage, 0.0);
    assert_eq!(ground.current, None);
    assert_eq!(ground.power(), None);
}

#[test]
fn parallel_rc_dc_preserves_resistor_current_tolerance_and_overload() {
    let mut circuit = parallel_rc_dc();
    let solution = solver::solve(&circuit).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    let source = solution.readings[0];
    let resistor = solution.readings[1];
    let capacitor = solution.readings[2];

    near(source.voltage, 10.0);
    near(source.current.unwrap(), -0.01);
    near(source.power().unwrap(), -0.1);

    near(resistor.voltage, 10.0);
    near(resistor.current.unwrap(), 0.01);
    near(resistor.resistor_power.unwrap(), 0.1);
    near(resistor.power().unwrap(), 0.1);

    near(capacitor.voltage, 10.0);
    assert_eq!(capacitor.current, Some(0.0));
    assert_eq!(capacitor.power(), Some(0.0));

    // Sampled resistance and power rating diagnostics continue to work with capacitors present.
    circuit.components[1].params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: Some(5.0),
        power_watts: Some(0.05),
        actual_ohms: Some(1025.0),
    };
    let overloaded = solver::solve(&circuit).unwrap();
    near(overloaded.readings[1].current.unwrap(), 10.0 / 1025.0);
    near(overloaded.readings[2].voltage, 10.0);
    assert_eq!(overloaded.readings[2].current, Some(0.0));
    assert!(overloaded.diagnostics.iter().any(|d| {
        d.severity == Severity::Serious
            && d.location == Some(Location::Component(1))
            && d.message.contains("DC dissipation")
            && d.message.contains("exceeds")
    }));
}

#[test]
fn capacitor_between_two_independent_nodes_and_reversed_orientation_at_dc() {
    let mut circuit = capacitor_between_independent_nodes();
    let solution = solver::solve(&circuit).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    // Terminal 1 at 10 V, terminal 2 at 4 V -> V_C = +6 V, I_C = 0 A, P_C = 0 W.
    let cap = solution.readings[2];
    near(cap.voltage, 6.0);
    assert_eq!(cap.current, Some(0.0));
    assert_eq!(cap.power(), Some(0.0));
    near(solution.readings[0].current.unwrap(), 0.0);
    near(solution.readings[1].current.unwrap(), 0.0);

    // Reverse capacitor orientation by swapping which node each terminal connects to.
    circuit.connections.wires[0] = [0, 5];
    circuit.connections.wires[1] = [4, 2];
    circuit.wires[0] = Wire(Point(-6, -2), Point(2, -2));
    circuit.wires[1] = Wire(Point(-2, -2), Point(6, -2));
    let reversed = solver::solve(&circuit).unwrap();
    let rev_cap = reversed.readings[2];
    near(rev_cap.voltage, -6.0);
    assert_eq!(rev_cap.current, Some(0.0));
    let rev_power = rev_cap.power().unwrap();
    assert_eq!(rev_power, 0.0);
    assert!(
        !rev_power.is_sign_negative(),
        "capacitor DC power must not be -0.0 W"
    );
}

#[test]
fn floating_capacitor_nodes_and_series_capacitors_report_dc_diagnostics() {
    // Open capacitor terminal 2 (disconnected from ground, keeping valid bend topology).
    let mut open_terminal = dc_rc_reference();
    open_terminal.connections.wires.pop();
    open_terminal.wires.pop();
    open_terminal.connections.bends.remove(&7);
    let diagnostics = solver::solve(&open_terminal).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("Terminal 2 is floating")
                && d.message.contains("DC path to ground")
        }),
        "{diagnostics:?}"
    );

    // Two capacitors in series leave the internal midpoint floating at DC.
    let series_caps = series_capacitors_floating_midpoint();
    let diagnostics = solver::solve(&series_caps).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(1))
                && d.message.contains("Terminal 2 is floating")
        }),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(2))
                && d.message.contains("Terminal 1 is floating")
        }),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Wire(1))
                && d.message.contains("floating net with no DC path to ground")
        }),
        "{diagnostics:?}"
    );

    // Current source feeding only a capacitor cannot establish a DC operating point.
    let mut current_into_cap = persistence::decode(CURRENT_LOAD).unwrap();
    current_into_cap.components[1].params = ComponentParams::Capacitor { farads: 10e-6 };
    let diagnostics = solver::solve(&current_into_cap).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(1))
                && d.message.contains("floating")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn dc_solve_validates_capacitance_even_for_open_circuit_model() {
    for (farads, expected) in [
        (0.0, "Capacitance must be greater than zero"),
        (-1e-6, "Capacitance must be greater than zero"),
        (f64::NAN, "Enter a finite value"),
        (f64::INFINITY, "Enter a finite value"),
    ] {
        let mut circuit = dc_rc_reference();
        circuit.components[2].params = ComponentParams::Capacitor { farads };
        let diagnostics = solver::solve(&circuit).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| {
                d.severity == Severity::Serious
                    && d.location == Some(Location::Component(2))
                    && d.message.contains(expected)
            }),
            "{farads}: {diagnostics:?}"
        );
    }
}

#[test]
fn dc_solve_rejects_step_voltage_including_constant_and_multiple_sources() {
    // Reject even when initial_volts == final_volts (no silent substitution).
    let mut constant_step = persistence::decode(DIVIDER).unwrap();
    constant_step.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 10.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    };
    let diagnostics = solver::solve(&constant_step).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert_eq!(diagnostics[0].location, Some(Location::Component(0)));
    assert!(diagnostics[0].message.contains("Auto or Transient"));
    assert!(diagnostics[0].message.contains("DC voltage source"));
    assert!(solver::unsupported_component(&constant_step).is_some());

    // Multiple StepVoltage sources each receive a serious diagnostic.
    let mut two_steps = capacitor_between_independent_nodes();
    two_steps.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    };
    two_steps.components[1].params = ComponentParams::StepVoltage {
        initial_volts: 4.0,
        final_volts: 4.0,
        transition_seconds: 1e-3,
    };
    let diagnostics = solver::solve(&two_steps).unwrap_err();
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics[0].location, Some(Location::Component(0)));
    assert_eq!(diagnostics[1].location, Some(Location::Component(1)));

    // Capacitors alone are no longer reported by unsupported_component.
    assert!(solver::unsupported_component(&dc_rc_reference()).is_none());
}

#[test]
fn manual_transient_runs_purely_resistive_dc_circuits_with_constant_readings() {
    for raw in [DIVIDER, CURRENT_LOAD] {
        let circuit = persistence::decode(raw).unwrap();
        assert_eq!(
            AnalysisPreference::Transient.resolve(&circuit),
            AnalysisKind::Transient
        );
        let dc = solver::solve(&circuit).unwrap();
        let dt = TransientConfig::new(1e-3).unwrap();
        let mut state = TransientState::initial(&circuit);

        for step in 1..=5 {
            let transient = state.step_backward_euler(&circuit, dt).unwrap();
            assert!(transient.diagnostics.is_empty());
            near(state.time_seconds, f64::from(step) * 1e-3);
            assert_eq!(transient.readings.len(), dc.readings.len());
            for (t_reading, dc_reading) in transient.readings.iter().zip(&dc.readings) {
                near(t_reading.voltage, dc_reading.voltage);
                match (t_reading.current, dc_reading.current) {
                    (Some(ti), Some(di)) => near(ti, di),
                    (None, None) => {}
                    other => panic!("mismatched current presence: {other:?}"),
                }
                match (t_reading.power(), dc_reading.power()) {
                    (Some(tp), Some(dp)) => near(tp, dp),
                    (None, None) => {}
                    other => panic!("mismatched power presence: {other:?}"),
                }
            }
        }
    }
}

#[test]
fn reading_power_normalizes_negative_zero_and_handles_ground_and_overflow() {
    let reversed_cap = Reading {
        voltage: -10.0,
        current: Some(0.0),
        resistor_power: None,
        inductor_energy: None,
        inductor_winding_power: None,
    };
    let zero_power = reversed_cap.power().unwrap();
    assert_eq!(zero_power, 0.0);
    assert!(!zero_power.is_sign_negative());

    let delivered = Reading {
        voltage: 10.0,
        current: Some(-0.005),
        resistor_power: None,
        inductor_energy: None,
        inductor_winding_power: None,
    };
    near(delivered.power().unwrap(), -0.05);

    let ground = Reading {
        voltage: 0.0,
        current: None,
        resistor_power: None,
        inductor_energy: None,
        inductor_winding_power: None,
    };
    assert_eq!(ground.power(), None);

    let overflow = Reading {
        voltage: 1e200,
        current: Some(1e200),
        resistor_power: None,
        inductor_energy: None,
        inductor_winding_power: None,
    };
    assert!(overflow.power().unwrap().is_infinite());
}

#[test]
fn dc_solve_normalizes_negative_zero_current_on_reversed_source_and_capacitor() {
    // Reversed voltage source (terminal 1 at Ground, terminal 2 at Node 1) across an
    // open-circuit capacitor yields 0 / -1 = -0.0 during elimination unless normalized.
    let mut source = Component::new(Kind::Voltage, Point(-4, 0));
    source.rotation = 3; // terminal 1 at bottom (0, +2), terminal 2 at top (0, -2)
    source.params = ComponentParams::Voltage { volts: 10.0 };
    let mut cap = Component::new(Kind::Capacitor, Point(4, 0));
    cap.rotation = 1;
    cap.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut ground = Component::new(Kind::Ground, Point(0, 6));
    ground.rotation = 1;

    let circuit = Circuit {
        connections: Connections {
            terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
            wires: vec![[1, 2], [0, 4], [4, 3]],
            ..Default::default()
        },
        components: vec![source, cap, ground],
        wires: vec![
            Wire(Point(-4, -2), Point(4, -2)),
            Wire(Point(-4, 2), Point(0, 4)),
            Wire(Point(0, 4), Point(4, 2)),
        ],
    };

    let solution = solver::solve(&circuit).unwrap();
    assert!(solution.diagnostics.is_empty());
    let src_current = solution.readings[0].current.unwrap();
    assert_eq!(src_current, 0.0);
    assert!(
        !src_current.is_sign_negative(),
        "zero branch current must not be -0.0 A"
    );
    near(solution.readings[1].voltage, -10.0);
    assert_eq!(solution.readings[1].current, Some(0.0));
    assert!(!solution.readings[1].power().unwrap().is_sign_negative());
}
