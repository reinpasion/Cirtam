//! Transient-analysis configuration and per-run state.
//!
//! The model stores physical quantities only. A step implementation chooses
//! its integration method without changing the saved circuit or this state.

/// Fixed timestep for a transient run, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientConfig {
    pub timestep_seconds: f64,
}

impl TransientConfig {
    pub fn new(timestep_seconds: f64) -> Result<Self, String> {
        if !timestep_seconds.is_finite() || timestep_seconds <= 0.0 {
            return Err("Timestep must be finite and greater than zero.".into());
        }
        Ok(Self { timestep_seconds })
    }
}

/// Per-run transient state. A new run starts at `t = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientState {
    pub time_seconds: f64,
}

impl TransientState {
    pub fn initial() -> Self {
        Self { time_seconds: 0.0 }
    }
}
