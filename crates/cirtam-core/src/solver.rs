use crate::circuit::{Circuit, ComponentParams, Kind};
use crate::diagnostics::{Diagnostic, Location, Severity};
use crate::transient::{TransientConfig, TransientState};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub voltage: f64,
    pub current: Option<f64>,
    pub resistor_power: Option<f64>,
}

impl Reading {
    /// Signed electrical power in watts (`voltage * current`), positive when
    /// absorbed and negative when delivered. Returns `None` when current is
    /// undefined (Ground). Normalizes IEEE-754 `-0.0` to `0.0`.
    pub fn power(self) -> Option<f64> {
        let power = self
            .resistor_power
            .or_else(|| self.current.map(|current| self.voltage * current))?;
        Some(if power == 0.0 { 0.0 } else { power })
    }
}

#[derive(Debug)]
pub struct Solution {
    pub readings: Vec<Reading>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Default)]
pub struct ElectricalNet {
    /// Zero-based (component, terminal) indices.
    pub terminals: Vec<(usize, usize)>,
    pub wires: Vec<usize>,
}

/// List the nets used by DC analysis, including isolated terminals and wire-only nets.
pub fn electrical_nets(circuit: &Circuit) -> Result<Vec<ElectricalNet>, String> {
    circuit.validate_geometry()?;
    let (mut sets, terminals, wires, reference) = electrical_nodes(circuit);
    join_ground(circuit, &mut sets, &terminals, reference);
    let mut nets = BTreeMap::<_, ElectricalNet>::new();
    for (component, ids) in terminals.iter().enumerate() {
        for (terminal, &id) in ids.iter().enumerate() {
            nets.entry(sets.root(id))
                .or_default()
                .terminals
                .push((component, terminal));
        }
    }
    for (wire, [start, _]) in wires.into_iter().enumerate() {
        nets.entry(sets.root(start)).or_default().wires.push(wire);
    }
    Ok(nets.into_values().collect())
}

struct Sets(Vec<usize>);

impl Sets {
    fn new(size: usize) -> Self {
        Self((0..size).collect())
    }

    fn root(&mut self, mut item: usize) -> usize {
        while self.0[item] != item {
            self.0[item] = self.0[self.0[item]];
            item = self.0[item];
        }
        item
    }

    fn join(&mut self, a: usize, b: usize) {
        let a = self.root(a);
        let b = self.root(b);
        self.0[b] = a;
    }
}

fn unsupported_dc_diagnostics(circuit: &Circuit) -> Vec<Diagnostic> {
    circuit
        .components
        .iter()
        .enumerate()
        .filter(|(_, part)| part.kind() == Kind::StepVoltage)
        .map(|(index, _)| {
            Diagnostic::serious(
                Some(Location::Component(index)),
                "Step voltage sources are time-varying and cannot be solved in DC operating-point analysis. \
                 Select Auto or Transient analysis in the desktop app, or replace the source with a DC voltage source.",
            )
        })
        .collect()
}

pub fn unsupported_component(circuit: &Circuit) -> Option<Diagnostic> {
    unsupported_dc_diagnostics(circuit).into_iter().next()
}

fn collect_value_diagnostics(circuit: &Circuit) -> Vec<Diagnostic> {
    circuit
        .components
        .iter()
        .enumerate()
        .filter_map(|(index, component)| {
            component
                .validate_values()
                .err()
                .map(|error| Diagnostic::serious(Some(Location::Component(index)), error))
        })
        .collect()
}

/// Solves the steady-state DC operating point of `circuit`.
///
/// Ideal capacitors behave as open circuits (`0 A`, `0 W`). `StepVoltage`
/// sources are rejected explicitly rather than substituting their initial or
/// final voltage.
pub fn solve(circuit: &Circuit) -> Result<Solution, Vec<Diagnostic>> {
    let unsupported = unsupported_dc_diagnostics(circuit);
    if !unsupported.is_empty() {
        circuit
            .validate_geometry()
            .map_err(|error| vec![Diagnostic::serious(None, error)])?;
        let diagnostics = collect_value_diagnostics(circuit);
        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }
        return Err(unsupported);
    }
    solve_linear(circuit, SolveMode::DcOperatingPoint)
}

#[derive(Clone, Copy)]
pub(crate) struct TransientStep<'a> {
    pub state: &'a TransientState,
    pub config: TransientConfig,
    pub evaluation_time: f64,
}

#[derive(Clone, Copy)]
pub(crate) enum SolveMode<'a> {
    DcOperatingPoint,
    TransientPreSwitchDc,
    TransientStep(TransientStep<'a>),
}

pub(crate) fn solve_linear(
    circuit: &Circuit,
    mode: SolveMode<'_>,
) -> Result<Solution, Vec<Diagnostic>> {
    circuit
        .validate_geometry()
        .map_err(|error| vec![Diagnostic::serious(None, error)])?;
    let mut diagnostics = collect_value_diagnostics(circuit);
    if circuit.components.len() > 512 || circuit.wires.len() > 2048 {
        diagnostics.push(Diagnostic::serious(
            None,
            "This version supports up to 512 components and 2048 wire segments per solve.",
        ));
        return Err(diagnostics);
    }

    let (mut nets, terminal_ids, wire_ids, reference) = electrical_nodes(circuit);
    // Count physical connections before merging distinct ground symbols into one reference.
    let mut terminal_counts = HashMap::<usize, usize>::new();
    for &id in terminal_ids.iter().flatten() {
        *terminal_counts.entry(nets.root(id)).or_default() += 1;
    }
    for (index, ids) in terminal_ids.iter().enumerate() {
        for (terminal, &id) in ids.iter().enumerate() {
            if terminal_counts[&nets.root(id)] == 1 {
                diagnostics.push(Diagnostic::warning(
                    Location::Component(index),
                    format!(
                        "Terminal {} has no connection to another terminal.",
                        terminal + 1
                    ),
                ));
            }
        }
    }

    let has_ground = join_ground(circuit, &mut nets, &terminal_ids, reference);
    if !has_ground {
        diagnostics.push(Diagnostic::serious(
            None,
            "Missing ground. Add and connect a ground reference.",
        ));
    }

    let ground = nets.root(reference);
    let mut nodes = HashMap::from([(ground, 0)]);
    let mut terminals = Vec::with_capacity(circuit.components.len());
    for ids in &terminal_ids {
        let mut pair = [0; 2];
        for (i, &id) in ids.iter().enumerate() {
            let next = nodes.len();
            pair[i] = *nodes.entry(nets.root(id)).or_insert(next);
        }
        terminals.push(pair);
    }
    for (index, &[start, _]) in wire_ids.iter().enumerate() {
        if !nodes.contains_key(&nets.root(start)) {
            diagnostics.push(Diagnostic::serious(
                Some(Location::Wire(index)),
                "This disconnected wire network does not reach any component terminal.",
            ));
        }
    }

    let is_transient_step = matches!(mode, SolveMode::TransientStep(_));
    let path_description = if is_transient_step {
        "path to ground through wires, resistors, capacitors, voltage sources, or ammeters"
    } else {
        "DC path to ground through wires, resistors, voltage sources, or ammeters"
    };
    let mut paths = Sets::new(nodes.len());
    let mut ideal_branches = Sets::new(nodes.len());
    let mut branch_count = 0;
    for (index, (c, &[a, b])) in circuit.components.iter().zip(&terminals).enumerate() {
        let location = Location::Component(index);
        let kind = c.kind();
        match kind {
            Kind::Resistor if a == b => diagnostics.push(Diagnostic::warning(
                location,
                "Both resistor terminals are on the same net. The resistor is bypassed.",
            )),
            Kind::Resistor => paths.join(a, b),
            Kind::Capacitor if is_transient_step => paths.join(a, b),
            Kind::Voltage | Kind::Ammeter | Kind::StepVoltage => {
                if a == b {
                    diagnostics.push(Diagnostic::serious(
                        Some(location),
                        format!(
                            "{} is shorted. Both terminals are on the same net.",
                            kind.name()
                        ),
                    ));
                    continue;
                }
                if ideal_branches.root(a) == ideal_branches.root(b) {
                    diagnostics.push(Diagnostic::serious(Some(location),
                        "This branch closes a loop of ideal voltage sources or ammeters. The loop has inconsistent voltages or an undetermined branch current."));
                    continue;
                }
                ideal_branches.join(a, b);
                paths.join(a, b);
                branch_count += 1;
            }
            _ => {}
        }
    }
    if has_ground {
        let reference_path = paths.root(0);
        let floating_context = if matches!(mode, SolveMode::TransientPreSwitchDc) {
            " during DC operating-point initialization"
        } else {
            ""
        };
        for (index, (component, nodes)) in circuit.components.iter().zip(&terminals).enumerate() {
            for (terminal, _) in component.terminals().enumerate() {
                if paths.root(nodes[terminal]) != reference_path {
                    diagnostics.push(Diagnostic::serious(
                        Some(Location::Component(index)),
                        format!(
                            "Terminal {} is floating{floating_context}. It needs a {path_description}.",
                            terminal + 1
                        ),
                    ));
                }
            }
        }
    }
    if has_ground {
        let reference_path = paths.root(0);
        for (index, &[start, _]) in wire_ids.iter().enumerate() {
            if let Some(&node) = nodes.get(&nets.root(start)) {
                if paths.root(node) != reference_path {
                    diagnostics.push(Diagnostic::serious(
                        Some(Location::Wire(index)),
                        match mode {
                            SolveMode::TransientStep(_) => {
                                "This wire is on a floating net with no path to ground."
                            }
                            SolveMode::DcOperatingPoint => {
                                "This wire is on a floating net with no DC path to ground."
                            }
                            SolveMode::TransientPreSwitchDc => {
                                "This wire is on a floating net with no DC path to ground for transient initialization."
                            }
                        },
                    ));
                }
            }
        }
    }
    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Serious)
    {
        return Err(diagnostics);
    }

    let node_count = nodes.len() - 1;
    let size = node_count + branch_count;
    let mut matrix = vec![vec![0.0; size + 1]; size];
    let mut branch = node_count;
    let mut capacitor_terms = Vec::new();
    for (index, (c, &[a, b])) in circuit.components.iter().zip(&terminals).enumerate() {
        let a = a.checked_sub(1);
        let b = b.checked_sub(1);
        match c.params {
            ComponentParams::Resistor {
                ohms, actual_ohms, ..
            } => {
                let resistance = actual_ohms.unwrap_or(ohms);
                stamp_conductance(&mut matrix, size, a, b, 1.0 / resistance, 0.0);
            }
            ComponentParams::Capacitor { .. } => {
                // In DC operating point (including transient t = 0⁻ init), an ideal capacitor is an open circuit.
                if let SolveMode::TransientStep(step) = mode {
                    let terms =
                        match step
                            .state
                            .backward_euler_capacitor(circuit, step.config, index)
                        {
                            Ok(terms) => terms,
                            Err(error) => {
                                diagnostics.push(error);
                                return Err(diagnostics);
                            }
                        };
                    capacitor_terms.push(terms);
                    stamp_conductance(
                        &mut matrix,
                        size,
                        a,
                        b,
                        terms.conductance_siemens,
                        terms.history_current_amps,
                    );
                }
            }
            ComponentParams::Current { amperes } => {
                for (node, sign) in [(a, -1.0), (b, 1.0)] {
                    if let Some(i) = node {
                        matrix[i][size] += sign * amperes;
                    }
                }
            }
            ComponentParams::Voltage { volts } => {
                stamp_branch(&mut matrix, size, branch, a, b, volts);
                branch += 1;
            }
            ComponentParams::StepVoltage {
                initial_volts,
                final_volts,
                transition_seconds,
            } => {
                let value = match mode {
                    SolveMode::TransientStep(step) => step_voltage_at(
                        initial_volts,
                        final_volts,
                        transition_seconds,
                        step.evaluation_time,
                    ),
                    SolveMode::TransientPreSwitchDc => initial_volts,
                    SolveMode::DcOperatingPoint => {
                        unreachable!("standalone DC rejects step sources before solve_linear")
                    }
                };
                stamp_branch(&mut matrix, size, branch, a, b, value);
                branch += 1;
            }
            ComponentParams::Ammeter {} => {
                stamp_branch(&mut matrix, size, branch, a, b, 0.0);
                branch += 1;
            }
            ComponentParams::Ground {} | ComponentParams::Voltmeter {} => {}
        }
    }

    let solved = match eliminate(matrix) {
        Ok(solved) => solved,
        Err(error) => {
            diagnostics.push(Diagnostic::serious(None, error));
            return Err(diagnostics);
        }
    };
    let voltage_at = |node: usize| node.checked_sub(1).map_or(0.0, |i| solved[i]);
    let mut branch = node_count;
    let mut capacitor_terms = capacitor_terms.into_iter();
    let mut readings = Vec::with_capacity(terminals.len());
    for (index, (c, [a, b])) in circuit.components.iter().zip(terminals).enumerate() {
        let voltage = voltage_at(a) - voltage_at(b);
        let (current, resistor_power, power_rating) = match c.params {
            ComponentParams::Resistor {
                ohms,
                actual_ohms,
                power_watts,
                ..
            } => {
                let current = voltage / actual_ohms.unwrap_or(ohms);
                (Some(current), Some(voltage * current), power_watts)
            }
            ComponentParams::Current { amperes } => (Some(amperes), None, None),
            ComponentParams::Voltmeter {} => (Some(0.0), None, None),
            ComponentParams::Ground {} => (None, None, None),
            ComponentParams::Capacitor { .. } => {
                let current = if is_transient_step {
                    let terms = capacitor_terms.next().expect("one companion per capacitor");
                    terms.conductance_siemens * voltage + terms.history_current_amps
                } else {
                    0.0
                };
                (Some(current), None, None)
            }
            ComponentParams::Voltage { .. }
            | ComponentParams::Ammeter {}
            | ComponentParams::StepVoltage { .. } => {
                branch += 1;
                (Some(solved[branch - 1]), None, None)
            }
        };
        if !voltage.is_finite()
            || current.is_some_and(|i| !i.is_finite())
            || resistor_power.is_some_and(|power| !power.is_finite())
        {
            diagnostics.push(Diagnostic::serious(
                Some(Location::Component(index)),
                "The calculated readings exceed the numeric range.",
            ));
            return Err(diagnostics);
        }
        if let (Some(power), Some(rating)) = (resistor_power, power_rating) {
            if power > rating {
                let analysis = if is_transient_step { "Transient" } else { "DC" };
                diagnostics.push(Diagnostic::serious(
                    Some(Location::Component(index)),
                    format!("{analysis} dissipation of {power:.6} W exceeds the {rating} W power rating."),
                ));
            }
        }
        let normalize_zero = |value: f64| if value == 0.0 { 0.0 } else { value };
        let reading = Reading {
            voltage: normalize_zero(voltage),
            current: current.map(normalize_zero),
            resistor_power: resistor_power.map(normalize_zero),
        };
        // Non-resistor V * I can overflow f64 even when V and I are finite; surface a
        // component diagnostic so consumers can distinguish overflow from undefined power (Ground).
        if reading.power().is_some_and(|power| !power.is_finite()) {
            diagnostics.push(Diagnostic::serious(
                Some(Location::Component(index)),
                "Calculated power exceeds the numeric range.",
            ));
        }
        readings.push(reading);
    }
    Ok(Solution {
        readings,
        diagnostics,
    })
}

fn stamp_conductance(
    matrix: &mut [Vec<f64>],
    size: usize,
    a: Option<usize>,
    b: Option<usize>,
    conductance: f64,
    history_current: f64,
) {
    if a == b {
        return;
    }
    for (i, sign_i) in [(a, 1.0), (b, -1.0)] {
        if let Some(i) = i {
            if history_current != 0.0 {
                matrix[i][size] -= sign_i * history_current;
            }
            for (j, sign_j) in [(a, 1.0), (b, -1.0)] {
                if let Some(j) = j {
                    matrix[i][j] += sign_i * sign_j * conductance;
                }
            }
        }
    }
}

fn stamp_branch(
    matrix: &mut [Vec<f64>],
    size: usize,
    branch: usize,
    a: Option<usize>,
    b: Option<usize>,
    rhs: f64,
) {
    for (node, sign) in [(a, 1.0), (b, -1.0)] {
        if let Some(i) = node {
            matrix[i][branch] += sign;
            matrix[branch][i] += sign;
        }
    }
    matrix[branch][size] = rhs;
}

fn step_voltage_at(initial: f64, final_volts: f64, transition_seconds: f64, time: f64) -> f64 {
    if time < 0.0 {
        return initial;
    }
    if time >= transition_seconds {
        return final_volts;
    }
    // Weight each endpoint so opposite extreme levels need no voltage difference.
    let remaining = (transition_seconds - time) / transition_seconds;
    let fraction = time / transition_seconds;
    if initial.is_sign_negative() != final_volts.is_sign_negative() {
        return remaining * initial + fraction * final_volts;
    }
    if fraction <= 0.5 {
        fraction.mul_add(final_volts - initial, initial)
    } else {
        remaining.mul_add(initial - final_volts, final_volts)
    }
}

fn eliminate(mut matrix: Vec<Vec<f64>>) -> Result<Vec<f64>, String> {
    let size = matrix.len();
    let failure = || "The circuit equations are singular or numerically out of range.".to_owned();
    for row in &mut matrix {
        let scale = row[..size].iter().fold(0.0_f64, |max, x| max.max(x.abs()));
        if scale == 0.0 || !scale.is_finite() {
            return Err(failure());
        }
        for x in row {
            *x /= scale;
        }
    }
    for col in 0..size {
        let pivot = (col..size)
            .max_by(|&a, &b| matrix[a][col].abs().total_cmp(&matrix[b][col].abs()))
            .unwrap();
        matrix.swap(col, pivot);
        let divisor = matrix[col][col];
        if !divisor.is_finite() || divisor.abs() < 1e-13 {
            return Err(failure());
        }
        let (finished, remaining) = matrix.split_at_mut(col + 1);
        let pivot_row = &finished[col];
        for row in remaining {
            let factor = row[col] / divisor;
            if factor == 0.0 {
                continue;
            }
            for j in col..=size {
                row[j] -= factor * pivot_row[j];
            }
        }
    }
    let mut results = vec![0.0; size];
    for i in (0..size).rev() {
        let rest: f64 = (i + 1..size).map(|j| results[j] * matrix[i][j]).sum();
        results[i] = (matrix[i][size] - rest) / matrix[i][i];
        if !results[i].is_finite() {
            return Err(failure());
        }
    }
    Ok(results)
}

fn join_ground(
    circuit: &Circuit,
    nets: &mut Sets,
    terminals: &[Vec<usize>],
    reference: usize,
) -> bool {
    let mut has_ground = false;
    for (component, ids) in circuit.components.iter().zip(terminals) {
        if component.kind() == Kind::Ground {
            has_ground = true;
            nets.join(reference, ids[0]);
        }
    }
    has_ground
}

fn electrical_nodes(circuit: &Circuit) -> (Sets, Vec<Vec<usize>>, Vec<[usize; 2]>, usize) {
    let links = &circuit.connections;
    let mut indices = HashMap::new();
    let mut index = |node| {
        let next = indices.len();
        *indices.entry(node).or_insert(next)
    };
    let terminals = links
        .terminals
        .iter()
        .map(|ids| ids.iter().copied().map(&mut index).collect())
        .collect();
    let wires: Vec<_> = links
        .wires
        .iter()
        .map(|&[a, b]| [index(a), index(b)])
        .collect();
    let reference = indices.len();
    let mut nets = Sets::new(reference + 1);
    for &[a, b] in &wires {
        nets.join(a, b);
    }
    (nets, terminals, wires, reference)
}
