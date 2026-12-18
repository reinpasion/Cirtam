use serde::{Deserialize, Serialize};

pub const GRID_LIMIT: i32 = 100_000;

pub fn point_within_grid(point: Point) -> bool {
    (-GRID_LIMIT..=GRID_LIMIT).contains(&point.0) && (-GRID_LIMIT..=GRID_LIMIT).contains(&point.1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Point(pub i32, pub i32);

impl Point {
    pub fn offset(self, delta: Self) -> Self {
        Self(self.0 + delta.0, self.1 + delta.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Resistor,
    Capacitor,
    Voltage,
    StepVoltage,
    Current,
    Ground,
    Voltmeter,
    Ammeter,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Resistor,
        Self::Capacitor,
        Self::Voltage,
        Self::StepVoltage,
        Self::Current,
        Self::Ground,
        Self::Voltmeter,
        Self::Ammeter,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Resistor => "Resistor",
            Self::Capacitor => "Capacitor",
            Self::Voltage => "DC voltage source",
            Self::StepVoltage => "Step voltage source",
            Self::Current => "DC current source",
            Self::Ground => "Ground",
            Self::Voltmeter => "Voltmeter",
            Self::Ammeter => "Ammeter",
        }
    }

    pub fn unit(self) -> Option<&'static str> {
        match self {
            Self::Resistor => Some("Ω"),
            Self::Capacitor => Some("F"),
            Self::Voltage | Self::StepVoltage => Some("V"),
            Self::Current => Some("A"),
            _ => None,
        }
    }

    pub fn default_value(self) -> f64 {
        match self {
            Self::Resistor => 1000.0,
            Self::Capacitor => 1e-5,
            Self::Voltage => 5.0,
            Self::StepVoltage => 0.0,
            Self::Current => 0.001,
            _ => 0.0,
        }
    }

    pub fn check_value(self, value: f64) -> Result<(), String> {
        if !value.is_finite() {
            return Err("Enter a finite value.".into());
        }
        if self == Self::Resistor && value <= 0.0 {
            return Err("Resistance must be greater than zero.".into());
        }
        if self == Self::Capacitor && value <= 0.0 {
            return Err("Capacitance must be greater than zero.".into());
        }
        Ok(())
    }

    pub fn parse_value(self, input: &str) -> Result<f64, String> {
        let input = input.trim();
        let input = if self == Self::Capacitor {
            input.strip_suffix('F').unwrap_or(input).trim_end()
        } else {
            input
        };
        let value = parse_si(input).ok_or_else(|| {
            if self == Self::Capacitor {
                "Enter capacitance in farads, such as 10 µF or 100 nF.".to_owned()
            } else {
                "Enter a number such as 4.7k or 2m.".to_owned()
            }
        })?;
        self.check_value(value)?;
        Ok(value)
    }
}

/// Parses a finite, nonnegative time in seconds using the same SI prefixes as
/// component values. A zero transition time is a valid instantaneous step.
pub fn parse_seconds(input: &str) -> Result<f64, String> {
    let value = parse_si(input.trim()).ok_or("Enter a time in seconds, such as 10m or 0.5.")?;
    if !value.is_finite() {
        return Err("Transition time must be finite and zero or greater.".into());
    }
    if value < 0.0 {
        return Err("Transition time must be zero or greater.".into());
    }
    Ok(value)
}

fn parse_si(input: &str) -> Option<f64> {
    let (number, multiplier) = match input.chars().last()? {
        'p' => (&input[..input.len() - 1], 1e-12),
        'n' => (&input[..input.len() - 1], 1e-9),
        'u' | 'µ' | 'μ' => (&input[..input.char_indices().last()?.0], 1e-6),
        'm' => (&input[..input.len() - 1], 1e-3),
        'k' => (&input[..input.len() - 1], 1e3),
        'M' => (&input[..input.len() - 1], 1e6),
        'G' => (&input[..input.len() - 1], 1e9),
        _ => (input, 1.0),
    };
    Some(number.trim_end().parse::<f64>().ok()? * multiplier)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum ComponentParams {
    Resistor {
        ohms: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance_percent: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        power_watts: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actual_ohms: Option<f64>,
    },
    Capacitor {
        farads: f64,
    },
    Voltage {
        volts: f64,
    },
    StepVoltage {
        initial_volts: f64,
        final_volts: f64,
        transition_seconds: f64,
    },
    Current {
        amperes: f64,
    },
    Ground {},
    Voltmeter {},
    Ammeter {},
}

impl ComponentParams {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Resistor { .. } => Kind::Resistor,
            Self::Capacitor { .. } => Kind::Capacitor,
            Self::Voltage { .. } => Kind::Voltage,
            Self::StepVoltage { .. } => Kind::StepVoltage,
            Self::Current { .. } => Kind::Current,
            Self::Ground {} => Kind::Ground,
            Self::Voltmeter {} => Kind::Voltmeter,
            Self::Ammeter {} => Kind::Ammeter,
        }
    }

    pub fn default_for(kind: Kind) -> Self {
        match kind {
            Kind::Resistor => Self::Resistor {
                ohms: kind.default_value(),
                tolerance_percent: None,
                power_watts: None,
                actual_ohms: None,
            },
            Kind::Capacitor => Self::Capacitor {
                farads: kind.default_value(),
            },
            Kind::Voltage => Self::Voltage {
                volts: kind.default_value(),
            },
            Kind::StepVoltage => Self::StepVoltage {
                initial_volts: kind.default_value(),
                final_volts: 10.0,
                transition_seconds: 0.0,
            },
            Kind::Current => Self::Current {
                amperes: kind.default_value(),
            },
            Kind::Ground => Self::Ground {},
            Kind::Voltmeter => Self::Voltmeter {},
            Kind::Ammeter => Self::Ammeter {},
        }
    }

    pub fn live_dc_source_value(&self) -> Option<f64> {
        match *self {
            Self::Voltage { volts } => Some(volts),
            Self::Current { amperes } => Some(amperes),
            _ => None,
        }
    }

    pub fn set_live_dc_source_value(&mut self, value: f64) -> Result<bool, String> {
        if !value.is_finite() {
            return Err("Enter a finite value.".into());
        }
        match self {
            Self::Voltage { volts } => {
                let changed = *volts != value;
                *volts = value;
                Ok(changed)
            }
            Self::Current { amperes } => {
                let changed = *amperes != value;
                *amperes = value;
                Ok(changed)
            }
            _ => {
                Err("Only independent DC source values can be edited during Live sampling.".into())
            }
        }
    }

    pub fn validate_resistor_settings(
        ohms: f64,
        tolerance_percent: Option<f64>,
        power_watts: Option<f64>,
    ) -> Result<(), String> {
        Kind::Resistor.check_value(ohms)?;
        if power_watts.is_some_and(|watts| !watts.is_finite() || watts <= 0.0) {
            return Err("Power rating must be a finite number greater than zero.".into());
        }
        if tolerance_percent.is_some_and(|percent| !(0.0..=100.0).contains(&percent)) {
            return Err("Tolerance must be between 0 and 100 percent.".into());
        }
        if let Some(percent) = tolerance_percent {
            let upper = ohms * (1.0 + percent / 100.0);
            if !upper.is_finite() {
                return Err("The resistance tolerance range exceeds the numeric range.".into());
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        match *self {
            Self::Resistor {
                ohms,
                tolerance_percent,
                power_watts,
                actual_ohms,
            } => {
                Self::validate_resistor_settings(ohms, tolerance_percent, power_watts)?;
                if let Some(actual) = actual_ohms {
                    let tolerance = tolerance_percent
                        .ok_or("A sampled resistance requires resistor tolerance.")?
                        / 100.0;
                    if !actual.is_finite()
                        || actual <= 0.0
                        || actual < ohms * (1.0 - tolerance)
                        || actual > ohms * (1.0 + tolerance)
                    {
                        return Err(
                            "The stored actual resistance must be positive and within tolerance."
                                .into(),
                        );
                    }
                }
                Ok(())
            }
            Self::Capacitor { farads } => Kind::Capacitor.check_value(farads),
            Self::Voltage { volts } => Kind::Voltage.check_value(volts),
            Self::StepVoltage {
                initial_volts,
                final_volts,
                transition_seconds,
            } => {
                if !initial_volts.is_finite() {
                    return Err("Enter a finite value.".into());
                }
                if !final_volts.is_finite() {
                    return Err("Final voltage must be finite.".into());
                }
                if !transition_seconds.is_finite() || transition_seconds < 0.0 {
                    return Err("Transition time must be finite and zero or greater.".into());
                }
                Ok(())
            }
            Self::Current { amperes } => Kind::Current.check_value(amperes),
            Self::Ground {} | Self::Voltmeter {} | Self::Ammeter {} => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub at: Point,
    pub rotation: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub params: ComponentParams,
}

impl Component {
    pub fn kind(&self) -> Kind {
        self.params.kind()
    }

    pub fn validate_values(&self) -> Result<(), String> {
        self.params.validate()
    }

    pub fn effective_resistance(&self) -> Option<f64> {
        match self.params {
            ComponentParams::Resistor {
                ohms, actual_ohms, ..
            } => Some(actual_ohms.unwrap_or(ohms)),
            _ => None,
        }
    }

    pub fn new(kind: Kind, at: Point) -> Self {
        Self {
            at,
            rotation: 0,
            label: String::new(),
            params: ComponentParams::default_for(kind),
        }
    }

    pub fn terminal(&self, index: usize) -> Point {
        let direction =
            [Point(1, 0), Point(0, 1), Point(-1, 0), Point(0, -1)][usize::from(self.rotation % 4)];
        let distance = if self.kind() == Kind::Ground || index == 0 {
            -2
        } else {
            2
        };
        self.at
            .offset(Point(direction.0 * distance, direction.1 * distance))
    }

    pub fn terminals(&self) -> impl Iterator<Item = Point> + '_ {
        (0..if self.kind() == Kind::Ground { 1 } else { 2 }).map(|i| self.terminal(i))
    }

    pub fn terminals_within_grid(&self) -> bool {
        point_within_grid(self.at) && self.terminals().all(point_within_grid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire(pub Point, pub Point);

impl Wire {
    pub fn contains(self, p: Point) -> bool {
        let Self(a, b) = self;
        let (x, y) = (
            i64::from(b.0) - i64::from(a.0),
            i64::from(b.1) - i64::from(a.1),
        );
        let (px, py) = (
            i64::from(p.0) - i64::from(a.0),
            i64::from(p.1) - i64::from(a.1),
        );
        (a.0.min(b.0)..=a.0.max(b.0)).contains(&p.0)
            && (a.1.min(b.1)..=a.1.max(b.1)).contains(&p.1)
            && x * py == y * px
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circuit {
    pub connections: crate::topology::Connections,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
}

impl Circuit {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_geometry()?;
        for component in &self.components {
            if !component.terminals_within_grid() {
                return Err(format!(
                    "{}: Component terminals must stay within the grid. Move or rotate it inward before saving.",
                    component.kind().name()
                ));
            }
            component
                .validate_values()
                .map_err(|error| format!("{}: {error}", component.kind().name()))?;
        }
        Ok(())
    }

    pub fn validate_geometry(&self) -> Result<(), String> {
        for c in &self.components {
            if !point_within_grid(c.at) || c.rotation > 3 {
                return Err("Invalid component position or rotation.".into());
            }
        }
        for &Wire(a, b) in &self.wires {
            if !point_within_grid(a) || !point_within_grid(b) || a == b {
                return Err("Wires must have distinct endpoints within the grid.".into());
            }
        }
        self.connections.validate(self)?;
        Ok(())
    }
}
