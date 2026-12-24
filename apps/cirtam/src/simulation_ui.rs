use crate::simulation::{Mode, Settings, Snapshot};
use cirtam_core::analysis::{AnalysisKind, AnalysisPreference};
use cirtam_core::circuit::{Circuit, Kind};
use cirtam_core::transient::TransientInitialization;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Stroke, StrokeKind};

pub const ANALYSIS_OPTIONS: [AnalysisPreference; 3] = [
    AnalysisPreference::Auto,
    AnalysisPreference::DcOperatingPoint,
    AnalysisPreference::Transient,
];

pub const TRANSIENT_INIT_OPTIONS: [TransientInitialization; 2] = [
    TransientInitialization::Zero,
    TransientInitialization::DcOperatingPoint,
];

pub const ACTIVE_RUN_ANALYSIS_BLOCKED_TIP: &str = "Stop the active simulation to change analysis.";
pub const ACTIVE_RUN_INIT_BLOCKED_TIP: &str =
    "Stop the active simulation to change initialization.";
pub const TRANSIENT_INIT_TOOLTIP: &str = "Choose how reactive components start at t = 0.\n\
• Start at zero: all capacitors begin uncharged at 0 V and all inductors begin at 0 A.\n\
• Start from DC operating point: finds steady-state conditions before t = 0 (capacitors open-circuit, ideal inductors zero-voltage branches, step sources at their initial voltage).";

pub fn transient_initialization_label(init: TransientInitialization) -> &'static str {
    match init {
        TransientInitialization::Zero => "Start at zero",
        TransientInitialization::DcOperatingPoint => "Start from DC operating point",
    }
}

pub fn transient_initialization_tooltip(init: TransientInitialization) -> &'static str {
    match init {
        TransientInitialization::Zero => {
            "Start every capacitor uncharged at 0 V and every inductor at 0 A (default)."
        }
        TransientInitialization::DcOperatingPoint => {
            "Solve the pre-switch DC operating point at t = 0⁻ with capacitors open-circuited, ideal inductors as zero-voltage branches (or winding resistance), and step sources at their initial voltage."
        }
    }
}

pub fn analysis_kind_label(kind: AnalysisKind) -> &'static str {
    match kind {
        AnalysisKind::DcOperatingPoint => "DC Operating Point",
        AnalysisKind::Transient => "Transient",
    }
}

pub fn analysis_preference_label(
    preference: AnalysisPreference,
    auto_resolved: AnalysisKind,
) -> &'static str {
    match preference {
        AnalysisPreference::Auto => match auto_resolved {
            AnalysisKind::DcOperatingPoint => "Auto (DC)",
            AnalysisKind::Transient => "Auto (Transient)",
        },
        AnalysisPreference::DcOperatingPoint => "DC Operating Point",
        AnalysisPreference::Transient => "Transient",
    }
}

pub fn analysis_preference_tooltip(
    preference: AnalysisPreference,
    auto_resolved: AnalysisKind,
) -> &'static str {
    match preference {
        AnalysisPreference::Auto => match auto_resolved {
            AnalysisKind::DcOperatingPoint => {
                "Automatically selects DC Operating Point for this circuit. Switches to Transient if you add a capacitor, inductor, or step voltage source."
            }
            AnalysisKind::Transient => {
                "Automatically selects Transient because this circuit contains a capacitor, inductor, or step voltage source."
            }
        },
        AnalysisPreference::DcOperatingPoint => {
            "Finds steady-state DC voltages and currents. Ideal capacitors act as open circuits (0 A) and ideal inductors act as zero-voltage branches (or their winding resistance)."
        }
        AnalysisPreference::Transient => {
            "Simulates how voltages and currents change over time from the selected initialization."
        }
    }
}

fn timestep_description(resolved: AnalysisKind) -> &'static str {
    match resolved {
        AnalysisKind::DcOperatingPoint => {
            "Interval between simulation samples. Does not change DC operating-point values."
        }
        AnalysisKind::Transient => {
            "Numerical integration timestep. Smaller steps improve accuracy at higher computational cost."
        }
    }
}

fn run_mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Timed => "Timed",
        Mode::Live => "Live",
    }
}

fn run_mode_tooltip(mode: Mode) -> &'static str {
    match mode {
        Mode::Timed => "Run from 0 s to the configured end time and stop automatically.",
        Mode::Live => {
            "Run continuously until stopped. Supports live source edits during DC analysis."
        }
    }
}

fn settings_drag<'a>(value: &'a mut f64, suffix: &str) -> egui::DragValue<'a> {
    let speed = (value.abs() * 0.05).max(1e-6);
    egui::DragValue::new(value)
        .speed(speed)
        .max_decimals(12)
        .custom_formatter(|value, decimals| {
            if value != 0.0 && value.abs() < 1e-6 {
                format!("{value:e}")
            } else {
                egui::emath::format_with_decimals_in_range(value, decimals)
            }
        })
        .suffix(suffix)
}

pub fn settings(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    selected_analysis: &mut AnalysisPreference,
    selected_init: &mut TransientInitialization,
    auto_resolved: AnalysisKind,
    resolved: AnalysisKind,
    can_change_analysis: bool,
) {
    let timestep_tip = timestep_description(resolved);
    egui::Grid::new("simulation-settings")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Analysis");
            ui.add_enabled_ui(can_change_analysis, |ui| {
                let current_label = analysis_preference_label(*selected_analysis, auto_resolved);
                let combo = egui::ComboBox::from_id_salt("settings-analysis")
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        for preference in ANALYSIS_OPTIONS {
                            let label = analysis_preference_label(preference, auto_resolved);
                            let tip = analysis_preference_tooltip(preference, auto_resolved);
                            ui.selectable_value(selected_analysis, preference, label)
                                .on_hover_text(tip);
                        }
                    });
                combo
                    .response
                    .on_hover_text(analysis_preference_tooltip(
                        *selected_analysis,
                        auto_resolved,
                    ))
                    .on_disabled_hover_text(ACTIVE_RUN_ANALYSIS_BLOCKED_TIP);
            });
            ui.end_row();

            ui.label("Resolved");
            let resolved_note = if *selected_analysis == AnalysisPreference::Auto {
                "Chosen automatically from the components in the current circuit."
            } else {
                "Matches your manual analysis selection."
            };
            ui.label(analysis_kind_label(resolved))
                .on_hover_text(resolved_note);
            ui.end_row();

            if resolved == AnalysisKind::Transient {
                ui.label("Initialization")
                    .on_hover_text(TRANSIENT_INIT_TOOLTIP);
                ui.add_enabled_ui(can_change_analysis, |ui| {
                    let current_label = transient_initialization_label(*selected_init);
                    let combo = egui::ComboBox::from_id_salt("settings-transient-init")
                        .selected_text(current_label)
                        .show_ui(ui, |ui| {
                            for option in TRANSIENT_INIT_OPTIONS {
                                let label = transient_initialization_label(option);
                                let tip = transient_initialization_tooltip(option);
                                ui.selectable_value(selected_init, option, label)
                                    .on_hover_text(tip);
                            }
                        });
                    combo
                        .response
                        .on_hover_text(TRANSIENT_INIT_TOOLTIP)
                        .on_disabled_hover_text(ACTIVE_RUN_INIT_BLOCKED_TIP);
                });
                ui.end_row();
            }

            ui.label("Run mode");
            let mode_combo = egui::ComboBox::from_id_salt("settings-run-mode")
                .selected_text(run_mode_label(settings.mode))
                .show_ui(ui, |ui| {
                    for mode in [Mode::Timed, Mode::Live] {
                        ui.selectable_value(&mut settings.mode, mode, run_mode_label(mode))
                            .on_hover_text(run_mode_tooltip(mode));
                    }
                });
            mode_combo
                .response
                .on_hover_text(run_mode_tooltip(settings.mode));
            ui.end_row();

            ui.label("Timestep").on_hover_text(timestep_tip);
            ui.add(settings_drag(&mut settings.timestep, " s"))
                .on_hover_text(timestep_tip);
            ui.end_row();

            match settings.mode {
                Mode::Timed => {
                    ui.label("End time");
                    ui.add(settings_drag(&mut settings.end, " s"))
                        .on_hover_text("Stop the timed run at this simulated time.");
                    ui.end_row();

                    ui.label("Save results from");
                    ui.add(settings_drag(&mut settings.save_from, " s"))
                        .on_hover_text(
                            "Begin saving results at this time. Simulation still starts at 0 s.",
                        );
                    ui.end_row();
                }
                Mode::Live => {
                    ui.label("Live pacing");
                    ui.checkbox(&mut settings.unlimited, "As fast as possible");
                    ui.end_row();

                    ui.label("Target speed");
                    ui.add_enabled(
                        !settings.unlimited,
                        settings_drag(&mut settings.speed, " simulated s per real s"),
                    )
                    .on_disabled_hover_text(
                        "Uncheck 'As fast as possible' to pace live simulation speed.",
                    );
                    ui.end_row();
                }
            }
        });
    ui.add_space(4.0);
    ui.label(egui::RichText::new(timestep_tip).weak());
    if settings.mode == Mode::Timed {
        ui.label("Timed runs may shorten the final step to reach the end time.");
    }
}

fn step_points(samples: impl Iterator<Item = Pos2>) -> Vec<Pos2> {
    let mut points: Vec<Pos2> = Vec::new();
    for sample in samples {
        if let Some(previous) = points.last() {
            if previous.y != sample.y {
                points.push(pos2(sample.x, previous.y));
            }
        }
        points.push(sample);
    }
    points
}

pub(crate) fn metric_with_unit(value: f64, unit: &str) -> String {
    let magnitude = value.abs();
    let (scale, prefix) = if magnitude != 0.0 && (1e-12..1e12).contains(&magnitude) {
        [
            (1e9, "G"),
            (1e6, "M"),
            (1e3, "k"),
            (1.0, ""),
            (1e-3, "m"),
            (1e-6, "µ"),
            (1e-9, "n"),
            (1e-12, "p"),
        ]
        .into_iter()
        .find(|&(scale, _)| magnitude >= scale)
        .unwrap_or((1.0, ""))
    } else {
        (1.0, "")
    };
    format!(
        "{} {prefix}{unit}",
        crate::app::display_number(value / scale)
    )
}

fn time_label(value: f64) -> String {
    metric_with_unit(value, "s")
}

fn time_labels(start: f64, end: f64) -> (String, String) {
    let (start_label, end_label) = (time_label(start), time_label(end));
    if start == end || start_label != end_label {
        return (start_label, end_label);
    }
    // Shortest round-trip decimals keep narrow offset windows distinguishable.
    (format!("{start} s"), format!("{end} s"))
}

fn normalize(value: f64, from: f64, to: f64) -> f32 {
    let magnitude = from.abs().max(to.abs());
    let span = if magnitude == 0.0 {
        0.0
    } else {
        // Scaling first keeps subtraction finite for opposite extreme values.
        to / magnitude - from / magnitude
    };
    if span == 0.0 || !span.is_finite() {
        0.5
    } else {
        ((value / magnitude - from / magnitude) / span) as f32
    }
}

fn component_has_current(kind: Kind) -> bool {
    kind != Kind::Ground
}

fn default_priority(kind: Kind, analysis: AnalysisKind) -> u8 {
    match analysis {
        AnalysisKind::Transient => match kind {
            Kind::Capacitor | Kind::Inductor => 0,
            Kind::Resistor | Kind::Voltmeter | Kind::Ammeter => 1,
            Kind::StepVoltage | Kind::Voltage | Kind::Current => 2,
            Kind::Ground => 3,
        },
        AnalysisKind::DcOperatingPoint => match kind {
            Kind::Resistor | Kind::Voltmeter | Kind::Ammeter => 0,
            Kind::Voltage
            | Kind::Current
            | Kind::StepVoltage
            | Kind::Capacitor
            | Kind::Inductor => 1,
            Kind::Ground => 2,
        },
    }
}

fn trace_values(snapshot: &Snapshot, component: usize, current: bool) -> Vec<(f64, f64)> {
    snapshot
        .history
        .iter()
        .filter_map(|sample| {
            let reading = sample.solution.readings.get(component)?;
            let value = if current {
                reading.current?
            } else {
                reading.voltage
            };
            Some((sample.time, value))
        })
        .collect()
}

fn trace_points(
    analysis: AnalysisKind,
    values: &[(f64, f64)],
    start: f64,
    end: f64,
    min: f64,
    max: f64,
    rect: egui::Rect,
) -> Vec<Pos2> {
    let samples = values.iter().map(|&(time, value)| {
        pos2(
            egui::lerp(rect.x_range(), normalize(time, start, end)),
            egui::lerp(rect.bottom()..=rect.top(), normalize(value, min, max)),
        )
    });
    match analysis {
        AnalysisKind::DcOperatingPoint => step_points(samples),
        AnalysisKind::Transient => samples.collect(),
    }
}

fn nearest_sample_index(
    values: &[(f64, f64)],
    start: f64,
    end: f64,
    rect: egui::Rect,
    pointer_x: f32,
) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    if values.len() == 1 {
        return Some(0);
    }
    let x_at = |index: usize| egui::lerp(rect.x_range(), normalize(values[index].0, start, end));
    let right = values.partition_point(|&(time, _)| {
        egui::lerp(rect.x_range(), normalize(time, start, end)) <= pointer_x
    });
    if right == 0 {
        return Some(0);
    }
    if right >= values.len() {
        return Some(values.len() - 1);
    }
    let left = right - 1;
    if (pointer_x - x_at(left)).abs() <= (x_at(right) - pointer_x).abs() {
        Some(left)
    } else {
        Some(right)
    }
}

fn format_cursor_readout(time: f64, value: f64, unit: &str, start: f64, end: f64) -> String {
    let time_text = if start != end && time_label(start) == time_label(end) {
        format!("{time} s")
    } else {
        time_label(time)
    };
    format!("At {time_text}: {}", metric_with_unit(value, unit))
}

#[derive(Default)]
pub struct TraceSelection {
    component: usize,
    current: bool,
}

impl TraceSelection {
    pub fn for_circuit(circuit: &Circuit, analysis: AnalysisKind) -> Self {
        let component = circuit
            .components
            .iter()
            .enumerate()
            .min_by_key(|(_, part)| default_priority(part.kind(), analysis))
            .map_or(0, |(index, _)| index);
        let current = analysis == AnalysisKind::Transient
            && circuit
                .components
                .get(component)
                .is_some_and(|part| part.kind() == Kind::Inductor);
        Self { component, current }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        workspace: egui::Rect,
        circuit: &Circuit,
        snapshot: &Snapshot,
    ) {
        if circuit.components.is_empty() {
            return;
        }
        self.component = self.component.min(circuit.components.len() - 1);
        let has_current = component_has_current(circuit.components[self.component].kind());
        if !has_current {
            self.current = false;
        }
        let name = |index: usize| {
            let component = &circuit.components[index];
            if component.label.is_empty() {
                format!("{} #{}", component.kind().name(), index + 1)
            } else {
                component.label.clone()
            }
        };
        let title = match snapshot.analysis {
            AnalysisKind::DcOperatingPoint => "DC operating-point samples",
            AnalysisKind::Transient => "Transient samples",
        };
        egui::Window::new(title)
            .id(egui::Id::new("trace-samples"))
            .default_pos(workspace.left_bottom() + vec2(12.0, -12.0))
            .pivot(Align2::LEFT_BOTTOM)
            .constrain_to(workspace)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let previous_component = self.component;
                    egui::ComboBox::from_id_salt("trace-component")
                        .selected_text(name(self.component))
                        .show_ui(ui, |ui| {
                            for index in 0..circuit.components.len() {
                                ui.selectable_value(&mut self.component, index, name(index));
                            }
                        });
                    if self.component != previous_component
                        && snapshot.analysis == AnalysisKind::Transient
                    {
                        match circuit.components[self.component].kind() {
                            Kind::Inductor => self.current = true,
                            Kind::Capacitor => self.current = false,
                            _ => {}
                        }
                    }
                    ui.selectable_value(&mut self.current, false, "Voltage");
                    ui.add_enabled_ui(has_current, |ui| {
                        ui.selectable_value(&mut self.current, true, "Current")
                            .on_disabled_hover_text(
                                "Current is undefined at the ground reference.",
                            );
                    });
                });
                let values = trace_values(snapshot, self.component, self.current);
                let Some(&(start, first)) = values.first() else {
                    ui.label("No retained samples for this reading.");
                    return;
                };
                let end = values.last().expect("nonempty trace").0;
                let (min, max) = values
                    .iter()
                    .fold((first, first), |(min, max), &(_, value)| {
                        (min.min(value), max.max(value))
                    });
                let unit = if self.current { "A" } else { "V" };
                ui.monospace(format!(
                    "{}–{} {unit}",
                    crate::app::display_metric(min),
                    crate::app::display_metric(max)
                ));
                let (response, painter) = ui.allocate_painter(
                    vec2(ui.available_width().max(10.0), 130.0),
                    egui::Sense::hover(),
                );
                let rect = response.rect.shrink(3.0);
                let points = trace_points(snapshot.analysis, &values, start, end, min, max, rect);
                let color = ui.visuals().selection.stroke.color;
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
                    StrokeKind::Inside,
                );
                if points.len() == 1 {
                    painter.circle_filled(points[0], 2.5, color);
                } else {
                    painter.add(egui::Shape::line(points, Stroke::new(1.6_f32, color)));
                }
                let font = FontId::monospace(11.0);
                let (start_label, end_label) = time_labels(start, end);
                painter.text(
                    rect.left_bottom() + vec2(4.0, -2.0),
                    Align2::LEFT_BOTTOM,
                    start_label,
                    font.clone(),
                    ui.visuals().text_color(),
                );
                painter.text(
                    rect.right_bottom() + vec2(-4.0, -2.0),
                    Align2::RIGHT_BOTTOM,
                    end_label,
                    font,
                    ui.visuals().text_color(),
                );
                if let Some(index) = response
                    .hover_pos()
                    .and_then(|pos| nearest_sample_index(&values, start, end, rect, pos.x))
                {
                    let (sample_time, sample_value) = values[index];
                    let sample_pos = pos2(
                        egui::lerp(rect.x_range(), normalize(sample_time, start, end)),
                        egui::lerp(
                            rect.bottom()..=rect.top(),
                            normalize(sample_value, min, max),
                        ),
                    );
                    painter.vline(
                        sample_pos.x,
                        rect.y_range(),
                        Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
                    );
                    painter.circle_filled(sample_pos, 3.0, color);
                    ui.monospace(format_cursor_readout(
                        sample_time,
                        sample_value,
                        unit,
                        start,
                        end,
                    ));
                } else {
                    ui.monospace("Hover over the plot to inspect a sample.");
                }
                let first_step = snapshot.history.front().expect("nonempty trace").step;
                let last_step = snapshot.history.back().expect("nonempty trace").step;
                let retained = snapshot.history.len();
                if (retained as u64) < snapshot.retained_count {
                    ui.label(format!(
                        "Retained steps {first_step}–{last_step} ({retained} of {} samples)",
                        snapshot.retained_count
                    ));
                } else {
                    ui.label(format!(
                        "Retained steps {first_step}–{last_step} ({retained} samples)"
                    ));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_preserve_small_timestep_and_speed_values() {
        for (timestep, speed) in [(1e-6, 0.005), (1e-3, 0.01), (0.1, 1.0), (1e-13, 1e-13)] {
            for mode in [Mode::Timed, Mode::Live] {
                let ctx = egui::Context::default();
                let mut sampling = Settings {
                    mode,
                    timestep,
                    speed,
                    ..Settings::default()
                };
                let mut selected = sampling.analysis;
                let mut selected_init = sampling.transient_init;
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        settings(
                            ui,
                            &mut sampling,
                            &mut selected,
                            &mut selected_init,
                            AnalysisKind::DcOperatingPoint,
                            AnalysisKind::DcOperatingPoint,
                            true,
                        )
                    });
                });
                let expected: Vec<(f64, &str)> = match mode {
                    Mode::Timed => vec![(timestep, " s")],
                    Mode::Live => vec![(timestep, " s"), (speed, " simulated s per real s")],
                };
                for (value, suffix) in expected {
                    assert!(
                        output.shapes.iter().any(|shape| {
                            matches!(&shape.shape, egui::Shape::Text(text)
                            if text.galley.job.text.strip_suffix(suffix)
                                .and_then(|number| number.parse::<f64>().ok()) == Some(value))
                        }),
                        "missing {value}{suffix}"
                    );
                }
                assert_eq!((sampling.timestep, sampling.speed), (timestep, speed));
            }
        }
    }

    #[test]
    fn settings_show_mode_relevant_controls_preserve_values_and_adapt_timestep_description() {
        let has_text = |output: &egui::FullOutput, needle: &str| {
            output.shapes.iter().any(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text.contains(needle)
                )
            })
        };

        let ctx = egui::Context::default();
        let mut sampling = Settings {
            mode: Mode::Timed,
            timestep: 2e-3,
            end: 0.5,
            save_from: 0.1,
            speed: 0.25,
            unlimited: false,
            analysis: AnalysisPreference::Auto,
            transient_init: TransientInitialization::Zero,
        };
        let mut selected = sampling.analysis;
        let mut selected_init = sampling.transient_init;

        // Timed + DC shows Timed controls, hides Live controls, and uses DC timestep text.
        let timed_dc = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected,
                    &mut selected_init,
                    AnalysisKind::DcOperatingPoint,
                    AnalysisKind::DcOperatingPoint,
                    true,
                )
            });
        });
        assert!(has_text(&timed_dc, "Auto (DC)"));
        assert!(has_text(&timed_dc, "DC Operating Point"));
        assert!(!has_text(&timed_dc, "Initialization"));
        assert!(has_text(&timed_dc, "End time"));
        assert!(has_text(&timed_dc, "Save results from"));
        assert!(!has_text(&timed_dc, "Live pacing"));
        assert!(!has_text(&timed_dc, "Target speed"));
        assert!(has_text(&timed_dc, "Interval between simulation samples"));

        // Switch to Live + Transient: Live controls appear, Timed controls hide, Timed values stay intact.
        sampling.mode = Mode::Live;
        let live_transient = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected,
                    &mut selected_init,
                    AnalysisKind::Transient,
                    AnalysisKind::Transient,
                    true,
                )
            });
        });
        assert!(has_text(&live_transient, "Auto (Transient)"));
        assert!(has_text(&live_transient, "Transient"));
        assert!(has_text(&live_transient, "Initialization"));
        assert!(has_text(&live_transient, "Start at zero"));
        assert!(has_text(&live_transient, "Live pacing"));
        assert!(has_text(&live_transient, "Target speed"));
        assert!(!has_text(&live_transient, "End time"));
        assert!(!has_text(&live_transient, "Save results from"));
        assert!(has_text(&live_transient, "Numerical integration timestep"));
        assert_eq!((sampling.end, sampling.save_from), (0.5, 0.1));

        // Switch back to Timed: Live values stay preserved.
        sampling.mode = Mode::Timed;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected,
                    &mut selected_init,
                    AnalysisKind::Transient,
                    AnalysisKind::Transient,
                    true,
                )
            });
        });
        assert_eq!((sampling.speed, sampling.unlimited), (0.25, false));
    }

    #[test]
    fn initialization_selector_visibility_preservation_and_tooltips() {
        let has_text = |output: &egui::FullOutput, needle: &str| {
            output.shapes.iter().any(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text.contains(needle)
                )
            })
        };

        assert!(TRANSIENT_INIT_TOOLTIP.contains("Start at zero"));
        assert!(TRANSIENT_INIT_TOOLTIP.contains("Start from DC operating point"));
        assert!(!analysis_preference_tooltip(
            AnalysisPreference::Transient,
            AnalysisKind::Transient
        )
        .contains("0 V"));

        let ctx = egui::Context::default();
        let mut sampling = Settings::default();
        let mut selected_analysis = AnalysisPreference::Auto;
        let mut selected_init = TransientInitialization::DcOperatingPoint;

        // Visible when Auto resolves to Transient.
        let auto_transient = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected_analysis,
                    &mut selected_init,
                    AnalysisKind::Transient,
                    AnalysisKind::Transient,
                    true,
                )
            });
        });
        assert!(has_text(&auto_transient, "Initialization"));
        assert!(has_text(&auto_transient, "Start from DC operating point"));

        // Hidden when DC Operating Point is selected, while keeping selected_init intact.
        selected_analysis = AnalysisPreference::DcOperatingPoint;
        let manual_dc = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected_analysis,
                    &mut selected_init,
                    AnalysisKind::Transient,
                    AnalysisKind::DcOperatingPoint,
                    true,
                )
            });
        });
        assert!(!has_text(&manual_dc, "Initialization"));
        assert_eq!(selected_init, TransientInitialization::DcOperatingPoint);

        // Visible again when manual Transient is selected even for a DC-only circuit.
        selected_analysis = AnalysisPreference::Transient;
        let manual_transient = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                settings(
                    ui,
                    &mut sampling,
                    &mut selected_analysis,
                    &mut selected_init,
                    AnalysisKind::DcOperatingPoint,
                    AnalysisKind::Transient,
                    false,
                )
            });
        });
        assert!(has_text(&manual_transient, "Initialization"));
        assert!(has_text(&manual_transient, "Start from DC operating point"));
    }

    #[test]
    fn plot_holds_previous_value_until_the_next_sample() {
        let samples = [pos2(1.0, 8.0), pos2(2.0, 8.0), pos2(4.0, 3.0)];
        assert_eq!(
            step_points(samples.into_iter()),
            [samples[0], samples[1], pos2(4.0, 8.0), samples[2]]
        );
        assert_eq!(step_points(samples[..1].iter().copied()), [samples[0]]);
    }

    #[test]
    fn transient_plot_uses_direct_segments_while_dc_steps() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(100.0, 100.0));
        let values = [(1.0, 0.0), (2.0, 10.0), (3.0, 0.0)];
        let transient = trace_points(AnalysisKind::Transient, &values, 1.0, 3.0, 0.0, 10.0, rect);
        let dc = trace_points(
            AnalysisKind::DcOperatingPoint,
            &values,
            1.0,
            3.0,
            0.0,
            10.0,
            rect,
        );
        assert_eq!(
            transient,
            [pos2(0.0, 100.0), pos2(50.0, 0.0), pos2(100.0, 100.0)]
        );
        assert_eq!(
            dc,
            [
                pos2(0.0, 100.0),
                pos2(50.0, 100.0),
                pos2(50.0, 0.0),
                pos2(100.0, 0.0),
                pos2(100.0, 100.0),
            ]
        );
    }

    #[test]
    fn adaptive_time_labels_cover_si_prefixes_and_zero() {
        assert_eq!(time_label(0.0), "0 s");
        assert_eq!(time_label(100e-9), "100 ns");
        assert_eq!(time_label(2.5e-6), "2.5 µs");
        assert_eq!(time_label(1e-3), "1 ms");
        assert_eq!(time_label(2.5e-3), "2.5 ms");
        assert_eq!(time_label(2.5), "2.5 s");
        assert_eq!(time_label(-5e-3), "-5 ms");
        assert_eq!(time_labels(1e-3, 2.5e-3), ("1 ms".into(), "2.5 ms".into()));
    }

    #[test]
    fn narrow_time_windows_keep_distinct_labels() {
        let (start, end) = time_labels(1.0000001, 1.0000002);
        assert_ne!(start, end);
        assert_eq!(
            (start.as_str(), end.as_str()),
            ("1.0000001 s", "1.0000002 s")
        );
        assert_eq!(time_labels(1.0, 1.0), ("1 s".into(), "1 s".into()));
        let (start, end) = time_labels(1.0000001e-3, 1.0000002e-3);
        assert_ne!(start, end);
    }

    fn completed_rc_snapshot(save_from: f64) -> Snapshot {
        use crate::simulation::{self, Run, State};
        use cirtam_core::persistence;
        use std::time::{Duration, Instant};

        let circuit =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let settings = simulation::Settings {
            timestep: 1e-3,
            end: 2.5e-3,
            save_from,
            ..simulation::Settings::default()
        };
        let analysis = settings.analysis.resolve(&circuit);
        let mut run = Run::start(circuit, analysis, &settings).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            run.poll();
            if run.snapshot.state == State::Completed {
                break;
            }
            assert!(Instant::now() < deadline, "transient run did not complete");
            std::thread::sleep(Duration::from_millis(1));
        }
        run.snapshot.clone()
    }

    #[test]
    fn reference_rc_timed_plot_uses_only_retained_samples() {
        for (save_from, expected_steps, expected_bounds) in [
            (
                0.0,
                vec![(1, 1e-3), (2, 2e-3), (3, 2.5e-3)],
                (0.9090909090909092, 2.129_083_038_173_947),
            ),
            (
                1.5e-3,
                vec![(2, 2e-3), (3, 2.5e-3)],
                (1.7355371900826447, 2.129_083_038_173_947),
            ),
        ] {
            let snapshot = completed_rc_snapshot(save_from);
            assert_eq!(snapshot.analysis, AnalysisKind::Transient);
            assert_eq!(
                snapshot
                    .history
                    .iter()
                    .map(|sample| (sample.step, sample.time))
                    .collect::<Vec<_>>(),
                expected_steps
            );

            let values = trace_values(&snapshot, 2, false);
            assert_eq!(values.len(), expected_steps.len());
            assert_eq!(values[0].0, expected_steps[0].1);
            assert!(values[0].0 > 0.0);
            let min = values
                .iter()
                .map(|&(_, value)| value)
                .fold(f64::MAX, f64::min);
            let max = values
                .iter()
                .map(|&(_, value)| value)
                .fold(f64::MIN, f64::max);
            assert!((min - expected_bounds.0).abs() < 1e-12);
            assert!((max - expected_bounds.1).abs() < 1e-12);

            let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(100.0, 50.0));
            let points = trace_points(
                snapshot.analysis,
                &values,
                values[0].0,
                values.last().unwrap().0,
                min,
                max,
                rect,
            );
            assert_eq!(points.len(), expected_steps.len());
        }
    }

    #[test]
    fn trace_points_handle_single_constant_negative_and_extreme_values() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(100.0, 50.0));
        let single = trace_points(
            AnalysisKind::Transient,
            &[(1.0, 5.0)],
            1.0,
            1.0,
            5.0,
            5.0,
            rect,
        );
        assert_eq!(single, [pos2(50.0, 25.0)]);

        let constant = trace_points(
            AnalysisKind::Transient,
            &[(1.0, 5.0), (2.0, 5.0), (3.0, 5.0)],
            1.0,
            3.0,
            5.0,
            5.0,
            rect,
        );
        assert!(constant.iter().all(|point| point.y == 25.0));

        let negative = trace_points(
            AnalysisKind::Transient,
            &[(1.0, -2.0), (2.0, -1.0)],
            1.0,
            2.0,
            -2.0,
            -1.0,
            rect,
        );
        assert_eq!(negative, [pos2(0.0, 50.0), pos2(100.0, 0.0)]);

        let extreme = trace_points(
            AnalysisKind::Transient,
            &[(1.0, f64::MAX), (2.0, -f64::MAX)],
            1.0,
            2.0,
            -f64::MAX,
            f64::MAX,
            rect,
        );
        assert!(extreme
            .iter()
            .all(|point| point.x.is_finite() && point.y.is_finite()));
    }

    fn saved_rc_snapshot(save_from: f64) -> (Circuit, Snapshot) {
        use crate::simulation::{self, Run, State};
        use cirtam_core::persistence;
        use std::time::{Duration, Instant};

        let circuit =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let settings = simulation::Settings {
            timestep: 1e-3,
            end: 2.5e-3,
            save_from,
            ..simulation::Settings::default()
        };
        let analysis = settings.analysis.resolve(&circuit);
        let mut run = Run::start(circuit.clone(), analysis, &settings).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            run.poll();
            if run.snapshot.state == State::Completed {
                break;
            }
            assert!(Instant::now() < deadline, "transient run did not complete");
            std::thread::sleep(Duration::from_millis(1));
        }
        (circuit, run.snapshot.clone())
    }

    #[test]
    fn default_trace_selection_prefers_relevant_component_and_flags_ground() {
        let rc = cirtam_core::persistence::decode(include_str!("../../../examples/rc-charge.crtm"))
            .unwrap();
        let selection = TraceSelection::for_circuit(&rc, AnalysisKind::Transient);
        assert_eq!(selection.component, 2);
        assert!(!selection.current);

        let mut dc_with_leading_ground = Circuit {
            components: vec![
                cirtam_core::circuit::Component::new(
                    Kind::Ground,
                    cirtam_core::circuit::Point(0, 0),
                ),
                cirtam_core::circuit::Component::new(
                    Kind::Voltage,
                    cirtam_core::circuit::Point(4, 0),
                ),
                cirtam_core::circuit::Component::new(
                    Kind::Resistor,
                    cirtam_core::circuit::Point(8, 0),
                ),
            ],
            ..Circuit::default()
        };
        dc_with_leading_ground.connections.terminals = vec![vec![0], vec![1, 2], vec![3, 4]];
        assert_eq!(
            TraceSelection::for_circuit(&dc_with_leading_ground, AnalysisKind::DcOperatingPoint)
                .component,
            2
        );

        let mut ground_only = Circuit {
            components: vec![cirtam_core::circuit::Component::new(
                Kind::Ground,
                cirtam_core::circuit::Point(0, 0),
            )],
            ..Circuit::default()
        };
        ground_only.connections.terminals = vec![vec![0]];
        assert_eq!(
            TraceSelection::for_circuit(&ground_only, AnalysisKind::DcOperatingPoint).component,
            0
        );

        for kind in Kind::ALL {
            assert_eq!(component_has_current(kind), kind != Kind::Ground);
        }
    }

    #[test]
    fn saved_rc_transient_current_traces_match_reference() {
        for (save_from, expected) in [
            (
                0.0,
                vec![
                    (1e-3, 10.0 / 1100.0),
                    (2e-3, 100.0 / 12_100.0),
                    (2.5e-3, (10.0 - 2.129_083_038_173_947) / 1000.0),
                ],
            ),
            (
                1.5e-3,
                vec![
                    (2e-3, 100.0 / 12_100.0),
                    (2.5e-3, (10.0 - 2.129_083_038_173_947) / 1000.0),
                ],
            ),
        ] {
            let (_circuit, snapshot) = saved_rc_snapshot(save_from);
            let capacitor_currents = trace_values(&snapshot, 2, true);
            assert_eq!(capacitor_currents.len(), expected.len());
            for ((time, actual), (expected_time, expected_current)) in
                capacitor_currents.iter().zip(&expected)
            {
                assert_eq!(*time, *expected_time);
                assert!((actual - expected_current).abs() < 1e-12);
            }

            let source_currents = trace_values(&snapshot, 0, true);
            assert_eq!(source_currents.len(), expected.len());
            for ((_, source_current), (_, expected_current)) in
                source_currents.iter().zip(&expected)
            {
                assert!((source_current + expected_current).abs() < 1e-12);
            }

            assert!(trace_values(&snapshot, 3, true).is_empty());
        }
    }

    #[test]
    fn nearest_sample_index_handles_non_uniform_steps_edges_and_singletons() {
        let rect = egui::Rect::from_min_size(pos2(10.0, 20.0), vec2(150.0, 100.0));
        let empty: [(f64, f64); 0] = [];
        assert_eq!(nearest_sample_index(&empty, 0.0, 1.0, rect, 50.0), None);
        assert_eq!(
            nearest_sample_index(&[(1e-3, 0.5)], 1e-3, 1e-3, rect, 12.0),
            Some(0)
        );

        let values = [(1e-3, 0.9), (2e-3, 1.7), (2.5e-3, 2.1)];
        assert_eq!(
            nearest_sample_index(&values, 1e-3, 2.5e-3, rect, 0.0),
            Some(0)
        );
        assert_eq!(
            nearest_sample_index(&values, 1e-3, 2.5e-3, rect, 10.0),
            Some(0)
        );
        assert_eq!(
            nearest_sample_index(&values, 1e-3, 2.5e-3, rect, 105.0),
            Some(1)
        );
        assert_eq!(
            nearest_sample_index(&values, 1e-3, 2.5e-3, rect, 140.0),
            Some(2)
        );
        assert_eq!(
            nearest_sample_index(&values, 1e-3, 2.5e-3, rect, 200.0),
            Some(2)
        );
    }

    #[test]
    fn cursor_readout_formats_si_units_signs_and_narrow_windows() {
        assert_eq!(
            format_cursor_readout(1e-3, 10.0 / 11.0, "V", 1e-3, 2.5e-3),
            "At 1 ms: 909.090909 mV"
        );
        assert_eq!(
            format_cursor_readout(1e-3, 10.0 / 1100.0, "A", 1e-3, 2.5e-3),
            "At 1 ms: 9.090909 mA"
        );
        assert_eq!(
            format_cursor_readout(1e-3, -10.0 / 1100.0, "A", 1e-3, 2.5e-3),
            "At 1 ms: -9.090909 mA"
        );
        assert_eq!(
            format_cursor_readout(1.0000001, 2.5, "V", 1.0000001, 1.0000002),
            "At 1.0000001 s: 2.5 V"
        );
    }

    #[test]
    fn inductor_trace_selection_prefers_current_supports_discharge_and_updates_tooltips() {
        use crate::simulation::{self, Run, State};
        use cirtam_core::circuit::{Component, ComponentParams, Point, Wire};
        use cirtam_core::topology::Connections;
        use std::time::{Duration, Instant};

        assert!(TRANSIENT_INIT_TOOLTIP.contains("inductors"));
        assert!(transient_initialization_tooltip(TransientInitialization::Zero).contains("0 A"));
        assert!(
            transient_initialization_tooltip(TransientInitialization::DcOperatingPoint)
                .contains("inductors")
        );
        assert!(
            analysis_preference_tooltip(AnalysisPreference::Auto, AnalysisKind::Transient)
                .contains("inductor")
        );
        assert!(analysis_preference_tooltip(
            AnalysisPreference::DcOperatingPoint,
            AnalysisKind::DcOperatingPoint
        )
        .contains("inductors"));

        // Reference Circuit C: StepVoltage (10 -> 0 V) -- 100 Ω -- 10 mH -- Ground.
        let mut src = Component::new(Kind::StepVoltage, Point(-6, 0));
        src.rotation = 1;
        src.params = ComponentParams::StepVoltage {
            initial_volts: 10.0,
            final_volts: 0.0,
            transition_seconds: 0.0,
        };
        let mut r = Component::new(Kind::Resistor, Point(0, -2));
        r.params = ComponentParams::Resistor {
            ohms: 100.0,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        let mut l = Component::new(Kind::Inductor, Point(6, 0));
        l.rotation = 1;
        l.label = "L1".into();
        let mut g = Component::new(Kind::Ground, Point(0, 6));
        g.rotation = 1;
        let circuit = Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
                wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
                ..Default::default()
            },
            components: vec![src, r, l, g],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        };

        // Initial trace prefers inductor Current in Transient and Voltage in DC.
        let mut transient_sel = TraceSelection::for_circuit(&circuit, AnalysisKind::Transient);
        assert_eq!(transient_sel.component, 2);
        assert!(transient_sel.current);
        let dc_sel = TraceSelection::for_circuit(&circuit, AnalysisKind::DcOperatingPoint);
        assert_eq!(dc_sel.component, 1);
        assert!(!dc_sel.current);

        // Run Reference Circuit C discharge and verify plot samples & hover readouts.
        let settings = simulation::Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            timestep: 10e-6,
            end: 50e-6,
            ..simulation::Settings::default()
        };
        let analysis = settings.analysis.resolve(&circuit);
        assert_eq!(analysis, AnalysisKind::Transient);
        let mut run = Run::start(circuit.clone(), analysis, &settings).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            run.poll();
            if run.snapshot.state == State::Completed {
                break;
            }
            assert!(Instant::now() < deadline, "RL discharge did not complete");
            std::thread::sleep(Duration::from_millis(1));
        }

        let current_values = trace_values(&run.snapshot, 2, true);
        let voltage_values = trace_values(&run.snapshot, 2, false);
        assert_eq!(current_values.len(), 5);
        assert!((current_values[0].0 - 10e-6).abs() < 1e-12);
        assert!((current_values[0].1 - 1.0 / 11.0).abs() < 1e-12);
        assert!((voltage_values[0].1 + 100.0 / 11.0).abs() < 1e-12);
        assert_eq!(
            format_cursor_readout(
                current_values[0].0,
                current_values[0].1,
                "A",
                current_values[0].0,
                current_values.last().unwrap().0,
            ),
            "At 10 µs: 90.909091 mA"
        );
        assert_eq!(
            format_cursor_readout(
                voltage_values[0].0,
                voltage_values[0].1,
                "V",
                voltage_values[0].0,
                voltage_values.last().unwrap().0,
            ),
            "At 10 µs: -9.090909 V"
        );

        // Manual switch to Voltage on the same inductor is preserved across plot frames.
        transient_sel.current = false;
        let ctx = egui::Context::default();
        let workspace = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            transient_sel.show(ctx, workspace, &circuit, &run.snapshot);
        });
        assert_eq!(transient_sel.component, 2);
        assert!(!transient_sel.current);

        // Reversed current polarity renders finite plot points and signed hover readout.
        let reversed_values = [(10e-6, -1.0 / 11.0), (20e-6, -10.0 / 121.0)];
        let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0));
        let rev_points = trace_points(
            AnalysisKind::Transient,
            &reversed_values,
            10e-6,
            20e-6,
            -1.0 / 11.0,
            -10.0 / 121.0,
            rect,
        );
        assert!(rev_points
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite()));
        assert_eq!(
            format_cursor_readout(10e-6, -1.0 / 11.0, "A", 10e-6, 20e-6),
            "At 10 µs: -90.909091 mA"
        );
    }

    #[test]
    fn mixed_rlc_plot_selection_defaults_inductor_to_current_and_capacitor_to_voltage() {
        use crate::simulation::{self, Run, State};
        use cirtam_core::circuit::{Component, ComponentParams, Point, Wire};
        use cirtam_core::topology::Connections;
        use std::time::{Duration, Instant};

        // V (10 V) -- R (100 Ω) -- (L1 || C1) -- Ground.
        let mut src = Component::new(Kind::Voltage, Point(-6, 0));
        src.rotation = 1;
        src.params = ComponentParams::Voltage { volts: 10.0 };
        let mut r = Component::new(Kind::Resistor, Point(0, -2));
        r.params = ComponentParams::Resistor {
            ohms: 100.0,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        let mut l = Component::new(Kind::Inductor, Point(6, 0));
        l.rotation = 1;
        l.label = "L1".into();
        let mut c = Component::new(Kind::Capacitor, Point(12, 0));
        c.rotation = 1;
        c.label = "C1".into();
        let mut g = Component::new(Kind::Ground, Point(0, 6));
        g.rotation = 1;
        let circuit = Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6, 7], vec![8]],
                wires: vec![[0, 2], [3, 4], [4, 6], [1, 8], [5, 8], [7, 8]],
                ..Default::default()
            },
            components: vec![src, r, l, c, g],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(6, -2), Point(12, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(6, 2), Point(0, 4)),
                Wire(Point(12, 2), Point(0, 4)),
            ],
        };

        let settings = simulation::Settings {
            timestep: 10e-6,
            end: 30e-6,
            ..simulation::Settings::default()
        };
        let mut run = Run::start(circuit.clone(), AnalysisKind::Transient, &settings).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            run.poll();
            if run.snapshot.state == State::Completed {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }

        // Starts on L1 (index 2) with Current selected.
        let mut sel = TraceSelection::for_circuit(&circuit, AnalysisKind::Transient);
        assert_eq!(sel.component, 2);
        assert!(sel.current);

        let ctx = egui::Context::default();
        let workspace = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let click_text = |sel: &mut TraceSelection, needle: &str| {
            let mut out = egui::FullOutput::default();
            for _ in 0..2 {
                out = ctx.run(egui::RawInput::default(), |ctx| {
                    sel.show(ctx, workspace, &circuit, &run.snapshot);
                });
            }
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == needle => {
                        Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {needle}"));
            for pressed in [true, false] {
                let _ = ctx.run(
                    egui::RawInput {
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ctx| sel.show(ctx, workspace, &circuit, &run.snapshot),
                );
            }
        };

        // Switch dropdown from L1 -> C1: defaults to Voltage.
        click_text(&mut sel, "L1");
        click_text(&mut sel, "C1");
        assert_eq!(sel.component, 3);
        assert!(!sel.current);

        // Manually toggle C1 to Current -> preserved across refresh frames.
        click_text(&mut sel, "Current");
        assert!(sel.current);
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                sel.show(ctx, workspace, &circuit, &run.snapshot);
            });
            assert_eq!(sel.component, 3);
            assert!(sel.current);
        }

        // Switch C1 -> L1: defaults to Current; manual toggle to Voltage stays preserved across refreshes.
        click_text(&mut sel, "C1");
        click_text(&mut sel, "L1");
        assert_eq!(sel.component, 2);
        assert!(sel.current);
        click_text(&mut sel, "Voltage");
        assert!(!sel.current);
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                sel.show(ctx, workspace, &circuit, &run.snapshot);
            });
            assert_eq!(sel.component, 2);
            assert!(!sel.current);
        }
    }
}
