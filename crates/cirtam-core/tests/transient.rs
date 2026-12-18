use cirtam_core::circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire};
use cirtam_core::diagnostics::{Location, Severity};
use cirtam_core::transient::{TransientConfig, TransientState};

#[test]
fn transient_runs_start_at_zero_with_independent_capacitor_history() {
    let mut circuit = Circuit {
        components: vec![
            Component::new(Kind::Capacitor, Point(0, 0)),
            Component::new(Kind::Resistor, Point(0, 5)),
            Component::new(Kind::Capacitor, Point(0, 10)),
        ],
        ..Circuit::default()
    };
    circuit.connections.terminals = vec![vec![0, 1], vec![2, 3], vec![4, 5]];
    let mut state = TransientState::initial(&circuit);
    assert_eq!(state.time_seconds, 0.0);
    assert_eq!(state.capacitor_voltage(0), Some(0.0));
    assert_eq!(state.capacitor_voltage(1), None);
    assert_eq!(state.capacitor_voltage(2), Some(0.0));
    assert_eq!(state.capacitor_voltage(3), None);

    let other_run = TransientState::initial(&circuit);
    state.commit_capacitor_voltage(2, -2.0).unwrap();
    assert_eq!(state.capacitor_voltage(2), Some(-2.0));
    assert_eq!(state.capacitor_voltage(0), Some(0.0));
    assert_eq!(other_run.capacitor_voltage(2), Some(0.0));
    assert!(state.commit_capacitor_voltage(1, 1.0).is_err());
    assert!(state.commit_capacitor_voltage(2, f64::NAN).is_err());
    assert_eq!(state.capacitor_voltage(2), Some(-2.0));
}

#[test]
fn transient_config_requires_a_positive_finite_timestep() {
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let error = TransientConfig::new(invalid).unwrap_err();
        assert!(error.contains("finite"), "{invalid}: {error}");
    }
    for valid in [f64::MIN_POSITIVE, 1e-9, 0.1, 1e9] {
        assert!(TransientConfig::new(valid).is_ok(), "{valid}");
    }
    assert_eq!(TransientConfig::new(1e-3).unwrap().timestep_seconds(), 1e-3);
}

#[test]
fn backward_euler_terms_use_signed_history_without_changing_it() {
    let mut circuit = Circuit {
        components: vec![Component::new(Kind::Capacitor, Point(0, 0))],
        ..Circuit::default()
    };
    circuit.connections.terminals = vec![vec![0, 1]];
    let mut state = TransientState::initial(&circuit);
    state.commit_capacitor_voltage(0, 2.0).unwrap();
    let config = TransientConfig::new(1e-3).unwrap();
    let terms = state.backward_euler_capacitor(&circuit, config, 0).unwrap();
    assert!((terms.conductance_siemens - 0.01).abs() < 1e-12);
    assert!((terms.history_current_amps + 0.02).abs() < 1e-12);
    let current = terms.conductance_siemens * 3.0 + terms.history_current_amps;
    assert!((current - 0.01).abs() < 1e-12);
    assert_eq!(state.capacitor_voltage(0), Some(2.0));
}

#[test]
fn backward_euler_reports_out_of_range_companion_terms() {
    let mut circuit = Circuit {
        components: vec![Component::new(Kind::Capacitor, Point(0, 0))],
        ..Circuit::default()
    };
    circuit.connections.terminals = vec![vec![0, 1]];
    circuit.components[0].params = ComponentParams::Capacitor { farads: f64::MAX };
    let mut state = TransientState::initial(&circuit);
    state.commit_capacitor_voltage(0, 2.0).unwrap();

    // At 0.5 s the conductance overflows. At 1 s only the history current does.
    for timestep in [0.5, 1.0] {
        let config = TransientConfig::new(timestep).unwrap();
        let error = state
            .backward_euler_capacitor(&circuit, config, 0)
            .unwrap_err();
        assert_eq!(error.severity, Severity::Serious);
        assert_eq!(error.location, Some(Location::Component(0)));
        assert!(error.message.contains("numeric range"));
        assert_eq!(state.capacitor_voltage(0), Some(2.0));
    }
    circuit.components[0].params = ComponentParams::Capacitor {
        farads: f64::MIN_POSITIVE,
    };
    let config = TransientConfig::new(f64::MAX).unwrap();
    let error = state
        .backward_euler_capacitor(&circuit, config, 0)
        .unwrap_err();
    assert_eq!(error.location, Some(Location::Component(0)));
    assert!(error.message.contains("numeric range"));
    assert_eq!(state.capacitor_voltage(0), Some(2.0));
}

#[test]
fn full_step_rejects_out_of_range_capacitor_terms_without_advancing() {
    for timestep in [0.5, 1.0] {
        let mut circuit = series_rc(0.0);
        circuit.components[1].params = ComponentParams::Capacitor { farads: f64::MAX };
        let mut state = TransientState::initial(&circuit);
        state.time_seconds = 3e-3;
        state.commit_capacitor_voltage(1, 2.0).unwrap();
        let before = state.clone();

        // A finite capacitance and finite timestep overflow the conductance at
        // 0.5 s and the signed history current at 1 s.
        let diagnostics = state
            .step_backward_euler(&circuit, TransientConfig::new(timestep).unwrap())
            .unwrap_err();
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == Severity::Serious
                    && diagnostic.location == Some(Location::Component(1))
                    && diagnostic.message.contains("capacitor terms")
                    && diagnostic.message.contains("numeric range")
            }),
            "{diagnostics:?}"
        );
        assert_eq!(state.time_seconds, before.time_seconds);
        assert_eq!(state.capacitor_voltage(1), Some(2.0));
        assert_eq!(state, before);
    }
}

fn series_rc(transition_seconds: f64) -> Circuit {
    let mut source = Component::new(Kind::StepVoltage, Point(0, 0));
    source.params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds,
    };
    let mut capacitor = Component::new(Kind::Capacitor, Point(-8, 0));
    capacitor.params = ComponentParams::Capacitor { farads: 10e-6 };
    let mut resistor = Component::new(Kind::Resistor, Point(-8, 4));
    resistor.rotation = 3;
    resistor.params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let ground = Component::new(Kind::Ground, Point(-2, -2));
    let mut circuit = Circuit {
        components: vec![source, capacitor, resistor, ground],
        wires: vec![
            Wire(Point(-2, 0), Point(-2, 6)),
            Wire(Point(-2, 6), Point(-8, 6)),
            Wire(Point(-8, 2), Point(-10, 2)),
            Wire(Point(-10, 2), Point(-10, 0)),
            Wire(Point(-6, 0), Point(-6, -2)),
            Wire(Point(-6, -2), Point(-4, -2)),
            Wire(Point(-4, -2), Point(2, -2)),
            Wire(Point(2, -2), Point(2, 0)),
        ],
        ..Default::default()
    };
    circuit.connections.terminals = vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]];
    circuit.connections.wires = vec![
        [0, 7],
        [7, 4],
        [5, 8],
        [8, 2],
        [3, 9],
        [9, 6],
        [6, 10],
        [10, 1],
    ];
    circuit
}

#[test]
fn first_rc_step_solves_and_commits_the_capacitor_reading() {
    let circuit = series_rc(0.0);
    let mut state = TransientState::initial(&circuit);
    let dt = TransientConfig::new(1e-3).unwrap();

    let solution = state.step_backward_euler(&circuit, dt).unwrap();
    let capacitor = solution.readings[1];
    let current = capacitor.current.unwrap();
    println!(
        "RC sample at {:.3} ms: {:.9} V, {:+.9} mA into capacitor terminal 1",
        state.time_seconds * 1e3,
        capacitor.voltage,
        current * 1e3
    );
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );
    assert_eq!(state.time_seconds, 1e-3);
    assert_eq!(solution.readings[0].voltage, 10.0);
    assert!((capacitor.voltage - 10.0 / 11.0).abs() < 1e-12);
    assert!((current - 0.1 / 11.0).abs() < 1e-12);
    assert_eq!(state.capacitor_voltage(1), Some(capacitor.voltage));
}

#[test]
fn fixed_decimal_core_steps_reach_the_ramp_endpoint() {
    let circuit = series_rc(1.0);
    let dt = TransientConfig::new(0.1).unwrap();
    let mut state = TransientState::initial(&circuit);
    let mut expected_cap = 0.0;
    for step in 1..=10 {
        let solution = state.step_backward_euler(&circuit, dt).unwrap();
        let expected_source = f64::from(step);
        expected_cap = (expected_cap + 10.0 * expected_source) / 11.0;
        assert!((state.time_seconds - f64::from(step) * 0.1).abs() < 1e-15);
        assert!((solution.readings[0].voltage - expected_source).abs() < 1e-12);
        assert!((solution.readings[1].voltage - expected_cap).abs() < 1e-12);
        if step == 10 {
            assert_eq!(solution.readings[0].voltage, 10.0);
            assert_eq!(state.time_seconds, 1.0);
        }
    }
    // A caller can reposition the public clock without inheriting its old roundoff.
    state.time_seconds = 0.0;
    let restarted = state.step_backward_euler(&circuit, dt).unwrap();
    assert_eq!(state.time_seconds, 0.1);
    assert_eq!(restarted.readings[0].voltage, 1.0);
}

#[test]
fn exact_target_steps_use_the_remaining_duration_and_reset_roundoff() {
    for (timestep, fixed_steps, target, remaining) in [
        (0.3, 3, 1.0, 0.100_000_000_000_000_03),
        (1e-3, 2, 2.5e-3, 0.5e-3),
        (1.0, 0, 0.5, 0.5),
    ] {
        let circuit = series_rc(target);
        let mut state = TransientState::initial(&circuit);
        let config = TransientConfig::new(timestep).unwrap();
        for _ in 0..fixed_steps {
            state.step_backward_euler(&circuit, config).unwrap();
        }
        let previous = state.capacitor_voltage(1).unwrap();
        let mut reference = TransientState::initial(&circuit);
        reference.time_seconds = state.time_seconds;
        reference.commit_capacitor_voltage(1, previous).unwrap();
        let expected = reference
            .step_backward_euler(&circuit, TransientConfig::new(remaining).unwrap())
            .unwrap();

        let solution = state.step_backward_euler_to(&circuit, target).unwrap();
        assert_eq!(state.time_seconds, target);
        assert_eq!(solution.readings[0].voltage, 10.0);
        assert_eq!(solution.readings[1].voltage, expected.readings[1].voltage);
        assert_eq!(solution.readings[1].current, expected.readings[1].current);
        let ratio = remaining / (1000.0 * 10e-6);
        let expected_voltage = (previous + ratio * 10.0) / (1.0 + ratio);
        assert!((solution.readings[1].voltage - expected_voltage).abs() < 1e-12);

        // A fixed step from zero reaches the same clock with zero roundoff.
        let mut reanchored = TransientState::initial(&circuit);
        reanchored
            .step_backward_euler(&circuit, TransientConfig::new(target).unwrap())
            .unwrap();
        reanchored
            .commit_capacitor_voltage(1, solution.readings[1].voltage)
            .unwrap();
        assert_eq!(state, reanchored);
    }
}

#[test]
fn exact_target_ignores_roundoff_after_the_public_clock_is_reset() {
    let circuit = series_rc(0.0);
    let mut state = TransientState::initial(&circuit);
    let config = TransientConfig::new(0.3).unwrap();
    for _ in 0..3 {
        state.step_backward_euler(&circuit, config).unwrap();
    }
    state.time_seconds = 0.0;
    state.commit_capacitor_voltage(1, 0.0).unwrap();
    let mut reference = TransientState::initial(&circuit);
    let expected = reference
        .step_backward_euler(&circuit, TransientConfig::new(1e-3).unwrap())
        .unwrap();
    let solution = state.step_backward_euler_to(&circuit, 1e-3).unwrap();
    assert_eq!(solution.readings[1].voltage, expected.readings[1].voltage);
    assert_eq!(solution.readings[1].current, expected.readings[1].current);
    assert_eq!(state, reference);
}

#[test]
fn exact_target_step_failures_preserve_the_entire_state() {
    let mut circuit = series_rc(0.0);
    let mut state = TransientState::initial(&circuit);
    let config = TransientConfig::new(0.3).unwrap();
    for _ in 0..3 {
        state.step_backward_euler(&circuit, config).unwrap();
    }
    let before = state.clone();
    for target in [0.5, state.time_seconds, f64::NAN, f64::INFINITY] {
        let diagnostics = state.step_backward_euler_to(&circuit, target).unwrap_err();
        assert_eq!(diagnostics[0].severity, Severity::Serious);
        assert!(diagnostics[0].message.contains("next transient time"));
        assert_eq!(state, before);
    }

    circuit.components[2].params = ComponentParams::Resistor {
        ohms: f64::MIN_POSITIVE,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let diagnostics = state.step_backward_euler_to(&circuit, 1.0).unwrap_err();
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert!(diagnostics[0].message.contains("singular"));
    assert_eq!(state, before);

    state.time_seconds = -f64::MAX;
    let before = state.clone();
    let diagnostics = state
        .step_backward_euler_to(&circuit, f64::MAX)
        .unwrap_err();
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert!(diagnostics[0].message.contains("Timestep"));
    assert_eq!(state, before);

    state.time_seconds = 0.0;
    let before = state.clone();
    let diagnostics = state
        .step_backward_euler_to(&series_rc(0.0), f64::from_bits(1))
        .unwrap_err();
    assert_eq!(diagnostics[0].severity, Severity::Serious);
    assert!(diagnostics[0].message.contains("capacitor terms"));
    assert_eq!(state, before);
}

#[test]
fn first_step_samples_the_ramp_at_the_end_of_the_timestep() {
    for (initial, final_volts, expected) in [(0.0, 10.0, 5.0), (-f64::MAX, f64::MAX, 0.0)] {
        let mut circuit = series_rc(2e-3);
        circuit.components[0].params = ComponentParams::StepVoltage {
            initial_volts: initial,
            final_volts,
            transition_seconds: 2e-3,
        };
        let mut state = TransientState::initial(&circuit);
        let solution = state
            .step_backward_euler(&circuit, TransientConfig::new(1e-3).unwrap())
            .unwrap();
        assert_eq!(solution.readings[0].voltage, expected);
    }
}

#[test]
fn one_step_uses_the_current_time_and_saved_capacitor_voltage() {
    let circuit = series_rc(2e-3);
    let mut state = TransientState::initial(&circuit);
    state.time_seconds = 1e-3;
    state.commit_capacitor_voltage(1, 2.0).unwrap();
    let solution = state
        .step_backward_euler(&circuit, TransientConfig::new(1e-3).unwrap())
        .unwrap();

    let capacitor = solution.readings[1];
    assert_eq!(state.time_seconds, 2e-3);
    assert_eq!(solution.readings[0].voltage, 10.0);
    assert!((capacitor.voltage - 30.0 / 11.0).abs() < 1e-12);
    assert!((capacitor.current.unwrap() - 0.08 / 11.0).abs() < 1e-12);
}

#[test]
fn nonfinite_resistor_power_rolls_back_the_entire_step() {
    let mut circuit = series_rc(0.0);
    circuit.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 1e160,
        transition_seconds: 0.0,
    };
    let mut state = TransientState::initial(&circuit);
    state.time_seconds = 3e-3;
    state.commit_capacitor_voltage(1, 2.0).unwrap();
    let before = state.clone();

    let diagnostics = state
        .step_backward_euler(&circuit, TransientConfig::new(1e-3).unwrap())
        .unwrap_err();
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.severity == Severity::Serious
            && diagnostic.location == Some(Location::Component(2))
            && diagnostic.message.contains("calculated readings exceed")
    }));
    assert_eq!(state, before);
}

#[test]
fn resistor_overload_returns_readings_commits_state_and_clears_on_next_step() {
    let mut circuit = series_rc(0.0);
    circuit.components[2].params = ComponentParams::Resistor {
        ohms: 1000.0,
        tolerance_percent: None,
        power_watts: Some(0.075),
        actual_ohms: None,
    };
    let dt = TransientConfig::new(1e-3).unwrap();
    let mut state = TransientState::initial(&circuit);

    let first = state.step_backward_euler(&circuit, dt).unwrap();
    let first_cap = first.readings[1];
    let first_res = first.readings[2];
    let first_power = first_res.resistor_power.unwrap();
    let expected_first_cap = 10.0_f64 / 11.0;
    let expected_first_power = (10.0 - expected_first_cap).powi(2) / 1000.0;
    assert_eq!(state.time_seconds, 1e-3);
    assert_eq!(first.readings[0].voltage, 10.0);
    assert!((first_cap.voltage - expected_first_cap).abs() < 1e-12);
    assert!((first_res.voltage - (10.0 - expected_first_cap)).abs() < 1e-12);
    assert!((first_power - expected_first_power).abs() < 1e-12);
    assert!(first_power > 0.075);
    assert_eq!(state.capacitor_voltage(1), Some(first_cap.voltage));
    assert_eq!(first.diagnostics.len(), 1, "{:?}", first.diagnostics);
    assert_eq!(first.diagnostics[0].severity, Severity::Serious);
    assert_eq!(first.diagnostics[0].location, Some(Location::Component(2)));
    assert!(
        first.diagnostics[0]
            .message
            .contains("Transient dissipation")
            && first.diagnostics[0].message.contains("exceeds")
            && first.diagnostics[0].message.contains("0.075 W"),
        "{}",
        first.diagnostics[0].message
    );

    let second = state.step_backward_euler(&circuit, dt).unwrap();
    let second_cap = second.readings[1];
    let second_res = second.readings[2];
    let second_power = second_res.resistor_power.unwrap();
    let expected_second_cap = (expected_first_cap + 0.1 * 10.0) / 1.1;
    let expected_second_power = (10.0 - expected_second_cap).powi(2) / 1000.0;
    assert!((state.time_seconds - 2e-3).abs() < 1e-12);
    assert_eq!(second.readings[0].voltage, 10.0);
    assert!((second_cap.voltage - expected_second_cap).abs() < 1e-12);
    assert!((second_res.voltage - (10.0 - expected_second_cap)).abs() < 1e-12);
    assert!((second_power - expected_second_power).abs() < 1e-12);
    assert!(second_power < 0.075);
    assert_eq!(state.capacitor_voltage(1), Some(second_cap.voltage));
    assert!(
        second.diagnostics.is_empty(),
        "overload diagnostic should clear once dissipation drops below rating: {:?}",
        second.diagnostics
    );
}

#[test]
fn equation_failure_reports_out_of_range_equations_without_readings_or_state_change() {
    let mut circuit = series_rc(0.0);
    circuit.components[2].params = ComponentParams::Resistor {
        ohms: f64::MIN_POSITIVE,
        tolerance_percent: None,
        power_watts: None,
        actual_ohms: None,
    };
    let dt = TransientConfig::new(1e-3).unwrap();
    let mut state = TransientState::initial(&circuit);
    state.time_seconds = 3e-3;
    state.commit_capacitor_voltage(1, 2.0).unwrap();

    let terms = state.backward_euler_capacitor(&circuit, dt, 1).unwrap();
    assert!(terms.conductance_siemens.is_finite());
    assert!(terms.history_current_amps.is_finite());
    let before = state.clone();

    let diagnostics = match state.step_backward_euler(&circuit, dt) {
        Ok(solution) => panic!(
            "equation failure returned readings: {:?}",
            solution.readings
        ),
        Err(diagnostics) => diagnostics,
    };
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == Severity::Serious
                && diagnostic.location.is_none()
                && diagnostic.message.contains("singular")
                && diagnostic.message.contains("out of range")
        }),
        "{diagnostics:?}"
    );
    assert_eq!(state.time_seconds, before.time_seconds);
    assert_eq!(state.capacitor_voltage(1), Some(2.0));
    assert_eq!(state, before);
}

#[test]
fn invalid_next_time_leaves_the_entire_state_unchanged() {
    let circuit = series_rc(0.0);
    let mut state = TransientState::initial(&circuit);
    state.time_seconds = f64::MAX;
    let before = state.clone();

    for timestep in [1e-3, f64::MAX] {
        let diagnostics = state
            .step_backward_euler(&circuit, TransientConfig::new(timestep).unwrap())
            .unwrap_err();
        assert!(diagnostics[0].message.contains("next transient time"));
        assert_eq!(state, before);
    }
}

#[test]
fn repeated_charging_steps_follow_the_backward_euler_recurrence() {
    let circuit = series_rc(0.0);
    let dt = TransientConfig::new(1e-3).unwrap();
    let rc = 1e3 * 10e-6;
    let q = 1.0 / (1.0 + dt.timestep_seconds() / rc);
    let mut state = TransientState::initial(&circuit);
    let mut last = None;

    for step in 1..=10 {
        let previous = state.capacitor_voltage(1).unwrap();
        let solution = state.step_backward_euler(&circuit, dt).unwrap();
        let capacitor = solution.readings[1];
        let current = capacitor.current.unwrap();
        let expected = 10.0 * (1.0 - q.powi(step));

        assert!((state.time_seconds - step as f64 * dt.timestep_seconds()).abs() < 1e-12);
        assert!(
            (capacitor.voltage - expected).abs() < 1e-12,
            "step {step}: {} V",
            capacitor.voltage
        );
        assert!(
            (current - (capacitor.voltage - previous) / dt.timestep_seconds() * 10e-6).abs()
                < 1e-12
        );
        assert!(current > 0.0);
        assert!(capacitor.voltage > previous);
        assert_eq!(state.capacitor_voltage(1), Some(capacitor.voltage));
        last = Some(capacitor);
    }

    let capacitor = last.unwrap();
    println!(
        "RC charging at 10 ms, dt = 1 ms: {:.9} V, {:+.9} mA",
        capacitor.voltage,
        capacitor.current.unwrap() * 1e3
    );
    assert!((state.time_seconds - 0.01).abs() < 1e-12);
    assert!((capacitor.voltage - 10.0 * (1.0 - q.powi(10))).abs() < 1e-12);
}

#[test]
fn repeated_discharging_steps_follow_the_backward_euler_recurrence() {
    let mut circuit = series_rc(0.0);
    circuit.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    let dt = TransientConfig::new(1e-3).unwrap();
    let rc = 1e3 * 10e-6;
    let q = 1.0 / (1.0 + dt.timestep_seconds() / rc);
    let mut state = TransientState::initial(&circuit);
    state.commit_capacitor_voltage(1, 10.0).unwrap();
    let mut last = None;

    for step in 1..=10 {
        let previous = state.capacitor_voltage(1).unwrap();
        let solution = state.step_backward_euler(&circuit, dt).unwrap();
        let capacitor = solution.readings[1];
        let current = capacitor.current.unwrap();
        let expected = 10.0 * q.powi(step);

        assert!((state.time_seconds - step as f64 * dt.timestep_seconds()).abs() < 1e-12);
        assert!(
            (capacitor.voltage - expected).abs() < 1e-12,
            "step {step}: {} V",
            capacitor.voltage
        );
        assert!(
            (current - (capacitor.voltage - previous) / dt.timestep_seconds() * 10e-6).abs()
                < 1e-12
        );
        assert!(current < 0.0);
        assert!(capacitor.voltage < previous);
        assert_eq!(state.capacitor_voltage(1), Some(capacitor.voltage));
        last = Some(capacitor);
    }

    let capacitor = last.unwrap();
    println!(
        "RC discharging at 10 ms, dt = 1 ms: {:.9} V, {:+.9} mA",
        capacitor.voltage,
        capacitor.current.unwrap() * 1e3
    );
    assert!((state.time_seconds - 0.01).abs() < 1e-12);
    assert!((capacitor.voltage - 10.0 * q.powi(10)).abs() < 1e-12);
}

#[test]
fn finer_steps_move_closer_to_the_continuous_rc_response() {
    let charging = series_rc(0.0);
    let mut discharging = series_rc(0.0);
    discharging.components[0].params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 0.0,
        transition_seconds: 0.0,
    };
    let rc = 1e3 * 10e-6;
    let continuous_charge = 10.0 * (1.0 - (-1.0_f64).exp());
    let continuous_discharge = 10.0 * (-1.0_f64).exp();
    assert!((continuous_charge - 6.321).abs() < 0.001);
    assert!((continuous_discharge - 3.679).abs() < 0.001);

    // Accuracy check for the reference circuit: every timestep samples the
    // same 10 ms instant, so all component readings must agree on it.
    let mut samples = Vec::new();
    for timestep in [10e-3, 1e-3, 0.1e-3] {
        let dt = TransientConfig::new(timestep).unwrap();
        let steps = (0.01 / timestep).round() as i32;
        let q = 1.0 / (1.0 + timestep / rc);
        let mut charge_state = TransientState::initial(&charging);
        let mut discharge_state = TransientState::initial(&discharging);
        discharge_state.commit_capacitor_voltage(1, 10.0).unwrap();
        let mut charge_solution = None;
        let mut discharge_solution = None;

        for _ in 0..steps {
            charge_solution = Some(charge_state.step_backward_euler(&charging, dt).unwrap());
            discharge_solution = Some(
                discharge_state
                    .step_backward_euler(&discharging, dt)
                    .unwrap(),
            );
        }

        let charge_solution = charge_solution.unwrap();
        let discharge_solution = discharge_solution.unwrap();
        assert!(
            charge_solution.diagnostics.is_empty(),
            "{:?}",
            charge_solution.diagnostics
        );
        assert!(
            discharge_solution.diagnostics.is_empty(),
            "{:?}",
            discharge_solution.diagnostics
        );

        let source = charge_solution.readings[0];
        let charge = charge_solution.readings[1];
        let resistor = charge_solution.readings[2];
        let ground = charge_solution.readings[3];
        let discharge = discharge_solution.readings[1];
        assert!((charge_state.time_seconds - 0.01).abs() < 1e-12);
        assert!((discharge_state.time_seconds - 0.01).abs() < 1e-12);
        assert_eq!(source.voltage, 10.0);
        assert_eq!(ground.voltage, 0.0);
        assert_eq!(ground.current, None);
        assert!((charge.voltage - 10.0 * (1.0 - q.powi(steps))).abs() < 1e-12);
        assert!((discharge.voltage - 10.0 * q.powi(steps)).abs() < 1e-12);
        assert!((resistor.voltage - (source.voltage - charge.voltage)).abs() < 1e-12);
        assert!((resistor.current.unwrap() - charge.current.unwrap()).abs() < 1e-12);
        assert!((source.current.unwrap() + charge.current.unwrap()).abs() < 1e-12);
        assert!(
            (resistor.resistor_power.unwrap() - resistor.voltage * resistor.current.unwrap()).abs()
                < 1e-12
        );
        println!(
            "Reference RC accuracy at 10 ms, dt = {:.1} ms: source {:.9} V ({:+.9} mA), \
             capacitor {:.9} V ({:+.9} mA, error {:.9} V), resistor {:.9} V ({:+.9} mA, \
             {:.9} mW), discharge {:.9} V ({:+.9} mA)",
            timestep * 1e3,
            source.voltage,
            source.current.unwrap() * 1e3,
            charge.voltage,
            charge.current.unwrap() * 1e3,
            (charge.voltage - continuous_charge).abs(),
            resistor.voltage,
            resistor.current.unwrap() * 1e3,
            resistor.resistor_power.unwrap() * 1e3,
            discharge.voltage,
            discharge.current.unwrap() * 1e3
        );
        samples.push((charge_solution, discharge_solution));
    }

    let coarse_charge = &samples[0].0.readings[1];
    assert!((coarse_charge.voltage - 5.0).abs() < 1e-12);
    assert!((coarse_charge.current.unwrap() - 5e-3).abs() < 1e-12);

    let charge_errors: Vec<_> = samples
        .iter()
        .map(|(charge, _)| (charge.readings[1].voltage - continuous_charge).abs())
        .collect();
    let discharge_errors: Vec<_> = samples
        .iter()
        .map(|(_, discharge)| (discharge.readings[1].voltage - continuous_discharge).abs())
        .collect();
    assert!(
        charge_errors[0] > charge_errors[1] && charge_errors[1] > charge_errors[2],
        "{charge_errors:?}"
    );
    assert!(
        discharge_errors[0] > discharge_errors[1] && discharge_errors[1] > discharge_errors[2],
        "{discharge_errors:?}"
    );
    assert!(charge_errors[2] < 0.02);
    assert!(discharge_errors[2] < 0.02);
}

#[test]
fn saved_rc_example_round_trips_and_matches_first_millisecond_reference() {
    let raw = include_str!("../../../examples/rc-charge.crtm");
    let (version, circuit) = cirtam_core::persistence::decode_with_version(raw).unwrap();
    assert_eq!(version, 3);
    circuit.validate().unwrap();

    let encoded = cirtam_core::persistence::encode(&circuit).unwrap();
    let (reopened_version, reopened) =
        cirtam_core::persistence::decode_with_version(&encoded).unwrap();
    assert_eq!(reopened_version, 3);
    assert_eq!(reopened, circuit);

    let mut state = TransientState::initial(&circuit);
    let config = TransientConfig::new(1e-3).unwrap();
    let solution = state.step_backward_euler(&circuit, config).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );

    let source = &solution.readings[0];
    let resistor = &solution.readings[1];
    let capacitor = &solution.readings[2];
    let ground = &solution.readings[3];
    let expected_cap_voltage = 10.0 / 11.0;
    let expected_current = 10.0 / 1100.0;

    assert!((capacitor.voltage - expected_cap_voltage).abs() < 1e-12);
    assert!((capacitor.current.unwrap() - expected_current).abs() < 1e-12);
    assert!((resistor.current.unwrap() - expected_current).abs() < 1e-12);
    assert!((source.current.unwrap() + expected_current).abs() < 1e-12);
    assert_eq!(ground.voltage, 0.0);
    assert_eq!(ground.current, None);
}
