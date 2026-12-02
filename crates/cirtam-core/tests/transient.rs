use cirtam_core::transient::{TransientConfig, TransientState};

#[test]
fn transient_state_initializes_simulated_time_at_zero() {
    let state = TransientState::initial();
    assert_eq!(state.time_seconds, 0.0);

    let config = TransientConfig::new(1e-3).unwrap();
    assert_eq!(config.timestep_seconds, 1e-3);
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
}
