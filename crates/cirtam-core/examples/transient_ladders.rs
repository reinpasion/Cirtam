use cirtam_core::circuit::{Circuit, Component, ComponentParams, Kind, Point, Wire};
use cirtam_core::transient::{TransientConfig, TransientState};
use std::hint::black_box;
use std::time::Instant;

const TIMESTEP_SECONDS: f64 = 0.001;
const WARMUP_STEPS: usize = 50;
const MEASURED_STEPS: usize = 1_000;
const TRIALS: usize = 7;

fn ladder(stages: i32) -> Circuit {
    let mut source = Component::new(Kind::StepVoltage, Point(0, 2));
    source.rotation = 1;
    source.params = ComponentParams::StepVoltage {
        initial_volts: 0.0,
        final_volts: 10.0,
        transition_seconds: 0.0,
    };
    let mut ground = Component::new(Kind::Ground, Point(0, 10));
    ground.rotation = 1;
    let mut next_node = 0_u64;
    let mut alloc = || {
        let id = next_node;
        next_node += 1;
        id
    };
    let [src_pos, src_neg] = [alloc(), alloc()];
    let gnd = alloc();
    let mut circuit = Circuit {
        wires: vec![Wire(source.terminal(1), ground.terminal(0))],
        components: vec![source, ground],
        ..Circuit::default()
    };
    circuit
        .connections
        .terminals
        .extend([vec![src_pos, src_neg], vec![gnd]]);
    circuit.connections.wires.push([src_neg, gnd]);

    let mut prev_top = src_pos;
    let mut prev_bot = gnd;
    for stage in 1..=stages {
        let x = 12 * stage;
        let mut resistor = Component::new(Kind::Resistor, Point(x - 6, 0));
        resistor.params = ComponentParams::Resistor {
            ohms: 1_000.0,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        let mut capacitor = Component::new(Kind::Capacitor, Point(x, 2));
        capacitor.rotation = 1;
        capacitor.params = ComponentParams::Capacitor { farads: 10e-6 };

        let [r0, r1, c0, c1, bot] = [alloc(), alloc(), alloc(), alloc(), alloc()];
        circuit.wires.extend([
            Wire(Point(x - 12, 0), resistor.terminal(0)),
            Wire(resistor.terminal(1), capacitor.terminal(0)),
            Wire(capacitor.terminal(1), Point(x, 8)),
            Wire(Point(x - 12, 8), Point(x, 8)),
        ]);
        circuit.components.extend([resistor, capacitor]);
        circuit
            .connections
            .terminals
            .extend([vec![r0, r1], vec![c0, c1]]);
        circuit
            .connections
            .wires
            .extend([[prev_top, r0], [r1, c0], [c1, bot], [prev_bot, bot]]);
        prev_top = c0;
        prev_bot = bot;
    }
    assert_eq!(circuit.components.len(), (2 * stages + 2) as usize);
    assert_eq!(circuit.wires.len(), (4 * stages + 1) as usize);
    assert!(circuit.components.len() <= 512 && circuit.wires.len() <= 2_048);
    circuit
}

fn verify(circuit: &Circuit, config: TransientConfig) {
    circuit.validate().unwrap();
    let mut state = TransientState::initial(circuit);
    let solution = state.step_backward_euler(circuit, config).unwrap();
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );
    assert_eq!(solution.readings.len(), circuit.components.len());
    assert!(solution.readings.iter().all(|reading| {
        reading.voltage.is_finite()
            && reading.current.is_none_or(f64::is_finite)
            && reading.resistor_power.is_none_or(f64::is_finite)
    }));
    assert_eq!(solution.readings[0].voltage, 10.0);
    assert!((0.0..10.0).contains(&solution.readings[3].voltage));
    assert!(solution.readings[3].voltage > 0.0);
}

fn main() {
    let config = TransientConfig::new(TIMESTEP_SECONDS).unwrap();
    let fixtures = [4, 64, 255].map(|stages| (stages, ladder(stages)));
    for (_, circuit) in &fixtures {
        verify(circuit, config);
    }

    for (stages, circuit) in &fixtures {
        let mut trials = [0.0; TRIALS];
        for time_us in &mut trials {
            let mut state = TransientState::initial(circuit);
            for _ in 0..WARMUP_STEPS {
                black_box(state.step_backward_euler(circuit, config).unwrap());
            }
            let start = Instant::now();
            for _ in 0..MEASURED_STEPS {
                black_box(state.step_backward_euler(circuit, config).unwrap());
            }
            *time_us = start.elapsed().as_secs_f64() * 1e6 / MEASURED_STEPS as f64;
        }
        let mut sorted = trials;
        sorted.sort_by(f64::total_cmp);
        println!(
            "{stages} stages, {} components, {} wires: {:.3} us/step median; trials: {trials:.3?}",
            circuit.components.len(),
            circuit.wires.len(),
            sorted[TRIALS / 2],
        );
    }
}
