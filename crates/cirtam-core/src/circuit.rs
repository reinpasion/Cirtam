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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
        if matches!(self, Self::Ground | Self::Ammeter | Self::Voltmeter) && value != 0.0 {
            return Err(
                "The stored value must be zero. Open Details and click Apply to repair it.".into(),
            );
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
pub struct StepSettings {
    pub final_volts: f64,
    pub transition_seconds: f64,
}

impl Default for StepSettings {
    fn default() -> Self {
        Self {
            final_volts: 10.0,
            transition_seconds: 0.0,
        }
    }
}

impl StepSettings {
    pub fn validate(self) -> Result<(), String> {
        if !self.final_volts.is_finite() {
            return Err("Final voltage must be finite.".into());
        }
        if !self.transition_seconds.is_finite() || self.transition_seconds < 0.0 {
            return Err("Transition time must be finite and zero or greater.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    #[serde(default, skip_serializing_if = "Ratings::is_empty")]
    pub ratings: Ratings,
    pub kind: Kind,
    pub at: Point,
    pub rotation: u8,
    pub label: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<StepSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_ohms: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ratings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_watts: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_percent: Option<f64>,
}

impl Ratings {
    fn is_empty(&self) -> bool {
        self.power_watts.is_none() && self.tolerance_percent.is_none()
    }

    pub fn validate(self, kind: Kind) -> Result<(), String> {
        if kind != Kind::Resistor && !self.is_empty() {
            return Err("These ratings apply only to resistors.".into());
        }
        if self
            .power_watts
            .is_some_and(|watts| !watts.is_finite() || watts <= 0.0)
        {
            return Err("Power rating must be a finite number greater than zero.".into());
        }
        if self
            .tolerance_percent
            .is_some_and(|percent| !(0.0..=100.0).contains(&percent))
        {
            return Err("Tolerance must be between 0 and 100 percent.".into());
        }
        Ok(())
    }
}

impl Component {
    pub fn validate_values(&self) -> Result<(), String> {
        self.kind.check_value(self.value)?;
        self.ratings.validate(self.kind)?;
        if let Some(tolerance_percent) = self.ratings.tolerance_percent {
            let upper = self.value * (1.0 + tolerance_percent / 100.0);
            if !upper.is_finite() {
                return Err("The resistance tolerance range exceeds the numeric range.".into());
            }
        }
        if self.kind == Kind::StepVoltage {
            self.step
                .ok_or(
                    "A step voltage source requires final voltage and transition time. \
                     Open Details and click Apply to repair it.",
                )?
                .validate()?;
        } else if self.step.is_some() {
            return Err("Step settings apply only to step voltage sources. \
                 Open Details and click Apply to remove them."
                .into());
        }
        if let Some(actual) = self.actual_ohms {
            let tolerance = self
                .ratings
                .tolerance_percent
                .filter(|_| self.kind == Kind::Resistor)
                .ok_or("A sampled resistance requires resistor tolerance.")?
                / 100.0;
            if !actual.is_finite()
                || actual <= 0.0
                || actual < self.value * (1.0 - tolerance)
                || actual > self.value * (1.0 + tolerance)
            {
                return Err(
                    "The stored actual resistance must be positive and within tolerance.".into(),
                );
            }
        }
        Ok(())
    }

    pub fn effective_resistance(&self) -> f64 {
        self.actual_ohms.unwrap_or(self.value)
    }

    pub fn new(kind: Kind, at: Point) -> Self {
        Self {
            kind,
            ratings: Ratings::default(),
            at,
            rotation: 0,
            label: String::new(),
            value: kind.default_value(),
            step: (kind == Kind::StepVoltage).then(StepSettings::default),
            actual_ohms: None,
        }
    }

    pub fn terminal(&self, index: usize) -> Point {
        let direction =
            [Point(1, 0), Point(0, 1), Point(-1, 0), Point(0, -1)][usize::from(self.rotation % 4)];
        let distance = if self.kind == Kind::Ground || index == 0 {
            -2
        } else {
            2
        };
        self.at
            .offset(Point(direction.0 * distance, direction.1 * distance))
    }

    pub fn terminals(&self) -> impl Iterator<Item = Point> + '_ {
        (0..if self.kind == Kind::Ground { 1 } else { 2 }).map(|i| self.terminal(i))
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
pub struct Circuit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<crate::topology::Connections>,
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
                    component.kind.name()
                ));
            }
            component
                .validate_values()
                .map_err(|error| format!("{}: {error}", component.kind.name()))?;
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
        if let Some(connections) = &self.connections {
            connections.validate(self)?;
        }
        Ok(())
    }
}
