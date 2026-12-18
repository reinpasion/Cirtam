//! Transient-analysis configuration and per-run state.
//!
//! The model stores physical quantities only. A step implementation chooses
//! its integration method without changing the saved circuit or this state.

use crate::circuit::{Circuit, ComponentParams, Kind};
use crate::diagnostics::{Diagnostic, Location};
use crate::solver::{self, Solution};

/// Validated duration of a transient step, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientConfig {
    timestep_seconds: f64,
}

impl TransientConfig {
    pub fn new(timestep_seconds: f64) -> Result<Self, String> {
        if !timestep_seconds.is_finite() || timestep_seconds <= 0.0 {
            return Err("Timestep must be finite and greater than zero.".into());
        }
        Ok(Self { timestep_seconds })
    }

    pub fn timestep_seconds(self) -> f64 {
        self.timestep_seconds
    }
}

/// Per-run transient state. A new run starts at `t = 0` with 0 V across each capacitor.
///
/// Capacitor history is keyed by the zero-based index in the run circuit's
/// `Circuit::components`. Keep the component order fixed for the run.
#[derive(Clone, Debug, PartialEq)]
pub struct TransientState {
    pub time_seconds: f64,
    last_step_time: f64,
    time_roundoff: f64,
    capacitor_voltages: Vec<Option<f64>>,
}

impl TransientState {
    pub fn initial(circuit: &Circuit) -> Self {
        Self {
            time_seconds: 0.0,
            last_step_time: 0.0,
            time_roundoff: 0.0,
            capacitor_voltages: circuit
                .components
                .iter()
                .map(|component| (component.kind() == Kind::Capacitor).then_some(0.0))
                .collect(),
        }
    }

    /// Returns the previous voltage (terminal 1 minus terminal 2) for a capacitor.
    /// Non-capacitor and out-of-range indices return `None`.
    pub fn capacitor_voltage(&self, index: usize) -> Option<f64> {
        self.capacitor_voltages.get(index).copied().flatten()
    }

    /// Solves at current time plus one fixed timestep using Backward Euler.
    /// Pass the run circuit used to initialize this state and the run's fixed timestep.
    /// Readings follow circuit component order. A resistor power-rating violation
    /// still returns `Ok(Solution)` with a serious diagnostic at that resistor and
    /// commits the new time and capacitor state. A failed solve returns `Err` and
    /// leaves the state unchanged.
    pub fn step_backward_euler(
        &mut self,
        circuit: &Circuit,
        config: TransientConfig,
    ) -> Result<Solution, Vec<Diagnostic>> {
        // Compensate repeated additions, unless the caller reset the public clock.
        let clock_increment = if self.time_seconds == self.last_step_time {
            config.timestep_seconds - self.time_roundoff
        } else {
            config.timestep_seconds
        };
        let next_time = self.time_seconds + clock_increment;
        self.validate_next_time(next_time)?;
        let next_roundoff = (next_time - self.time_seconds) - clock_increment;
        self.step_backward_euler_inner(circuit, config, next_time, next_roundoff)
    }

    /// Solves at the exact target time and starts a new clock segment there.
    /// The step duration includes any roundoff carried from previous fixed steps.
    /// A failed step leaves the state unchanged.
    pub fn step_backward_euler_to(
        &mut self,
        circuit: &Circuit,
        target_time: f64,
    ) -> Result<Solution, Vec<Diagnostic>> {
        self.validate_next_time(target_time)?;
        let elapsed = target_time - self.time_seconds;
        let compensated = elapsed + self.time_roundoff;
        let timestep = if self.time_seconds == self.last_step_time
            && compensated.is_finite()
            && compensated > 0.0
        {
            compensated
        } else {
            elapsed
        };
        let config = TransientConfig::new(timestep)
            .map_err(|error| vec![Diagnostic::serious(None, error)])?;
        self.step_backward_euler_inner(circuit, config, target_time, 0.0)
    }

    fn validate_next_time(&self, next_time: f64) -> Result<(), Vec<Diagnostic>> {
        if !next_time.is_finite() || next_time <= self.time_seconds {
            return Err(vec![Diagnostic::serious(
                None,
                "The next transient time must be finite and greater than the current time.",
            )]);
        }
        Ok(())
    }

    fn step_backward_euler_inner(
        &mut self,
        circuit: &Circuit,
        config: TransientConfig,
        next_time: f64,
        next_roundoff: f64,
    ) -> Result<Solution, Vec<Diagnostic>> {
        let step = solver::TransientStep {
            state: self,
            config,
            evaluation_time: next_time,
        };
        let solution = solver::solve_linear(circuit, Some(step))?;
        let mut next_state = self.clone();
        for (index, (component, reading)) in circuit
            .components
            .iter()
            .zip(&solution.readings)
            .enumerate()
        {
            if component.kind() == Kind::Capacitor {
                next_state
                    .commit_capacitor_voltage(index, reading.voltage)
                    .map_err(|error| vec![error])?;
            }
        }
        next_state.time_seconds = next_time;
        next_state.last_step_time = next_time;
        next_state.time_roundoff = next_roundoff;
        *self = next_state;
        Ok(solution)
    }

    /// Calculates the Backward Euler companion terms using the run circuit and
    /// previous voltage. The caller can evaluate them repeatedly before a solve.
    pub fn backward_euler_capacitor(
        &self,
        circuit: &Circuit,
        config: TransientConfig,
        index: usize,
    ) -> Result<CapacitorCompanion, Diagnostic> {
        let location = Some(Location::Component(index));
        let invalid_index =
            || Diagnostic::serious(location, "No transient capacitor at this component index.");
        let previous_voltage = self.capacitor_voltage(index).ok_or_else(invalid_index)?;
        let farads = circuit
            .components
            .get(index)
            .and_then(|component| match component.params {
                ComponentParams::Capacitor { farads } => Some(farads),
                _ => None,
            })
            .ok_or_else(invalid_index)?;
        Kind::Capacitor
            .check_value(farads)
            .map_err(|error| Diagnostic::serious(location, error))?;
        let conductance_siemens = farads / config.timestep_seconds;
        let history_current_amps = -conductance_siemens * previous_voltage;
        if conductance_siemens == 0.0
            || !conductance_siemens.is_finite()
            || !history_current_amps.is_finite()
        {
            return Err(Diagnostic::serious(
                location,
                "The Backward Euler capacitor terms exceed the numeric range.",
            ));
        }
        Ok(CapacitorCompanion {
            conductance_siemens,
            history_current_amps,
        })
    }

    /// Records the finite terminal 1 minus terminal 2 voltage after a successful solve.
    pub fn commit_capacitor_voltage(
        &mut self,
        index: usize,
        voltage: f64,
    ) -> Result<(), Diagnostic> {
        let location = Some(Location::Component(index));
        let previous_voltage = self
            .capacitor_voltages
            .get_mut(index)
            .and_then(Option::as_mut)
            .ok_or_else(|| {
                Diagnostic::serious(location, "No transient capacitor at this component index.")
            })?;
        if !voltage.is_finite() {
            return Err(Diagnostic::serious(
                location,
                "The solved capacitor voltage must be finite.",
            ));
        }
        *previous_voltage = voltage;
        Ok(())
    }
}

/// Backward Euler terms for `i_next = G * v_next + i_history`, where voltage
/// is terminal 1 minus terminal 2 and positive current flows from 1 to 2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapacitorCompanion {
    /// `G = C / dt`.
    pub conductance_siemens: f64,
    /// Signed current offset `i_history = -G * v_previous`.
    pub history_current_amps: f64,
}
