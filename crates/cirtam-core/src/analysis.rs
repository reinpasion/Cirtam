//! Explicit analysis selection policy and resolved analysis kinds.
//!
//! `AnalysisPreference` represents what the user requested (`Auto`,
//! `DcOperatingPoint`, or `Transient`). `Auto` is a selection policy, not a
//! separate solver: it resolves to a concrete `AnalysisKind` before execution.

use crate::circuit::{Circuit, Kind};

/// User-facing analysis preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnalysisPreference {
    /// Choose `Transient` when the circuit contains time-dependent components
    /// (`Capacitor`, `Inductor`, or `StepVoltage`), otherwise `DcOperatingPoint`.
    #[default]
    Auto,
    /// Explicitly request steady-state DC operating-point analysis.
    DcOperatingPoint,
    /// Explicitly request fixed-step time-domain transient analysis.
    Transient,
}

/// Concrete electrical analysis executed by a solver or simulation runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisKind {
    DcOperatingPoint,
    Transient,
}

impl AnalysisPreference {
    /// Resolves this preference into a concrete analysis for `circuit`.
    pub fn resolve(self, circuit: &Circuit) -> AnalysisKind {
        match self {
            Self::Auto => auto_analysis(circuit),
            Self::DcOperatingPoint => AnalysisKind::DcOperatingPoint,
            Self::Transient => AnalysisKind::Transient,
        }
    }
}

/// Centralized automatic analysis selection policy.
///
/// Circuits containing a `Capacitor`, `Inductor`, or `StepVoltage` resolve to
/// `Transient`; all other currently supported circuits resolve to
/// `DcOperatingPoint`.
pub fn auto_analysis(circuit: &Circuit) -> AnalysisKind {
    if circuit.components.iter().any(|part| {
        matches!(
            part.kind(),
            Kind::Capacitor | Kind::Inductor | Kind::StepVoltage
        )
    }) {
        AnalysisKind::Transient
    } else {
        AnalysisKind::DcOperatingPoint
    }
}
