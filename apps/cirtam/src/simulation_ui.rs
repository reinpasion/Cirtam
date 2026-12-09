use crate::simulation::{Analysis, Settings, Snapshot};
use cirtam_core::circuit::Circuit;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Stroke, StrokeKind};

pub fn settings(ui: &mut egui::Ui, settings: &mut Settings) {
    egui::Grid::new("simulation-settings")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Timestep");
            ui.add(
                egui::DragValue::new(&mut settings.timestep)
                    .speed(0.01)
                    .max_decimals(12)
                    .suffix(" s"),
            );
            ui.end_row();
            ui.label("Live pacing");
            ui.checkbox(&mut settings.unlimited, "As fast as possible");
            ui.end_row();
            ui.label("Target speed");
            ui.add_enabled(
                !settings.unlimited,
                egui::DragValue::new(&mut settings.speed)
                    .speed(0.1)
                    .suffix(" simulated s per real s"),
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

fn time_label(value: f64) -> String {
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
    format!("{} {}s", crate::app::display_number(value / scale), prefix)
}

fn time_labels(start: f64, end: f64) -> (String, String) {
    let (start_label, end_label) = (time_label(start), time_label(end));
    if start == end || start_label != end_label {
        return (start_label, end_label);
    }
    // Shortest round-trip decimals keep narrow offset windows distinguishable.
    (format!("{start} s"), format!("{end} s"))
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
    let scale = |value: f64, from: f64, to: f64| {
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
    };
    let samples = values.iter().map(|&(time, value)| {
        pos2(
            egui::lerp(rect.x_range(), scale(time, start, end)),
            egui::lerp(rect.bottom()..=rect.top(), scale(value, min, max)),
        )
    });
    match analysis {
        Analysis::Dc => step_points(samples),
        Analysis::Transient => samples.collect(),
    }
}

#[derive(Default)]
pub struct TraceSelection {
    component: usize,
    current: bool,
}

impl TraceSelection {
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
                    ui.selectable_value(&mut self.current, true, "Current");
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
}
