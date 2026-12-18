use cirtam_core::circuit::{Component, ComponentParams, Kind};

pub fn edit_resistor(
    component: &mut Component,
    nominal: f64,
    power_watts: Option<f64>,
    tolerance_percent: Option<f64>,
) -> Result<(), String> {
    let ComponentParams::Resistor {
        ohms,
        tolerance_percent: current_tol,
        power_watts: current_power,
        actual_ohms,
    } = &mut component.params
    else {
        return Err("These ratings apply only to resistors.".into());
    };

    ComponentParams::validate_resistor_settings(nominal, tolerance_percent, power_watts)?;
    if *ohms != nominal || *current_tol != tolerance_percent {
        *actual_ohms = sample(nominal, tolerance_percent)?;
    }
    *ohms = nominal;
    *current_power = power_watts;
    *current_tol = tolerance_percent;
    Ok(())
}

pub fn resample(component: &mut Component) -> Result<(), String> {
    let ComponentParams::Resistor {
        ohms,
        tolerance_percent,
        power_watts,
        actual_ohms,
    } = &mut component.params
    else {
        return Ok(());
    };
    ComponentParams::validate_resistor_settings(*ohms, *tolerance_percent, *power_watts)?;
    *actual_ohms = sample(*ohms, *tolerance_percent)?;
    Ok(())
}

fn sample(nominal: f64, tolerance: Option<f64>) -> Result<Option<f64>, String> {
    let Some(tolerance) = tolerance else {
        return Ok(None);
    };
    Kind::Resistor.check_value(nominal)?;
    if tolerance == 0.0 {
        return Ok(Some(nominal));
    }

    let fraction = tolerance / 100.0;
    let upper = nominal * (1.0 + fraction);
    if !upper.is_finite() {
        return Err("The resistance tolerance range exceeds the numeric range.".into());
    }
    let bits = getrandom::u64().map_err(|error| format!("Could not sample resistance. {error}"))?;
    // An open uniform interval avoids sampling zero resistance at ±100%.
    let unit = ((bits >> 12) as f64 + 0.5) / (1_u64 << 52) as f64;
    let actual = nominal * (1.0 + (2.0 * unit - 1.0) * fraction);
    Ok(Some(actual.max(f64::from_bits(1)).min(upper)))
}
