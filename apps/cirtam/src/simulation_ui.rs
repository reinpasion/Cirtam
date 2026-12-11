use crate::simulation::{Analysis, Settings, Snapshot};
use cirtam_core::circuit::{Circuit, Kind};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Stroke, StrokeKind};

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

pub fn settings(ui: &mut egui::Ui, settings: &mut Settings) {
    egui::Grid::new("simulation-settings")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Timestep");
            ui.add(settings_drag(&mut settings.timestep, " s"));
            ui.end_row();
            ui.label("Live pacing");
            ui.checkbox(&mut settings.unlimited, "As fast as possible");
            ui.end_row();
            ui.label("Target speed");
            ui.add_enabled(
                !settings.unlimited,
                settings_drag(&mut settings.speed, " simulated s per real s"),
            );
            ui.end_row();
        });
    ui.label("Timed runs may shorten the final step to reach the end time.");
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

fn metric_with_unit(value: f64, unit: &str) -> String {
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

fn default_priority(kind: Kind, analysis: Analysis) -> u8 {
    match analysis {
        Analysis::Transient => match kind {
            Kind::Capacitor => 0,
            Kind::Resistor | Kind::Voltmeter | Kind::Ammeter => 1,
            Kind::StepVoltage | Kind::Voltage | Kind::Current => 2,
            Kind::Ground => 3,
        },
        Analysis::Dc => match kind {
            Kind::Resistor | Kind::Voltmeter | Kind::Ammeter => 0,
            Kind::Voltage | Kind::Current | Kind::StepVoltage | Kind::Capacitor => 1,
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
    analysis: Analysis,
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
        Analysis::Dc => step_points(samples),
        Analysis::Transient => samples.collect(),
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
    pub fn for_circuit(circuit: &Circuit, analysis: Analysis) -> Self {
        let component = circuit
            .components
            .iter()
            .enumerate()
            .min_by_key(|(_, part)| default_priority(part.kind, analysis))
            .map_or(0, |(index, _)| index);
        Self {
            component,
            current: false,
        }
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
        let has_current = component_has_current(circuit.components[self.component].kind);
        if !has_current {
            self.current = false;
        }
        let name = |index: usize| {
            let component = &circuit.components[index];
            if component.label.is_empty() {
                format!("{} #{}", component.kind.name(), index + 1)
            } else {
                component.label.clone()
            }
        };
        let title = match snapshot.analysis {
            Analysis::Dc => "DC operating-point samples",
            Analysis::Transient => "Transient samples",
        };
        egui::Window::new(title)
            .id(egui::Id::new("trace-samples"))
            .default_pos(workspace.left_bottom() + vec2(12.0, -12.0))
            .pivot(Align2::LEFT_BOTTOM)
            .constrain_to(workspace)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("trace-component")
                        .selected_text(name(self.component))
                        .show_ui(ui, |ui| {
                            for index in 0..circuit.components.len() {
                                ui.selectable_value(&mut self.component, index, name(index));
                            }
                        });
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
            let ctx = egui::Context::default();
            let mut sampling = Settings {
                timestep,
                speed,
                ..Settings::default()
            };
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| settings(ui, &mut sampling));
            });
            for (value, suffix) in [(timestep, " s"), (speed, " simulated s per real s")] {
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
        let transient = trace_points(Analysis::Transient, &values, 1.0, 3.0, 0.0, 10.0, rect);
        let dc = trace_points(Analysis::Dc, &values, 1.0, 3.0, 0.0, 10.0, rect);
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
        use cirtam_core::circuit::{Component, Point, StepSettings, Wire};
        use std::time::{Duration, Instant};

        let mut source = Component::new(cirtam_core::circuit::Kind::StepVoltage, Point(-6, 0));
        source.rotation = 1;
        source.value = 0.0;
        source.step = Some(StepSettings {
            final_volts: 10.0,
            transition_seconds: 0.0,
        });
        let mut resistor = Component::new(cirtam_core::circuit::Kind::Resistor, Point(-1, -2));
        resistor.value = 1000.0;
        let mut capacitor = Component::new(cirtam_core::circuit::Kind::Capacitor, Point(4, 0));
        capacitor.rotation = 1;
        capacitor.value = 10e-6;
        let mut ground = Component::new(cirtam_core::circuit::Kind::Ground, Point(0, 6));
        ground.rotation = 1;
        let mut circuit = Circuit {
            connections: None,
            components: vec![source, resistor, capacitor, ground],
            wires: vec![
                Wire(Point(-6, -2), Point(-3, -2)),
                Wire(Point(1, -2), Point(4, -2)),
                Wire(Point(-6, 2), Point(-6, 4)),
                Wire(Point(-6, 4), Point(4, 4)),
                Wire(Point(4, 4), Point(4, 2)),
            ],
        };
        circuit.make_connections_explicit();
        let settings = simulation::Settings {
            timestep: 1e-3,
            end: 2.5e-3,
            save_from,
            ..simulation::Settings::default()
        };
        let mut run = Run::start(circuit, &settings).unwrap();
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
            assert_eq!(snapshot.analysis, Analysis::Transient);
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
        let single = trace_points(Analysis::Transient, &[(1.0, 5.0)], 1.0, 1.0, 5.0, 5.0, rect);
        assert_eq!(single, [pos2(50.0, 25.0)]);

        let constant = trace_points(
            Analysis::Transient,
            &[(1.0, 5.0), (2.0, 5.0), (3.0, 5.0)],
            1.0,
            3.0,
            5.0,
            5.0,
            rect,
        );
        assert!(constant.iter().all(|point| point.y == 25.0));

        let negative = trace_points(
            Analysis::Transient,
            &[(1.0, -2.0), (2.0, -1.0)],
            1.0,
            2.0,
            -2.0,
            -1.0,
            rect,
        );
        assert_eq!(negative, [pos2(0.0, 50.0), pos2(100.0, 0.0)]);

        let extreme = trace_points(
            Analysis::Transient,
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
        let mut run = Run::start(circuit.clone(), &settings).unwrap();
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
        let selection = TraceSelection::for_circuit(&rc, Analysis::Transient);
        assert_eq!(selection.component, 2);
        assert!(!selection.current);

        let dc_with_leading_ground = Circuit {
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
        assert_eq!(
            TraceSelection::for_circuit(&dc_with_leading_ground, Analysis::Dc).component,
            2
        );

        let ground_only = Circuit {
            components: vec![cirtam_core::circuit::Component::new(
                Kind::Ground,
                cirtam_core::circuit::Point(0, 0),
            )],
            ..Circuit::default()
        };
        assert_eq!(
            TraceSelection::for_circuit(&ground_only, Analysis::Dc).component,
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
}
