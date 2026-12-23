use crate::{
    simulation::{self, Run, Sample, Settings, StartError, State},
    simulation_ui,
    wiring::{self, Target, Transform},
};
use cirtam_core::analysis::{AnalysisKind, AnalysisPreference};
use cirtam_core::topology::Node;
use cirtam_core::transient::TransientInitialization;
use cirtam_core::{
    circuit::{Circuit, Component, ComponentParams, Kind, Point},
    diagnostics::{Diagnostic, Location, Severity},
    persistence::{self, CIRTAM_EXTENSION},
    solver::Solution,
};
use eframe::egui::{self, vec2, Key};
use std::{
    collections::{HashSet, VecDeque},
    io::Write,
    path::PathBuf,
    time::Duration,
};

const CIRCUIT_CLIPBOARD_MARKER: &str = "Cirtam circuit selection";
const INIT_FAILED_NOTICE: &str = "Transient DC initialization failed. See Diagnostics.";
const EDITOR_HISTORY_LIMIT: usize = 100;
/// Fraction of full strength for unavailable toolbar icons.
pub(crate) const DIM: f32 = 0.45;

mod toolbar;

fn item(label: &str, shortcut: &str) -> egui::Button<'static> {
    egui::Button::new(label.to_owned()).shortcut_text(egui::RichText::new(shortcut).monospace())
}

fn checked_menu_item(ui: &mut egui::Ui, label: &str, checked: bool) -> egui::Response {
    let mark = if checked { "✓" } else { "" };
    let response = ui.add(egui::Button::new(label).shortcut_text(mark));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), checked, label)
    });
    response
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Component(usize),
    Wire(usize),
    Node(Node),
}

#[derive(Clone, Copy)]
pub enum Tool {
    Select,
    Place { kind: Kind, rotation: u8 },
    Wire(Option<Target>),
}

pub enum Simulation {
    Design,
    Active(Run),
}

pub struct Details {
    index: usize,
    label: String,
    value: String,
    final_voltage: String,
    transition_time: String,
    power_rating: String,
    tolerance: String,
    focus_value: bool,
    error: Option<String>,
}

pub struct Editor {
    pub circuit: Circuit,
    pub selection: HashSet<Item>,
    pub tool: Tool,
    pub route_corners: Vec<Point>,
    clipboard: Option<(Circuit, ClipboardAction)>,
    simulation: Simulation,
    startup_diagnostics: Vec<Diagnostic>,
    sampling: Settings,
    trace: simulation_ui::TraceSelection,
    cpu: crate::telemetry::CpuUsage,
    last_solve: Option<(AnalysisKind, Duration)>,
    pub view: crate::canvas::View,
    pub notice: String,
    undo: VecDeque<Circuit>,
    redo: VecDeque<Circuit>,
    saved: Circuit,
    path: Option<PathBuf>,
    palette: Option<crate::palette::Search>,
    dynamic_search: bool,
    search: String,
    details: Option<Details>,
    pending: Option<FileAction>,
    allow_close: bool,
    settings_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipboardAction {
    Cut,
    Copy,
}

#[derive(Clone, Copy)]
enum FileAction {
    New,
    Open,
    Close,
}

impl Default for Editor {
    fn default() -> Self {
        let circuit = Circuit::default();
        Self {
            circuit: circuit.clone(),
            selection: HashSet::new(),
            tool: Tool::Select,
            simulation: Simulation::Design,
            startup_diagnostics: Vec::new(),
            sampling: Settings::default(),
            trace: simulation_ui::TraceSelection::default(),
            cpu: Default::default(),
            last_solve: None,
            view: Default::default(),
            notice: String::new(),
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            saved: circuit,
            route_corners: Vec::new(),
            clipboard: None,
            path: None,
            palette: None,
            dynamic_search: crate::load_dynamic_search(),
            search: String::new(),
            details: None,
            pending: None,
            allow_close: false,
            settings_open: false,
        }
    }
}

impl Editor {
    pub fn design(&self) -> bool {
        matches!(self.simulation, Simulation::Design)
    }

    fn routing(&self) -> bool {
        matches!(self.tool, Tool::Wire(Some(_)))
    }

    pub fn change(&mut self, edit: impl FnOnce(&mut Circuit)) {
        let old = self.circuit.clone();
        edit(&mut self.circuit);
        self.record_change(old);
    }

    pub fn try_change(
        &mut self,
        edit: impl FnOnce(&mut Circuit) -> Result<(), String>,
    ) -> Result<(), String> {
        let old = self.circuit.clone();
        if let Err(error) = edit(&mut self.circuit) {
            self.circuit = old;
            return Err(error);
        }
        self.record_change(old);
        Ok(())
    }

    fn clear_startup_diagnostics(&mut self) {
        self.startup_diagnostics.clear();
        if self.notice == INIT_FAILED_NOTICE {
            self.notice.clear();
        }
    }

    fn record_change(&mut self, old: Circuit) {
        if self.circuit != old {
            self.clear_startup_diagnostics();
            self.view.last_value_click = None;
            Self::push_snapshot(&mut self.undo, old);
            self.redo.clear();
        }
    }

    fn push_snapshot(history: &mut VecDeque<Circuit>, circuit: Circuit) {
        if history.len() == EDITOR_HISTORY_LIMIT {
            history.pop_front();
        }
        history.push_back(circuit);
    }

    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(circuit) = from.pop_back() {
            Self::push_snapshot(to, std::mem::replace(&mut self.circuit, circuit));
            self.clear_interaction();
        }
    }

    fn clear_interaction(&mut self) {
        self.clear_startup_diagnostics();
        self.selection.clear();
        self.tool = Tool::Select;
        self.route_corners.clear();
        self.details = None;
        self.view.drag = None;
        self.view.last_value_click = None;
        self.palette = None;
    }

    fn delete(&mut self) {
        let selection = std::mem::take(&mut self.selection);
        match self.try_change(|c| wiring::delete(c, &selection)) {
            Ok(()) => self.details = None,
            Err(error) => {
                self.selection = selection;
                self.notice = error;
            }
        }
    }

    fn orient(&mut self, transform: Transform) {
        if let Tool::Place { rotation, .. } = &mut self.tool {
            *rotation = transform.rotation(*rotation);
            self.view.request_focus = true;
            return;
        }
        match wiring::transformed(&self.circuit, &self.selection, transform) {
            Ok(transformed) => self.change(|c| *c = transformed),
            Err(error) => self.notice = error,
        }
    }

    pub(crate) fn auto_resolved_analysis(&self) -> AnalysisKind {
        AnalysisPreference::Auto.resolve(&self.circuit)
    }

    pub(crate) fn resolved_analysis(&self) -> AnalysisKind {
        self.sampling.analysis.resolve(&self.circuit)
    }

    pub(crate) fn can_change_analysis(&self) -> bool {
        !self
            .active_run()
            .is_some_and(|run| matches!(run.snapshot.state, State::Running | State::Paused))
    }

    pub(crate) fn set_analysis_preference(&mut self, preference: AnalysisPreference) -> bool {
        if !self.can_change_analysis() || self.sampling.analysis == preference {
            return false;
        }
        self.sampling.analysis = preference;
        self.clear_startup_diagnostics();
        // Clear finished simulation results and timing without touching schematic, undo, or unsaved state.
        if !self.design() {
            self.simulation = Simulation::Design;
            self.trace = simulation_ui::TraceSelection::default();
            self.details = None;
        }
        self.last_solve = None;
        true
    }

    pub(crate) fn set_transient_initialization(&mut self, init: TransientInitialization) -> bool {
        if !self.can_change_analysis() || self.sampling.transient_init == init {
            return false;
        }
        self.sampling.transient_init = init;
        self.clear_startup_diagnostics();
        if !self.design() {
            self.simulation = Simulation::Design;
            self.trace = simulation_ui::TraceSelection::default();
            self.details = None;
        }
        self.last_solve = None;
        true
    }

    fn run(&mut self) {
        if let Simulation::Active(run) = &mut self.simulation {
            run.resume();
            return;
        }
        if self.routing() {
            self.notice = "Finish the wire or press Esc to cancel before running.".into();
            return;
        }
        let analysis = self.resolved_analysis();
        match Run::start(self.circuit.clone(), analysis, &self.sampling) {
            Ok(run) => {
                self.clear_interaction();
                self.notice.clear();
                self.trace = simulation_ui::TraceSelection::for_circuit(
                    &self.circuit,
                    run.snapshot.analysis,
                );
                if self
                    .last_solve
                    .is_some_and(|(analysis, _)| analysis != run.snapshot.analysis)
                {
                    self.last_solve = None;
                }
                self.simulation = Simulation::Active(run);
            }
            Err(StartError::Settings(error)) => {
                self.startup_diagnostics.clear();
                self.notice = error;
            }
            Err(StartError::Initialization(diagnostics)) => {
                self.startup_diagnostics = diagnostics;
                self.notice = INIT_FAILED_NOTICE.into();
            }
        }
    }

    fn poll_run(&mut self) {
        if let Simulation::Active(run) = &mut self.simulation {
            run.poll();
            if let Some(duration) = run.snapshot.solve_duration {
                self.last_solve = Some((run.snapshot.analysis, duration));
            }
        }
    }

    fn active_run(&self) -> Option<&Run> {
        match &self.simulation {
            Simulation::Active(run) => Some(run),
            Simulation::Design => None,
        }
    }

    pub(crate) fn latest_sample(&self) -> Option<&Sample> {
        self.active_run()?.snapshot.latest.as_ref()
    }

    pub fn solution(&self) -> Option<&Solution> {
        Some(&self.latest_sample()?.solution)
    }

    pub fn current_diagnostics(&self) -> &[Diagnostic] {
        match &self.simulation {
            Simulation::Active(run) => run.snapshot.diagnostics.as_slice(),
            Simulation::Design => self.startup_diagnostics.as_slice(),
        }
    }

    fn stop(&mut self) {
        if !self.design() {
            self.simulation = Simulation::Design;
            self.clear_interaction();
        }
        self.notice.clear();
    }

    pub fn open_details(&mut self, index: usize, focus_value: bool) {
        let c = self
            .latest_sample()
            .map_or(&self.circuit.components[index], |sample| {
                &sample.circuit.components[index]
            });
        let (value, final_voltage, transition_time, power_rating, tolerance) = match c.params {
            ComponentParams::Resistor {
                ohms,
                tolerance_percent,
                power_watts,
                ..
            } => (
                ohms.to_string(),
                String::new(),
                String::new(),
                power_watts.map(|v| v.to_string()).unwrap_or_default(),
                tolerance_percent.map(|v| v.to_string()).unwrap_or_default(),
            ),
            ComponentParams::Capacitor { farads } => (
                farads.to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
            ComponentParams::Voltage { volts } => (
                volts.to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
            ComponentParams::StepVoltage {
                initial_volts,
                final_volts,
                transition_seconds,
            } => (
                initial_volts.to_string(),
                final_volts.to_string(),
                transition_seconds.to_string(),
                String::new(),
                String::new(),
            ),
            ComponentParams::Current { amperes } => (
                amperes.to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
            ComponentParams::Ground {}
            | ComponentParams::Voltmeter {}
            | ComponentParams::Ammeter {} => (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
        };
        self.details = Some(Details {
            index,
            label: c.label.clone(),
            value,
            final_voltage,
            transition_time,
            power_rating,
            tolerance,
            focus_value,
            error: None,
        });
    }

    fn details_window(&mut self, ctx: &egui::Context) {
        let Some(mut details) = self.details.take() else {
            return;
        };
        let c = &self.circuit.components[details.index];
        let kind = c.kind();
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let mut queue_source = false;
        egui::Window::new(kind.name())
            .id(egui::Id::new("component-details"))
            .default_pos(ctx.available_rect().right_top() + egui::vec2(-295.0, 24.0))
            .open(&mut open)
            .collapsible(false)
            .default_width(2.0 * DETAIL_COLUMN + 24.0)
            .show(ctx, |ui| {
                if self.design() {
                    egui::Grid::new("details-label").min_col_width(DETAIL_COLUMN).show(ui, |ui| {
                        ui.label("Label");
                        ui.text_edit_singleline(&mut details.label);
                        ui.end_row();
                    });
                    if kind == Kind::StepVoltage {
                        egui::Grid::new("details-step").min_col_width(DETAIL_COLUMN).show(ui, |ui| {
                        for (label, field, unit) in [
                            ("Initial voltage", &mut details.value, "V"),
                            ("Final voltage", &mut details.final_voltage, "V"),
                            ("Transition time", &mut details.transition_time, "s"),
                        ] {
                            ui.label(label);
                            ui.horizontal(|ui| {
                                let input = ui.add(
                                    egui::TextEdit::singleline(field)
                                        .font(egui::TextStyle::Monospace),
                                );
                                if details.focus_value && label == "Initial voltage" {
                                    input.request_focus();
                                    details.focus_value = false;
                                }
                                apply |=
                                    input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                ui.monospace(unit);
                            });
                            ui.end_row();
                        }
                        });
                        ui.label(
                            "The source changes linearly from the initial to the final voltage.",
                        );
                    } else if let Some(unit) = kind.unit() {
                        egui::Grid::new("details-value").min_col_width(DETAIL_COLUMN).show(ui, |ui| {
                            ui.label(if kind == Kind::Capacitor { "Capacitance" } else { "Value" });
                            ui.horizontal(|ui| {
                            let input = ui.add(
                                egui::TextEdit::singleline(&mut details.value)
                                    .font(egui::TextStyle::Monospace),
                            );
                            if details.focus_value {
                                input.request_focus();
                                details.focus_value = false;
                            }
                            apply |= input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                            ui.monospace(unit);
                            });
                            ui.end_row();
                        });
                    }
                    if kind == Kind::Resistor {
                        egui::Grid::new("details-rating").min_col_width(DETAIL_COLUMN).show(ui, |ui| {
                        for (label, field, unit) in [
                            ("Power rating", &mut details.power_rating, "W"),
                            ("Tolerance", &mut details.tolerance, "±%"),
                        ] {
                            ui.label(label);
                            ui.horizontal(|ui| {
                                let input = ui.add(
                                    egui::TextEdit::singleline(field)
                                        .hint_text("Unspecified")
                                        .font(egui::TextStyle::Monospace),
                                );
                                apply |=
                                    input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                ui.monospace(unit);
                            });
                            ui.end_row();
                        }
                        });
                        ui.label("Changing nominal resistance or tolerance samples a new actual resistance.");
                    }
                    ui.horizontal(|ui| {
                        apply |= ui.button("Apply").clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                    if let Some(error) = &details.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                } else {
                    if self.active_run().is_some_and(Run::can_edit_sources) && simulation::is_live_source(kind) {
                        ui.horizontal(|ui| {
                            ui.label("Live source value");
                            ui.add(egui::TextEdit::singleline(&mut details.value).desired_width(90.0));
                            ui.label(kind.unit().unwrap_or(""));
                        });
                        queue_source = ui.button("Queue for next step").clicked();
                        if let Some(error) = &details.error {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                    let failed = self.active_run().is_some_and(|run| run.snapshot.state == State::Failed);
                    let analysis = self
                        .active_run()
                        .map_or_else(|| self.resolved_analysis(), |run| run.snapshot.analysis);
                    let Some(sample) = self.latest_sample() else {
                        ui.label(match (failed, analysis) {
                            (true, AnalysisKind::DcOperatingPoint) => {
                                "DC solve failed before the first reading. See Diagnostics."
                            }
                            (false, AnalysisKind::DcOperatingPoint) => "Waiting for a DC reading.",
                            (true, AnalysisKind::Transient) => {
                                "Transient step failed before the first reading. See Diagnostics."
                            }
                            (false, AnalysisKind::Transient) => "Waiting for a transient reading.",
                        });
                        return;
                    };
                    let c = &sample.circuit.components[details.index];
                    let solution = &sample.solution;
                    let label = if failed { "Last good reading" } else { "Reading" };
                    ui.monospace(format!("{label} at {:.9} s", sample.time));
                    if let Some(value) = c.params.live_dc_source_value() {
                        ui.label(format!("Applied source value  {} {}", display_metric(value), kind.unit().unwrap_or("")));
                    }
                    if !c.label.is_empty() {
                        ui.label(&c.label);
                    }
                    let reading = solution.readings[details.index];
                    detail_row(ui, "Voltage", format!("{} V", display_number(reading.voltage)));
                    if let Some(current) = reading.current {
                        detail_row(ui, "Current", format!("{} A", display_number(current)));
                        let power = reading.power().expect("current implies defined power");
                        let label = match (analysis, kind == Kind::Resistor) {
                            (AnalysisKind::DcOperatingPoint, true) => "DC dissipation",
                            (AnalysisKind::DcOperatingPoint, false) => "DC power",
                            (AnalysisKind::Transient, true) => "Transient dissipation",
                            (AnalysisKind::Transient, false) => "Transient power",
                        };
                        let value = if power.is_finite() {
                            format!("{} W", display_number(power))
                        } else {
                            "Out of range".into()
                        };
                        detail_row(ui, label, value)
                        .on_hover_text("Positive power is absorbed. Negative power is delivered.");
                        if let Some(power) = reading.resistor_power {
                            show_resistor_results(ui, c, power);
                        }
                        ui.label("Positive current flows from terminal 1 to terminal 2.");
                    } else {
                        ui.label("Current and power are undefined at the ground reference.");
                    }
                }
                match kind {
                    Kind::Voltmeter => {
                        ui.label("Ideal open circuit. Place across two nodes.");
                    }
                    Kind::Ammeter => {
                        ui.label("Ideal 0 V drop. Insert in series.");
                    }
                    _ => {}
                }
            });
        if open && !cancel {
            if apply {
                self.apply_details(&mut details);
            }
            if queue_source {
                if let Some(run) = self.active_run() {
                    match kind
                        .parse_value(&details.value)
                        .and_then(|value| run.queue_source(details.index, value))
                    {
                        Ok(()) => {
                            details.error = None;
                            self.notice = "Live source edit queued.".into();
                        }
                        Err(error) => details.error = Some(error),
                    }
                }
            }
            self.details = Some(details);
        }
    }

    fn apply_details(&mut self, details: &mut Details) {
        let component = &self.circuit.components[details.index];
        let kind = component.kind();
        let candidate = (|| -> Result<Component, String> {
            let mut updated = component.clone();
            updated.label.clone_from(&details.label);
            match updated.params {
                ComponentParams::StepVoltage { .. } => {
                    let initial_volts = kind.parse_value(&details.value)?;
                    let final_volts = kind.parse_value(&details.final_voltage)?;
                    let transition_seconds =
                        cirtam_core::circuit::parse_seconds(&details.transition_time)?;
                    updated.params = ComponentParams::StepVoltage {
                        initial_volts,
                        final_volts,
                        transition_seconds,
                    };
                }
                ComponentParams::Resistor { .. } => {
                    let ohms = kind.parse_value(&details.value)?;
                    let power_watts = optional_rating(&details.power_rating, "Power rating")?;
                    let tolerance_percent = optional_rating(&details.tolerance, "Tolerance")?;
                    crate::resistance::edit_resistor(
                        &mut updated,
                        ohms,
                        power_watts,
                        tolerance_percent,
                    )?;
                }
                ComponentParams::Capacitor { .. } => {
                    updated.params = ComponentParams::Capacitor {
                        farads: kind.parse_value(&details.value)?,
                    };
                }
                ComponentParams::Voltage { .. } => {
                    updated.params = ComponentParams::Voltage {
                        volts: kind.parse_value(&details.value)?,
                    };
                }
                ComponentParams::Current { .. } => {
                    updated.params = ComponentParams::Current {
                        amperes: kind.parse_value(&details.value)?,
                    };
                }
                ComponentParams::Ground {}
                | ComponentParams::Voltmeter {}
                | ComponentParams::Ammeter {} => {}
            }
            updated.validate_values().map_err(|error| {
                if matches!(
                    updated.params,
                    ComponentParams::Resistor {
                        actual_ohms: Some(_),
                        ..
                    }
                ) {
                    format!("{error} Change the nominal resistance or tolerance to replace or clear the stored sample.")
                } else {
                    error
                }
            })?;
            Ok(updated)
        })();
        match candidate {
            Ok(updated) => {
                self.change(|circuit| circuit.components[details.index] = updated);
                details.error = None;
            }
            Err(error) => details.error = Some(error),
        }
    }

    fn save(&mut self, save_as: bool) -> bool {
        let text = match persistence::encode(&self.circuit) {
            Ok(text) => text,
            Err(error) => {
                self.notice = format!("Save failed. {error}");
                return false;
            }
        };
        let path = if save_as || self.path.is_none() {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("Cirtam circuit", &[CIRTAM_EXTENSION])
                .set_file_name("untitled.crtm")
                .save_file()
            else {
                return false;
            };
            if path.extension().is_none() {
                path.set_extension(CIRTAM_EXTENSION);
            }
            path
        } else {
            self.path.clone().unwrap()
        };
        match write_save(&path, &text) {
            Ok(()) => {
                self.notice = format!("Saved {}", path.display());
                self.path = Some(path);
                self.saved = self.circuit.clone();
                true
            }
            Err(error) => {
                self.notice = format!("Save failed. {error}");
                false
            }
        }
    }

    fn file_action(&mut self, action: FileAction) {
        if self.saved != self.circuit {
            self.pending = Some(action);
        } else {
            self.execute_file_action(action);
        }
    }

    fn execute_file_action(&mut self, action: FileAction) {
        let path = match action {
            FileAction::Close => return,
            FileAction::New => None,
            FileAction::Open => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("Cirtam circuit", &[CIRTAM_EXTENSION])
                    .pick_file()
                else {
                    return;
                };
                Some(path)
            }
        };
        self.load_document(path);
    }

    fn load_document(&mut self, path: Option<PathBuf>) {
        let circuit = if let Some(path) = &path {
            match std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|text| persistence::decode(&text))
            {
                Ok(circuit) => circuit,
                Err(error) => {
                    self.notice = format!("Open failed. {error}");
                    return;
                }
            }
        } else {
            Circuit::default()
        };
        self.saved = circuit.clone();
        self.circuit = circuit;
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.sampling.analysis = AnalysisPreference::Auto;
        self.sampling.transient_init = TransientInitialization::Zero;
        self.last_solve = None;
        self.clear_interaction();
        self.view = Default::default();
        self.notice.clear();
    }

    fn place(&mut self, kind: Kind) {
        self.tool = Tool::Place {
            kind,
            rotation: if kind == Kind::Ground { 1 } else { 0 },
        };
        self.view.request_focus = true;
    }

    fn activate(&mut self, action: crate::palette::Action) {
        use crate::palette::Action;
        match action {
            Action::Select => self.tool = Tool::Select,
            Action::Wire => self.tool = Tool::Wire(None),
            Action::Run => self.run(),
            Action::Stop => self.stop(),
            Action::Place(kind) => self.place(kind),
        }
    }

    fn can_orient(&self) -> bool {
        matches!(self.tool, Tool::Place { .. })
            || self
                .selection
                .iter()
                .any(|item| matches!(item, Item::Component(_) | Item::Wire(_)))
    }

    fn other_keyboard_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| {
            memory
                .focused()
                .is_some_and(|id| Some(id) != self.view.focus_id)
        })
    }

    fn canvas_keys(&mut self, ctx: &egui::Context, over_canvas: bool) {
        if self.dynamic_search
            && over_canvas
            && self.palette.is_none()
            && !self.other_keyboard_focus(ctx)
        {
            let starts_search = ctx.input(|input| {
                !input.modifiers.command
                    && !input.key_pressed(Key::Escape)
                    && !(self.design() && self.can_orient() && input.key_pressed(Key::R))
                    && !self
                        .selection
                        .iter()
                        .any(|item| matches!(item, Item::Component(_)))
                    && !matches!(self.tool, Tool::Place { .. })
                    && input
                        .events
                        .iter()
                        .find_map(|event| match event {
                            egui::Event::Text(text) => text.chars().next(),
                            _ => None,
                        })
                        .is_some_and(char::is_alphabetic)
            });
            if starts_search {
                self.palette = Some(crate::palette::Search::new());
            }
        }
        if self.palette.is_none() {
            self.shortcuts(ctx);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.other_keyboard_focus(ctx)
            || self.pending.is_some()
            || matches!(self.view.drag, Some(crate::canvas::Drag::Segment { .. }))
            || ctx.memory(|memory| memory.any_popup_open())
        {
            return;
        }
        let pressed = |key| {
            ctx.input(|i| i.events.iter().any(|event|
            matches!(event, egui::Event::Key { key: event_key, pressed: true, repeat: false, .. } if *event_key == key)))
        };
        if pressed(Key::Space) {
            self.run();
        }
        if pressed(Key::Escape) {
            if matches!(self.tool, Tool::Wire(_)) && self.design() {
                self.tool = Tool::Select;
                self.route_corners.clear();
                self.notice.clear();
            } else if self.design() {
                self.clear_interaction();
            } else {
                self.stop();
            }
        }
        if !self.design() || self.routing() {
            return;
        }
        let modifiers = ctx.input(|i| i.modifiers);
        if !self.dynamic_search
            && !modifiers.command
            && pressed(Key::W)
            && !matches!(self.tool, Tool::Wire(_))
        {
            self.tool = Tool::Wire(None);
        }
        if pressed(Key::R) && self.can_orient() {
            self.orient(Transform::Rotate);
        }
        if pressed(Key::Delete) {
            self.delete();
        }
        let modifiers = ctx.input(|i| i.modifiers);
        let (copy_event, paste_event) = ctx.input(|i| (
            i.events.iter().any(|event| matches!(event, egui::Event::Copy)),
            i.events.iter().any(|event| matches!(event, egui::Event::Paste(text) if text == CIRCUIT_CLIPBOARD_MARKER)),
        ));
        if copy_event || (modifiers.command && pressed(Key::C)) {
            self.copy_selection(ctx, ClipboardAction::Copy);
        }
        if paste_event || (modifiers.command && pressed(Key::V)) {
            self.paste();
        }
        if let Some(save_as) = ctx.input(|i| save_shortcut(&i.events)) {
            self.save(save_as);
        }
        let (cut, wire, history_z, history_y) = ctx.input(|input| {
            let mut cut = false;
            let mut wire = false;
            let mut history_z = None;
            let mut history_y = false;
            for event in &input.events {
                cut |= matches!(event, egui::Event::Cut);
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    if modifiers.command {
                        match key {
                            Key::X if !modifiers.shift && !modifiers.alt => cut = true,
                            Key::W if modifiers.shift && !modifiers.alt => wire = true,
                            Key::Z => {
                                history_z.get_or_insert(modifiers.shift);
                            }
                            Key::Y => history_y = true,
                            _ => {}
                        }
                    }
                }
            }
            (cut, wire, history_z, history_y)
        });
        if cut {
            self.copy_selection(ctx, ClipboardAction::Cut);
        }
        if wire && !matches!(self.tool, Tool::Wire(_)) {
            self.tool = Tool::Wire(None);
        }
        if let Some(redo) = history_z {
            self.history(redo);
        }
        if history_y {
            self.history(true);
        }
        if modifiers.command && pressed(Key::O) {
            self.file_action(FileAction::Open);
        }
    }

    fn top(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu-bar").show(ctx, |ui| {
            let hover_fill = if ui.visuals().dark_mode {
                egui::Color32::from_white_alpha(14)
            } else {
                egui::Color32::from_black_alpha(12)
            };
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
            ui.spacing_mut().button_padding = egui::vec2(8.0, 2.0);
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            widgets.inactive.bg_stroke = egui::Stroke::NONE;
            widgets.hovered.weak_bg_fill = hover_fill;
            widgets.hovered.bg_stroke = egui::Stroke::NONE;
            widgets.active.weak_bg_fill = hover_fill;
            widgets.active.bg_stroke = egui::Stroke::NONE;
            widgets.open.weak_bg_fill = hover_fill;
            widgets.open.bg_stroke = egui::Stroke::NONE;
            ui.horizontal(|ui| {
                ui.strong("Cirtam");
                ui.menu_button("File", |ui| {
                    ui.add_enabled_ui(self.design() && !self.routing(), |ui| {
                        if ui.button("New").clicked() { self.file_action(FileAction::New); ui.close_menu(); }
                        if ui.add(item("Open", "Ctrl+O")).clicked() { self.file_action(FileAction::Open); ui.close_menu(); }
                        if ui.add(item("Save", "Ctrl+S")).clicked() { self.save(false); ui.close_menu(); }
                        if ui.add(item("Save As", "Ctrl+Shift+S")).clicked() { self.save(true); ui.close_menu(); }
                    });
                });
                ui.menu_button("Edit", |ui| {
                    ui.add_enabled_ui(self.design() && !self.routing(), |ui| {
                        if ui.add_enabled(!self.undo.is_empty(), item("Undo", "Ctrl+Z")).clicked() { self.history(false); ui.close_menu(); }
                        if ui.add_enabled(!self.redo.is_empty(), item("Redo", "Ctrl+Shift+Z")).clicked() { self.history(true); ui.close_menu(); }
                        ui.separator();
                        let copyable = self.selection.iter().any(|item| !matches!(item, Item::Node(_)));
                        if ui.add_enabled(copyable, item("Cut", "Ctrl+X")).clicked() { self.copy_selection(ui.ctx(), ClipboardAction::Cut); ui.close_menu(); }
                        if ui.add_enabled(copyable, item("Copy", "Ctrl+C")).clicked() { self.copy_selection(ui.ctx(), ClipboardAction::Copy); ui.close_menu(); }
                        if ui.add_enabled(self.clipboard.is_some(), item("Paste", "Ctrl+V")).clicked() { self.paste(); ui.close_menu(); }
                        if ui.add_enabled(!self.selection.is_empty(), item("Delete", "Del")).clicked() { self.delete(); ui.close_menu(); }
                        if let Some(&Item::Node(node)) = self.selection.iter().next().filter(|_| self.selection.len() == 1) {
                            if ui.button("Simplify bend").on_hover_text("Treat two segments as one wire and keep the bend in place").clicked() {
                                let mut simplified = self.circuit.clone();
                                if wiring::simplify(&mut simplified, node) {
                                    self.change(|c| *c = simplified);
                                    self.selection.clear();
                                    self.notice.clear();
                                } else {
                                    self.notice = "Simplify requires exactly two wire segments and no component terminal at the node.".into();
                                }
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        ui.add_enabled_ui(self.can_orient(), |ui| {
                            if ui.add(item("Rotate", "R")).clicked() { self.orient(Transform::Rotate); ui.close_menu(); }
                            ui.menu_button("Mirror", |ui| {
                                if ui.button("Horizontal (left ↔ right)").clicked() { self.orient(Transform::MirrorHorizontal); ui.close_menu(); }
                                if ui.button("Vertical (up ↔ down)").clicked() { self.orient(Transform::MirrorVertical); ui.close_menu(); }
                            });
                        });
                    });
                });
                ui.menu_button("View", |ui| {
                    if ui.button("Zoom In").clicked() { self.view.zoom_by(1.2); ui.close_menu(); }
                    if ui.button("Zoom Out").clicked() { self.view.zoom_by(1.0 / 1.2); ui.close_menu(); }
                    if ui.button("Reset Zoom").clicked() { self.view.reset_zoom(); ui.close_menu(); }
                });
                ui.menu_button("Simulation", |ui| {
                    let paused = self.active_run().is_some_and(|run| run.snapshot.state == State::Paused);
                    if ui.add_enabled(self.design() || paused, item(if paused { "Resume" } else { "Run" }, "Space")).clicked() { self.run(); ui.close_menu(); }
                    if let Simulation::Active(run) = &mut self.simulation {
                        if ui.add_enabled(run.snapshot.state == State::Running && !run.pause_pending, egui::Button::new("Pause")).clicked() { run.pause(); ui.close_menu(); }
                    }
                    if ui.add_enabled(!self.design(), item("Stop", "Esc")).clicked() { self.stop(); ui.close_menu(); }
                    ui.separator();
                    let auto_resolved = self.auto_resolved_analysis();
                    ui.label(egui::RichText::new("Analysis").weak());
                    ui.add_enabled_ui(self.can_change_analysis(), |ui| {
                        for preference in simulation_ui::ANALYSIS_OPTIONS {
                            let label = simulation_ui::analysis_preference_label(preference, auto_resolved);
                            let tip = simulation_ui::analysis_preference_tooltip(preference, auto_resolved);
                            let response = checked_menu_item(ui, label, self.sampling.analysis == preference)
                                .on_hover_text(tip)
                                .on_disabled_hover_text(simulation_ui::ACTIVE_RUN_ANALYSIS_BLOCKED_TIP);
                            if response.clicked() {
                                self.set_analysis_preference(preference);
                                ui.close_menu();
                            }
                        }
                    });
                    let displayed_analysis = self
                        .active_run()
                        .map_or_else(|| self.resolved_analysis(), |run| run.snapshot.analysis);
                    if displayed_analysis == AnalysisKind::Transient {
                        ui.separator();
                        ui.label(egui::RichText::new("Initialization").weak())
                            .on_hover_text(simulation_ui::TRANSIENT_INIT_TOOLTIP);
                        ui.add_enabled_ui(self.can_change_analysis(), |ui| {
                            for option in simulation_ui::TRANSIENT_INIT_OPTIONS {
                                let label = simulation_ui::transient_initialization_label(option);
                                let tip = simulation_ui::transient_initialization_tooltip(option);
                                let response = checked_menu_item(ui, label, self.sampling.transient_init == option)
                                    .on_hover_text(tip)
                                    .on_disabled_hover_text(simulation_ui::ACTIVE_RUN_INIT_BLOCKED_TIP);
                                if response.clicked() {
                                    self.set_transient_initialization(option);
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("Run mode").weak());
                    ui.add_enabled_ui(self.design(), |ui| {
                        for (mode, label, tip) in [
                            (simulation::Mode::Live, "Live", "Run continuously until stopped. Supports live source edits during DC analysis."),
                            (simulation::Mode::Timed, "Timed", "Run from 0 s to the configured end time and stop automatically."),
                        ] {
                            let response = checked_menu_item(ui, label, self.sampling.mode == mode)
                                .on_hover_text(tip)
                                .on_disabled_hover_text("Stop the simulation to change run mode.");
                            if response.clicked() {
                                self.sampling.mode = mode;
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                    if ui.add_enabled(self.design(), egui::Button::new("Settings…")).clicked() { self.settings_open = true; ui.close_menu(); }
                });
                ui.menu_button("Preferences", |ui| {
                    let dark = ctx.theme() == egui::Theme::Dark;
                    if checked_menu_item(ui, "Dark mode", dark).clicked() {
                        let dark = !dark;
                        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        if let Err(error) = crate::save_theme(dark) { self.notice = format!("Theme preference could not be saved. {error}"); }
                    }
                    if checked_menu_item(ui, "Dynamic Search", self.dynamic_search).clicked() {
                        self.dynamic_search = !self.dynamic_search;
                        self.palette = None;
                        if let Err(error) = crate::save_dynamic_search(self.dynamic_search) { self.notice = format!("Dynamic Search preference could not be saved. {error}"); }
                    }
                });
            });
        });
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));
    }

    fn copy_selection(&mut self, ctx: &egui::Context, action: ClipboardAction) {
        let copy = wiring::copy(&self.circuit, &self.selection);
        let cutting = action == ClipboardAction::Cut;
        if copy.components.is_empty() && copy.wires.is_empty() {
            self.notice = if cutting {
                "Select components or wires to cut."
            } else {
                "Select components or wires to copy."
            }
            .into();
            return;
        }
        if cutting {
            if let Err(error) = copy.validate_geometry() {
                self.notice = error;
                return;
            }
            let items = self
                .selection
                .iter()
                .copied()
                .filter(|item| !matches!(item, Item::Node(_)))
                .collect();
            if let Err(error) = self.try_change(|c| {
                wiring::delete(c, &items)?;
                c.validate_geometry()
            }) {
                self.notice = error;
                return;
            }
            self.selection.clear();
            self.details = None;
        }
        self.clipboard = Some((copy, action));
        ctx.copy_text(CIRCUIT_CLIPBOARD_MARKER.into());
        self.notice = if cutting {
            "Selection cut."
        } else {
            "Selection copied."
        }
        .into();
    }

    fn paste(&mut self) {
        let Some((copy, action)) = &self.clipboard else {
            self.notice = "Copy components or wires first.".into();
            return;
        };
        let mut pasted = self.circuit.clone();
        let first_component = pasted.components.len();
        let result = wiring::paste(&mut pasted, copy).and_then(|items| {
            if *action == ClipboardAction::Copy {
                for component in &mut pasted.components[first_component..] {
                    crate::resistance::resample(component)?;
                }
            }
            Ok(items)
        });
        match result {
            Ok(items) => {
                let anchor = pasted
                    .components
                    .get(self.circuit.components.len())
                    .map(|c| c.at)
                    .or_else(|| pasted.wires.get(self.circuit.wires.len()).map(|w| w.0));
                self.change(|c| *c = pasted);
                self.clear_interaction();
                self.selection = items;
                if let Some(point) = anchor {
                    self.view.center_on(point);
                }
                self.notice.clear();
            }
            Err(error) => self.notice = error,
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        if !self.design() {
            return;
        }
        egui::SidePanel::left("components")
            .exact_width(200.0)
            .show(ctx, |ui| {
                ui.heading("Components");
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search components"));
                let query = self.search.trim().to_lowercase();
                for (category, kinds) in [
                    ("Passives", &[Kind::Resistor, Kind::Capacitor][..]),
                    (
                        "Sources",
                        &[Kind::Voltage, Kind::StepVoltage, Kind::Current][..],
                    ),
                    ("Reference", &[Kind::Ground][..]),
                    ("Meters", &[Kind::Voltmeter, Kind::Ammeter][..]),
                ] {
                    let matching: Vec<_> = kinds
                        .iter()
                        .filter(|k| k.name().to_lowercase().contains(&query))
                        .collect();
                    if matching.is_empty() {
                        continue;
                    }
                    ui.add_space(8.0);
                    ui.strong(category);
                    for &kind in matching {
                        if ui
                            .add_enabled_ui(!self.routing(), |ui| {
                                ui.selectable_label(
                                    matches!(self.tool, Tool::Place { kind: k, .. } if k == kind),
                                    kind.name(),
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.place(kind);
                        }
                    }
                }
            });
    }

    fn diagnostics_window(&mut self, ctx: &egui::Context, workspace: egui::Rect) {
        if self.current_diagnostics().is_empty() {
            return;
        }
        let mut focus = None;
        let height = (workspace.height() * 0.38).clamp(80.0, 310.0);
        egui::Window::new("Diagnostics")
            .id(egui::Id::new("diagnostics-window"))
            .default_pos(workspace.right_bottom() - egui::vec2(12.0, 12.0))
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .constrain_to(workspace)
            .default_width(290.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        for diagnostic in self.current_diagnostics() {
                            let severity = match diagnostic.severity {
                                Severity::Serious => "Serious warning",
                                Severity::Warning => "Warning",
                            };
                            ui.strong(severity);
                            let label = match diagnostic.location {
                                Some(Location::Component(index)) => {
                                    self.circuit.components.get(index).map_or_else(
                                        || format!("Component #{}", index + 1),
                                        |part| {
                                            if part.label.is_empty() {
                                                format!("{} #{}", part.kind().name(), index + 1)
                                            } else {
                                                format!(
                                                    "{} #{} ({})",
                                                    part.kind().name(),
                                                    index + 1,
                                                    part.label
                                                )
                                            }
                                        },
                                    )
                                }
                                Some(Location::Wire(index)) => format!("Wire #{}", index + 1),
                                None => "Circuit".into(),
                            };
                            if let Some(location) = diagnostic.location {
                                if ui.link(label).on_hover_text("Center on canvas").clicked() {
                                    focus = Some(location);
                                }
                            } else {
                                ui.label(label);
                            }
                            ui.label(&diagnostic.message);
                            ui.separator();
                        }
                    });
            });
        if let Some(location) = focus {
            match location {
                Location::Component(index) => {
                    if let Some(part) = self.circuit.components.get(index) {
                        self.view.center_on(part.at);
                    }
                }
                Location::Wire(index) => {
                    if let Some(wire) = self.circuit.wires.get(index) {
                        self.view.center_on(Point(
                            (wire.0 .0 + wire.1 .0) / 2,
                            (wire.0 .1 + wire.1 .1) / 2,
                        ));
                    }
                }
            }
        }
    }

    fn status(&self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let analysis = self
                .active_run()
                .map(|run| run.snapshot.analysis)
                .unwrap_or_else(|| self.resolved_analysis());
            let name = analysis_name(analysis);
            let cpu = self.cpu.percent.map_or_else(
                || "Cirtam CPU —".into(),
                |cpu| format!("Cirtam CPU {cpu:.1}%"),
            );
            let solve = match self.last_solve {
                Some((kind, elapsed)) if kind == analysis => {
                    format!("Last {name} {:.3} ms", elapsed.as_secs_f64() * 1000.0)
                }
                _ => format!("Last {name} —"),
            };
            let mut step = String::new();
            if let Some(run) = self.active_run() {
                if let Some(time) = run.snapshot.failed_time {
                    step = format!("Solve failed at {time:.9} s");
                } else if let Some(sample) = &run.snapshot.latest {
                    step = format!("Step {} · {:.9} s", sample.step, sample.time);
                }
            }
            let file = if self.circuit != self.saved {
                "Unsaved"
            } else if self.path.is_some() {
                "Saved"
            } else {
                "New circuit"
            };
            let mode = match self.sampling.mode {
                simulation::Mode::Timed => "Timed",
                simulation::Mode::Live => "Live",
            };
            let state = match self.active_run() {
                None => "Design",
                Some(run) if run.pause_pending => "Pausing",
                Some(run) => run.snapshot.state.label(),
            };
            // Fixed character widths keep each readout in place as values change.
            let cells = [
                (
                    cpu,
                    17,
                    Some("Cirtam process only. 100% equals one logical core."),
                ),
                (solve, 26, None),
                (step, 34, None),
                (format!("Zoom {:.0}%", self.view.zoom_percent()), 10, None),
                (file.to_owned(), 12, None),
            ];
            let mono = egui::TextStyle::Monospace.resolve(ui.style());
            let glyph = ui.fonts(|fonts| fonts.glyph_width(&mono, '0'));
            let spacing = ui.spacing().item_spacing.x;
            let right: f32 = cells.iter().map(|c| c.1 as f32 * glyph + spacing).sum();
            let height = ui.spacing().interact_size.y;
            ui.horizontal(|ui| {
                ui.set_height(height);
                ui.label(format!("{mode} · {state}"));
                // The notice slot takes whatever the telemetry leaves, and never grows the bar.
                let slot = (ui.available_width() - right).max(0.0);
                ui.allocate_ui_with_layout(
                    vec2(slot, height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let notice = ui.add(egui::Label::new(&self.notice).truncate());
                        if !self.notice.is_empty() {
                            notice.on_hover_text(&self.notice);
                        }
                    },
                );
                for (text, chars, tip) in cells {
                    let width = chars as f32 * glyph;
                    let response = ui
                        .allocate_ui_with_layout(
                            vec2(width, height),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(text).monospace())
                                        .truncate(),
                                )
                            },
                        )
                        .inner;
                    if let Some(tip) = tip {
                        response.on_hover_text(tip);
                    }
                }
            });
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.design() {
            self.settings_open = false;
            return;
        }
        if !self.settings_open {
            return;
        }
        let mut open = self.settings_open;
        let auto_resolved = self.auto_resolved_analysis();
        let resolved = self.resolved_analysis();
        let can_change_analysis = self.can_change_analysis();
        let mut selected_analysis = self.sampling.analysis;
        let mut selected_init = self.sampling.transient_init;
        egui::Window::new("Simulation settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                simulation_ui::settings(
                    ui,
                    &mut self.sampling,
                    &mut selected_analysis,
                    &mut selected_init,
                    auto_resolved,
                    resolved,
                    can_change_analysis,
                )
            });
        self.settings_open = open;
        if selected_analysis != self.sampling.analysis {
            self.set_analysis_preference(selected_analysis);
        }
        if selected_init != self.sampling.transient_init {
            self.set_transient_initialization(selected_init);
        }
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else { return };
        let mut proceed = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
            ui.heading("Unsaved circuit");
            ui.horizontal(|ui| {
                if ui.button("Save and continue").clicked() {
                    proceed = self.save(false);
                }
                proceed |= ui.button("Discard changes").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if proceed || cancel {
            self.pending = None;
        }
        if proceed {
            match action {
                FileAction::Close => {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                action => self.execute_file_action(action),
            }
        }
    }
}

impl Editor {
    pub(crate) fn frame(&mut self, ctx: &egui::Context) {
        if !self.allow_close
            && self.saved != self.circuit
            && ctx.input(|input| input.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(FileAction::Close);
        }
        self.poll_run();
        let had_keyboard_focus = self.other_keyboard_focus(ctx);
        self.top(ctx);
        self.cpu.sample();
        ctx.request_repaint_after(crate::telemetry::SAMPLE_INTERVAL);
        self.status(ctx);
        self.sidebar(ctx);
        let panel = egui::CentralPanel::default().show(ctx, |ui| crate::canvas::show(self, ui));
        let workspace = panel.response.rect;
        let canvas = panel.inner;
        if let Simulation::Active(run) = &self.simulation {
            self.trace
                .show(ctx, workspace, &self.circuit, &run.snapshot);
        }
        self.diagnostics_window(ctx, workspace);
        self.details_window(ctx);
        self.settings_window(ctx);
        let menu_open = ctx.memory(|memory| memory.any_popup_open());
        let search_field = if self.pending.is_none()
            && !self.routing()
            && !menu_open
            && !ctx.input(|input| input.pointer.any_down())
            && !crate::palette::other_input_has_focus(&canvas)
            && ctx.rect_contains_pointer(canvas.layer_id, canvas.interact_rect)
        {
            ctx.pointer_hover_pos()
                .and_then(|pos| crate::palette::field_rect(canvas.interact_rect, pos))
        } else {
            None
        };
        if !had_keyboard_focus {
            self.canvas_keys(ctx, search_field.is_some());
        }
        let design = self.design();
        if let Some(search) = &mut self.palette {
            let outcome = search_field.map_or(crate::palette::Outcome::Close(None), |field| {
                search.show(&canvas, field, design)
            });
            match outcome {
                crate::palette::Outcome::Keep => {}
                crate::palette::Outcome::Close(action) => {
                    search.surrender_focus(ctx);
                    self.palette = None;
                    ctx.request_repaint();
                    if let Some(action) = action {
                        self.activate(action);
                    }
                }
            }
        }
        self.confirm(ctx);
        if self
            .active_run()
            .is_some_and(|run| run.snapshot.state == State::Running)
        {
            ctx.request_repaint_after(simulation::REFRESH);
        }
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        let previous_theme = ctx.theme();
        self.frame(ctx);
        #[cfg(windows)]
        if ctx.theme() != previous_theme {
            crate::style::apply_title_bar(ctx, _frame);
        }
    }
}

fn optional_rating(input: &str, name: &str) -> Result<Option<f64>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    input
        .parse()
        .map(Some)
        .map_err(|_| format!("{name} must be a number or left blank."))
}

const DETAIL_COLUMN: f32 = 130.0;

/// Label on the left, monospace value on the right.
fn detail_row(ui: &mut egui::Ui, label: &str, value: String) -> egui::Response {
    egui::Grid::new(("detail-row", label))
        .min_col_width(DETAIL_COLUMN)
        .show(ui, |ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(value)
            });
            ui.end_row();
        })
        .response
}

fn show_resistor_results(ui: &mut egui::Ui, resistor: &Component, power: f64) {
    let ComponentParams::Resistor {
        ohms,
        tolerance_percent,
        power_watts,
        actual_ohms,
    } = resistor.params
    else {
        return;
    };
    let rating = power_watts.map(|value| format!("{} W", display_number(value)));
    let tolerance = tolerance_percent.map(|value| format!("±{}%", display_number(value)));
    let nominal = format!("{} Ω", display_metric(ohms));
    let actual = format!("{} Ω", display_metric(actual_ohms.unwrap_or(ohms)));
    for (label, value) in [
        ("Nominal resistance", Some(nominal)),
        ("Tolerance", tolerance),
        ("Actual resistance", Some(actual)),
        ("Wattage limit", rating),
    ] {
        detail_row(ui, label, value.unwrap_or_else(|| "Unspecified".into()));
    }
    if power_watts.is_some_and(|rating| power > rating) {
        ui.colored_label(ui.visuals().error_fg_color, "Power rating exceeded");
    }
    if actual_ohms.is_none() && tolerance_percent.is_some() {
        ui.label("This circuit has no stored sample for this resistor. The solve uses its nominal resistance.");
    }
}

// The modifiers on the key event describe the moment S was pressed. The
// frame's modifier state may already reflect a subsequently released Shift.
fn save_shortcut(events: &[egui::Event]) -> Option<bool> {
    let mut presses = events.iter().filter_map(|event| match event {
        egui::Event::Key {
            key: Key::S,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => Some(*modifiers),
        _ => None,
    });
    let modifiers = presses.next()?;
    // Multiple S presses in one frame are ambiguous; never guess a save action.
    if presses.next().is_some() || !modifiers.command || modifiers.alt {
        return None;
    }
    Some(modifiers.shift)
}

fn write_save(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SAVE_NUMBER: AtomicU64 = AtomicU64::new(0);
    let sequence = SAVE_NUMBER.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".cirtam-{}-{sequence}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&temp)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn analysis_name(analysis: AnalysisKind) -> &'static str {
    match analysis {
        AnalysisKind::DcOperatingPoint => "DC",
        AnalysisKind::Transient => "transient",
    }
}

pub fn display_metric(value: f64) -> String {
    let magnitude = value.abs();
    if !(1e-12..1e12).contains(&magnitude) {
        return display_number(value);
    }
    let (scale, prefix) = [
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
    .unwrap_or((1.0, ""));
    format!("{}{prefix}", display_number(value / scale))
}

pub fn display_number(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    let magnitude = value.abs();
    if magnitude != 0.0 && !(0.001..100_000.0).contains(&magnitude) {
        format!("{value:.5e}")
    } else {
        format!("{value:.6}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    use cirtam_core::solver;

    #[test]
    fn placement_defaults_ground_to_pin_up_and_other_parts_to_zero() {
        let mut editor = Editor::default();
        editor.place(Kind::Ground);
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Ground,
                rotation: 1
            }
        ));
        editor.place(Kind::Resistor);
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Resistor,
                rotation: 0
            }
        ));
        editor.activate(crate::palette::Action::Place(Kind::Ground));
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Ground,
                rotation: 1
            }
        ));
    }

    fn frame(
        editor: &mut Editor,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| editor.frame(ctx),
        )
    }

    fn key(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn click_text(editor: &mut Editor, ctx: &egui::Context, needle: &str) -> egui::FullOutput {
        let output = frame(editor, ctx, vec![]);
        let position = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text.contains(needle) => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()).center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing clickable text {needle}"));
        frame(editor, ctx, vec![egui::Event::PointerMoved(position)]);
        frame(editor, ctx, vec![primary_button(position, true)]);
        frame(editor, ctx, vec![primary_button(position, false)])
    }

    fn has_rect_fill_at(
        output: &egui::FullOutput,
        position: egui::Pos2,
        fill: egui::Color32,
    ) -> bool {
        output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => rect.rect.contains(position) && rect.fill == fill,
            _ => false,
        })
    }

    fn primary_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn sample_ui_pass(
        editor: &mut Editor,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| crate::canvas::show(editor, ui));
                editor.details_window(ctx);
            },
        )
    }

    fn sample_ui_frame(editor: &mut Editor, ctx: &egui::Context) -> egui::FullOutput {
        // Give Details a layout pass without changing the worker publication.
        let _ = sample_ui_pass(editor, ctx, vec![]);
        sample_ui_pass(editor, ctx, vec![])
    }

    fn shows_text(output: &egui::FullOutput, expected: &str) -> bool {
        output.shapes.iter().any(|shape| {
            matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.job.text == expected
            )
        })
    }

    fn text_rect(output: &egui::FullOutput, expected: &str) -> egui::Rect {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == expected => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {expected}"))
    }

    fn wait_for_run(editor: &mut Editor, ready: impl Fn(&Run) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        loop {
            editor.poll_run();
            if editor.active_run().is_some_and(&ready) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "DC sampler did not publish expected results"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn live_source_caption_and_details_share_last_good_sample_until_stop() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap(),
            sampling: Settings {
                mode: simulation::Mode::Live,
                timestep: 60.0,
                ..Settings::default()
            },
            ..Default::default()
        };
        editor.run();
        editor.open_details(0, false);
        let before = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&before, "V1 · 10 V"));
        assert!(shows_text(&before, "Waiting for a DC reading."));
        assert!(shows_text(&before, "Live source value"));
        assert!(shows_text(&before, "Queue for next step"));

        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());
        for (value, expected_state) in [(20.0, State::Running), (f64::MAX, State::Failed)] {
            let Simulation::Active(run) = &mut editor.simulation else {
                panic!("expected active Live run")
            };
            run.pause();
            wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
            editor.active_run().unwrap().queue_source(0, value).unwrap();
            editor.run();
            wait_for_run(&mut editor, |run| {
                run.snapshot.state == expected_state
                    && run
                        .snapshot
                        .latest
                        .as_ref()
                        .is_some_and(|sample| sample.time == 60.0)
            });

            let output = sample_ui_frame(&mut editor, &ctx);
            assert!(shows_text(&output, "V1 · 20 V"));
            assert!(shows_text(&output, "Applied source value  20 V"));
            assert!(!shows_text(&output, "V1 · 10 V"));
            if expected_state == State::Failed {
                assert!(shows_text(&output, "Last good reading at 60.000000000 s"));
            } else {
                assert!(shows_text(&output, "Reading at 60.000000000 s"));
            }
        }
        editor.stop();
        let design = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&design, "V1 · 10 V"));
        assert!(!shows_text(&design, "V1 · 20 V"));
    }

    #[test]
    fn live_dc_current_source_details_queue_a_run_local_edit() {
        let ctx = egui::Context::default();
        let circuit =
            persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();
        let mut editor = Editor {
            circuit: circuit.clone(),
            saved: circuit,
            sampling: Settings {
                mode: simulation::Mode::Live,
                timestep: 60.0,
                ..Settings::default()
            },
            ..Editor::default()
        };
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());
        let Simulation::Active(run) = &mut editor.simulation else {
            panic!("expected active Live run");
        };
        run.pause();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
        editor.open_details(0, false);
        editor.details.as_mut().unwrap().value = "4m".into();
        let details = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&details, "Live source value"));
        let queue = text_rect(&details, "Queue for next step").center();
        for pressed in [true, false] {
            sample_ui_pass(
                &mut editor,
                &ctx,
                vec![
                    egui::Event::PointerMoved(queue),
                    primary_button(queue, pressed),
                ],
            );
        }
        assert_eq!(
            editor.notice,
            "Live source edit queued.",
            "{:?}",
            editor.details.as_ref().unwrap().error
        );
        editor.run();
        wait_for_run(&mut editor, |run| {
            run.snapshot.latest.as_ref().unwrap().step == 1
        });
        assert_eq!(
            editor.latest_sample().unwrap().circuit.components[0]
                .params
                .live_dc_source_value(),
            Some(4e-3)
        );
        assert_eq!(
            editor.circuit.components[0].params.live_dc_source_value(),
            Some(2e-3)
        );
    }

    #[test]
    fn live_source_caption_hit_matches_the_displayed_width() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap(),
            sampling: Settings {
                mode: simulation::Mode::Live,
                timestep: 60.0,
                ..Settings::default()
            },
            ..Default::default()
        };
        let caption_rect = |output: &egui::FullOutput, caption: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == caption => {
                        Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing caption {caption}"))
        };
        let click = |editor: &mut Editor, pos: egui::Pos2, button: egui::PointerButton| {
            for pressed in [true, false] {
                sample_ui_pass(
                    editor,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let change_source = |editor: &mut Editor, value: f64| {
            let Simulation::Active(run) = &mut editor.simulation else {
                panic!("expected Live run")
            };
            run.pause();
            wait_for_run(editor, |run| run.snapshot.state == State::Paused);
            editor.active_run().unwrap().queue_source(0, value).unwrap();
            editor.run();
            wait_for_run(editor, |run| {
                run.snapshot.latest.as_ref().is_some_and(|sample| {
                    sample.circuit.components[0].params.live_dc_source_value() == Some(value)
                })
            });
        };

        editor.run();
        let design_caption = caption_rect(&sample_ui_frame(&mut editor, &ctx), "V1 · 10 V");
        click(
            &mut editor,
            design_caption.center(),
            egui::PointerButton::Primary,
        );
        assert_eq!(editor.details.take().unwrap().index, 0);
        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());

        change_source(&mut editor, 1.234567);
        let wider = caption_rect(&sample_ui_frame(&mut editor, &ctx), "V1 · 1.234567 V");
        assert!(wider.right() > design_caption.right());
        let new_text = egui::pos2(
            (wider.right() + design_caption.right()) * 0.5,
            wider.center().y,
        );
        click(&mut editor, new_text, egui::PointerButton::Primary);
        let details = editor
            .details
            .take()
            .expect("clicking the expanded caption opens Details");
        assert_eq!(details.index, 0);
        assert_eq!(details.value, "1.234567");

        change_source(&mut editor, 1.0);
        let narrower = caption_rect(&sample_ui_frame(&mut editor, &ctx), "V1 · 1 V");
        assert!(narrower.right() < design_caption.right());
        let hidden = egui::pos2(
            (narrower.right() + design_caption.right()) * 0.5,
            narrower.center().y,
        );
        click(&mut editor, hidden, egui::PointerButton::Primary);
        assert!(
            editor.details.is_none(),
            "the old caption area should not open Details"
        );

        editor.stop();
        let _ = sample_ui_frame(&mut editor, &ctx);
        click(&mut editor, hidden, egui::PointerButton::Secondary);
        let details = editor
            .details
            .take()
            .expect("the design caption is clickable after Stop");
        assert_eq!(details.index, 0);
        assert_eq!(details.value, "10");
    }

    #[test]
    fn details_distinguishes_pending_reading_from_failed_first_solve() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.run();
        editor.open_details(0, false);
        assert!(shows_text(
            &sample_ui_frame(&mut editor, &ctx),
            "Waiting for a DC reading."
        ));
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Failed);
        let output = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(
            &output,
            "DC solve failed before the first reading. See Diagnostics."
        ));
        assert!(!shows_text(&output, "Waiting for a DC reading."));
    }

    #[test]
    fn details_cancel_preserves_malformed_data_and_apply_repairs_invalid_values() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap(),
            ..Editor::default()
        };

        let click_button = |editor: &mut Editor, output: &egui::FullOutput, label: &str| {
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == label => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Details {label} button is visible"));
            for pressed in [true, false] {
                frame(
                    editor,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };

        for (index, malformed_params, repaired_value, repaired_params) in [
            (
                0,
                ComponentParams::StepVoltage {
                    initial_volts: 0.0,
                    final_volts: 10.0,
                    transition_seconds: -0.01,
                },
                "0",
                ComponentParams::StepVoltage {
                    initial_volts: 0.0,
                    final_volts: 10.0,
                    transition_seconds: 0.0,
                },
            ),
            (
                1,
                ComponentParams::Resistor {
                    ohms: -10.0,
                    tolerance_percent: None,
                    power_watts: None,
                    actual_ohms: None,
                },
                "1000",
                ComponentParams::Resistor {
                    ohms: 1000.0,
                    tolerance_percent: None,
                    power_watts: None,
                    actual_ohms: None,
                },
            ),
            (
                2,
                ComponentParams::Capacitor { farads: 0.0 },
                "10 uF",
                ComponentParams::Capacitor {
                    farads: Kind::Capacitor.parse_value("10 uF").unwrap(),
                },
            ),
        ] {
            editor.circuit.components[index].params = malformed_params;
            let original = editor.circuit.clone();
            editor.open_details(index, false);
            frame(&mut editor, &ctx, vec![]);
            assert_eq!(editor.circuit, original);

            let undo_count = editor.undo.len();
            editor.details.as_mut().unwrap().label = "Unapplied label".into();
            let output = frame(&mut editor, &ctx, vec![]);
            click_button(&mut editor, &output, "Cancel");
            assert!(editor.details.is_none());
            assert_eq!(editor.circuit, original);
            assert_eq!(editor.undo.len(), undo_count);

            editor.open_details(index, false);
            if index == 0 {
                editor.details.as_mut().unwrap().transition_time = repaired_value.into();
            } else {
                editor.details.as_mut().unwrap().value = repaired_value.into();
            }
            let output = frame(&mut editor, &ctx, vec![]);
            click_button(&mut editor, &output, "Apply");
            assert_eq!(editor.details.as_ref().unwrap().error, None);
            assert_eq!(editor.undo.len(), undo_count + 1);
            let mut expected = original.clone();
            expected.components[index].params = repaired_params;
            assert_eq!(editor.circuit, expected);
            let encoded = persistence::encode(&editor.circuit).unwrap();
            assert_eq!(persistence::decode(&encoded).unwrap(), expected);

            editor.history(false);
            assert_eq!(editor.circuit, original);
            editor.history(true);
            assert_eq!(editor.circuit, expected);
        }
    }

    #[test]
    fn details_apply_repairs_negative_resistor_and_preserves_negative_dc_source() {
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap(),
            ..Editor::default()
        };
        editor.circuit.components[0].params = ComponentParams::Voltage { volts: -10.0 };
        editor.open_details(0, false);
        let mut draft = editor.details.take().unwrap();
        draft.label = "Supply".into();
        editor.apply_details(&mut draft);
        assert_eq!(draft.error, None);
        assert_eq!(
            editor.circuit.components[0].params,
            ComponentParams::Voltage { volts: -10.0 }
        );
        solver::solve(&editor.circuit).unwrap();
        persistence::encode(&editor.circuit).unwrap();
    }

    #[test]
    fn details_apply_preserves_resistor_samples_and_rejects_invalid_retained_samples() {
        let mut editor = Editor::default();
        let mut resistor = Component::new(Kind::Resistor, Point(0, 0));
        let valid: f64 = 1001.1234567890123;
        resistor.params = ComponentParams::Resistor {
            ohms: 1000.0,
            tolerance_percent: Some(5.0),
            power_watts: None,
            actual_ohms: Some(valid),
        };
        wiring::add_component(&mut editor.circuit, resistor).unwrap();

        editor.open_details(0, false);
        let mut draft = editor.details.take().unwrap();
        editor.apply_details(&mut draft);
        assert!(editor.undo.is_empty());
        draft.label = "Renamed".into();
        editor.apply_details(&mut draft);
        let actual_of = |part: &Component| match part.params {
            ComponentParams::Resistor { actual_ohms, .. } => actual_ohms,
            _ => None,
        };
        assert_eq!(
            actual_of(&editor.circuit.components[0]).unwrap().to_bits(),
            valid.to_bits()
        );
        draft.power_rating = "0.25".into();
        editor.apply_details(&mut draft);
        assert_eq!(draft.error, None);
        assert_eq!(
            actual_of(&editor.circuit.components[0]).unwrap().to_bits(),
            valid.to_bits()
        );

        if let ComponentParams::Resistor { actual_ohms, .. } =
            &mut editor.circuit.components[0].params
        {
            *actual_ohms = None;
        }
        draft.label = "No sample".into();
        editor.apply_details(&mut draft);
        assert_eq!(draft.error, None);
        assert_eq!(actual_of(&editor.circuit.components[0]), None);
        assert_eq!(
            editor.circuit.components[0].effective_resistance(),
            Some(1000.0)
        );

        editor.history(false);
        if let ComponentParams::Resistor { actual_ohms, .. } =
            &mut editor.circuit.components[0].params
        {
            *actual_ohms = Some(2000.0);
        }
        let original = editor.circuit.clone();
        let undo = editor.undo.clone();
        let redo = editor.redo.clone();
        editor.open_details(0, false);
        let mut draft = editor.details.take().unwrap();
        draft.label = "Keep this draft".into();
        editor.apply_details(&mut draft);
        assert!(draft
            .error
            .as_deref()
            .unwrap()
            .contains("Change the nominal resistance or tolerance"));
        assert_eq!(draft.label, "Keep this draft");
        assert_eq!(editor.circuit, original);
        assert_eq!(editor.undo, undo);
        assert_eq!(editor.redo, redo);

        draft.tolerance = "10".into();
        editor.apply_details(&mut draft);
        assert_eq!(draft.error, None);
        assert!((900.0..=1100.0).contains(&actual_of(&editor.circuit.components[0]).unwrap()));
        assert_eq!(editor.circuit.components[0].label, "Keep this draft");
        assert_eq!(editor.undo.len(), undo.len() + 1);
    }

    #[test]
    fn canvas_typing_opens_filtered_search_without_clicking() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        editor.view.request_focus = false;
        frame(&mut editor, &ctx, vec![]);
        let hover = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(egui::pos2(500.0, 350.0))],
        );
        assert!(ctx.memory(|memory| memory.focused().is_none()));
        assert!(editor.palette.is_none());
        assert!(!shows_text(&hover, "Search…"));
        assert_eq!(hover.platform_output.cursor_icon, egui::CursorIcon::Default);
        frame(&mut editor, &ctx, vec![egui::Event::Text("1".into())]);
        assert!(editor.palette.is_none());
        let output = frame(
            &mut editor,
            &ctx,
            vec![key(Key::W), egui::Event::Text("w".into())],
        );
        assert!(editor.palette.is_some());
        assert!(shows_text(&output, "w"));
        assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::None);
        let input = ctx.memory(|memory| memory.focused()).unwrap();
        let field_text = text_rect(&output, "w");
        assert_eq!(
            output
                .shapes
                .iter()
                .filter(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Wire"))
                .count(),
            1,
            "Wire should appear only in search results"
        );
        let output = frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(egui::pos2(530.0, 400.0)),
                key(Key::I),
                egui::Event::Text("i".into()),
            ],
        );
        assert!(shows_text(&output, "wi"));
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(input));
        assert_eq!(
            text_rect(&output, "wi").min - field_text.min,
            egui::vec2(30.0, 50.0)
        );
        let output = frame(&mut editor, &ctx, vec![key(Key::Enter)]);
        assert!(matches!(editor.tool, Tool::Wire(None)));
        assert!(editor.palette.is_none());
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::Default
        );

        let mut source = Component::new(Kind::Voltage, Point(0, 0));
        source.label = "Supply".into();
        source.params = ComponentParams::Voltage { volts: 10.0 };
        wiring::add_component(&mut editor.circuit, source).unwrap();
        let output = frame(&mut editor, &ctx, vec![]);
        let caption = text_rect(&output, "Supply · 10 V").center();
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(caption),
                key(Key::R),
                egui::Event::Text("r".into()),
            ],
        );
        assert!(editor.palette.is_some());
        let output = frame(&mut editor, &ctx, vec![key(Key::Escape)]);
        assert!(editor.palette.is_none());
        assert!(matches!(editor.tool, Tool::Wire(None)));
        assert!(!shows_text(&output, "Search…"));
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::Default
        );
    }

    #[test]
    fn dynamic_search_setting_controls_wire_shortcut_and_search() {
        let ctx = egui::Context::default();
        let center = egui::pos2(500.0, 350.0);
        let mut editor = Editor {
            dynamic_search: false,
            ..Editor::default()
        };
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                key(Key::W),
                egui::Event::Text("w".into()),
            ],
        );
        assert!(matches!(editor.tool, Tool::Wire(None)));
        assert!(editor.palette.is_none());

        editor.tool = Tool::Select;
        editor.dynamic_search = true;
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(center)]);
        let output = frame(
            &mut editor,
            &ctx,
            vec![key(Key::W), egui::Event::Text("w".into())],
        );
        assert!(editor.palette.is_some());
        assert!(shows_text(&output, "w"));
    }

    #[test]
    fn dynamic_search_is_blocked_for_selection_and_placement_until_cancelled() {
        let ctx = egui::Context::default();
        let center = egui::pos2(500.0, 350.0);
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.selection.insert(Item::Component(0));
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                key(Key::W),
                egui::Event::Text("w".into()),
            ],
        );
        assert!(editor.palette.is_none());
        assert!(matches!(editor.tool, Tool::Select));

        editor.selection.clear();
        editor.place(Kind::Capacitor);
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(center)]);
        frame(
            &mut editor,
            &ctx,
            vec![key(Key::W), egui::Event::Text("w".into())],
        );
        assert!(editor.palette.is_none());
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Capacitor,
                ..
            }
        ));
        frame(&mut editor, &ctx, vec![key(Key::Escape)]);
        assert!(matches!(editor.tool, Tool::Select));
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(center)]);
        frame(
            &mut editor,
            &ctx,
            vec![key(Key::W), egui::Event::Text("w".into())],
        );
        assert!(editor.palette.is_some());
    }

    #[test]
    fn rotate_keeps_priority_over_dynamic_search_for_selected_component() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.selection.insert(Item::Component(0));
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(egui::pos2(500.0, 350.0)),
                key(Key::R),
                egui::Event::Text("r".into()),
            ],
        );
        assert_eq!(editor.circuit.components[0].rotation, 1);
        assert!(editor.palette.is_none());
        let off_ctx = egui::Context::default();
        let mut off = Editor {
            dynamic_search: false,
            ..Editor::default()
        };
        wiring::add_component(
            &mut off.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        off.selection.insert(Item::Component(0));
        frame(&mut off, &off_ctx, vec![]);
        frame(
            &mut off,
            &off_ctx,
            vec![key(Key::R), egui::Event::Text("r".into())],
        );
        assert_eq!(off.circuit.components[0].rotation, 1);
        assert!(off.palette.is_none());
    }

    #[test]
    fn menus_route_undo_zoom_and_simulation_mode_to_existing_state() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.change(|circuit| {
            circuit.components[0].params = ComponentParams::Resistor {
                ohms: 2000.0,
                tolerance_percent: None,
                power_watts: None,
                actual_ohms: None,
            }
        });
        let edit_menu = click_text(&mut editor, &ctx, "Edit");
        let menu_highlight = if ctx.style().visuals.dark_mode {
            egui::Color32::from_white_alpha(14)
        } else {
            egui::Color32::from_black_alpha(12)
        };
        assert!(has_rect_fill_at(
            &edit_menu,
            text_rect(&edit_menu, "Edit").center(),
            menu_highlight
        ));
        click_text(&mut editor, &ctx, "Undo");
        assert_eq!(
            editor.circuit.components[0].effective_resistance(),
            Some(1000.0)
        );
        assert_eq!(editor.redo.len(), 1);

        click_text(&mut editor, &ctx, "View");
        click_text(&mut editor, &ctx, "Zoom In");
        assert!(editor.view.zoom_percent() > 100.0);

        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Live");
        assert!(matches!(editor.sampling.mode, simulation::Mode::Live));
    }

    #[test]
    fn menu_hover_highlight_is_theme_aware() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let mut editor = Editor::default();
            frame(&mut editor, &ctx, vec![]);
            frame(&mut editor, &ctx, vec![]);
            let file_pos = text_rect(&frame(&mut editor, &ctx, vec![]), "File").center();
            let hover_fill = if theme == egui::Theme::Dark {
                egui::Color32::from_white_alpha(14)
            } else {
                egui::Color32::from_black_alpha(12)
            };
            let hovered = frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(file_pos)]);
            assert!(has_rect_fill_at(&hovered, file_pos, hover_fill));
        }
    }

    #[test]
    fn edit_menu_rotate_and_mirror_work_while_dynamic_search_is_enabled() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.selection.insert(Item::Component(0));
        click_text(&mut editor, &ctx, "Edit");
        click_text(&mut editor, &ctx, "Rotate");
        assert_eq!(editor.circuit.components[0].rotation, 1);
        click_text(&mut editor, &ctx, "Edit");
        click_text(&mut editor, &ctx, "Mirror");
        click_text(&mut editor, &ctx, "Horizontal");
        assert_eq!(editor.circuit.components[0].rotation, 1);
        editor.dynamic_search = false;
        click_text(&mut editor, &ctx, "Edit");
        click_text(&mut editor, &ctx, "Mirror");
        click_text(&mut editor, &ctx, "Vertical");
        assert_eq!(editor.circuit.components[0].rotation, 3);
        assert!(editor.palette.is_none());
    }

    #[test]
    fn canvas_typing_respects_panel_boundaries_and_text_focus() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        let canvas = egui::pos2(500.0, 350.0);
        let output = frame(&mut editor, &ctx, vec![]);
        for outside in [
            egui::pos2(20.0, 350.0),
            egui::pos2(500.0, 10.0),
            egui::pos2(500.0, 690.0),
        ] {
            frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(canvas)]);
            frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(outside)]);
            frame(&mut editor, &ctx, vec![egui::Event::Text("w".into())]);
            assert!(editor.palette.is_none(), "pointer at {outside:?}");
        }

        let field = text_rect(&output, "Search components").center();
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(canvas),
                egui::Event::Text("r".into()),
            ],
        );
        assert!(editor.palette.is_some());
        for pressed in [true, false] {
            frame(
                &mut editor,
                &ctx,
                vec![
                    egui::Event::PointerMoved(field),
                    primary_button(field, pressed),
                ],
            );
        }
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(canvas)]);
        frame(&mut editor, &ctx, vec![egui::Event::Text("w".into())]);
        assert_eq!(editor.search, "w");
        assert!(editor.palette.is_none());
    }

    #[test]
    fn canvas_search_yields_to_unsaved_dialog() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        frame(&mut editor, &ctx, vec![]);
        let output = frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(egui::pos2(500.0, 350.0)),
                egui::Event::Text("w".into()),
            ],
        );
        assert!(shows_text(&output, "w"));
        editor.pending = Some(FileAction::New);
        let output = frame(&mut editor, &ctx, vec![egui::Event::Text("i".into())]);
        assert!(!shows_text(&output, "wi"));
        assert!(editor.palette.is_none());
        let output = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&output, "Unsaved circuit"));
    }

    #[test]
    fn canvas_search_stays_inside_edges_and_leaving_resets_it() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        frame(&mut editor, &ctx, vec![]);
        let canvas = ctx
            .read_response(editor.view.focus_id.unwrap())
            .unwrap()
            .interact_rect;
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(canvas.center()),
                egui::Event::Text("w".into()),
            ],
        );
        let input = ctx.memory(|memory| memory.focused()).unwrap();
        for corner in [
            canvas.left_top(),
            canvas.right_top(),
            canvas.left_bottom(),
            canvas.right_bottom(),
        ] {
            let pointer = corner + (canvas.center() - corner).normalized() * 2.0;
            let output = frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(pointer)]);
            let field = crate::palette::field_rect(canvas, pointer).unwrap();
            assert!(canvas.contains_rect(field));
            assert!(field.contains_rect(text_rect(&output, "w")));
            let wire = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if text.galley.job.text == "Wire" && canvas.contains(text.pos) =>
                    {
                        Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                    }
                    _ => None,
                })
                .expect("Wire result is inside the canvas");
            assert!(canvas.contains_rect(wire));
            assert!(!field.intersects(wire));
        }
        for leave in [
            egui::Event::PointerMoved(canvas.left_center() - egui::vec2(2.0, 0.0)),
            egui::Event::PointerGone,
        ] {
            let output = frame(&mut editor, &ctx, vec![leave]);
            assert!(editor.palette.is_none());
            assert_ne!(output.platform_output.cursor_icon, egui::CursorIcon::None);
            assert_ne!(ctx.memory(|memory| memory.focused()), Some(input));
            let output = frame(
                &mut editor,
                &ctx,
                vec![egui::Event::PointerMoved(canvas.center())],
            );
            assert!(editor.palette.is_none());
            assert!(!shows_text(&output, "Search…"));
            let output = frame(&mut editor, &ctx, vec![egui::Event::Text("c".into())]);
            assert!(editor.palette.is_some());
            assert!(shows_text(&output, "c"));
        }
    }

    #[test]
    fn canvas_search_arrows_keep_selection_on_move_and_canvas_remains_interactive() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            dynamic_search: true,
            ..Editor::default()
        };
        frame(&mut editor, &ctx, vec![]);
        let center = ctx
            .read_response(editor.view.focus_id.unwrap())
            .unwrap()
            .rect
            .center();
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                key(Key::R),
                egui::Event::Text("r".into()),
            ],
        );
        frame(&mut editor, &ctx, vec![key(Key::ArrowDown)]);
        frame(&mut editor, &ctx, vec![key(Key::ArrowDown)]);
        frame(&mut editor, &ctx, vec![key(Key::ArrowUp)]);
        frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(center + egui::vec2(20.0, 30.0))],
        );
        frame(&mut editor, &ctx, vec![key(Key::Enter)]);
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Resistor,
                ..
            }
        ));
        frame(&mut editor, &ctx, vec![primary_button(center, true)]);
        frame(&mut editor, &ctx, vec![primary_button(center, false)]);
        assert_eq!(editor.circuit.components[0].at, Point(0, 0));
        frame(&mut editor, &ctx, vec![key(Key::Escape)]);

        let before = center - egui::vec2(25.0, 0.0);
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(before)]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                primary_button(center, true),
            ],
        );
        frame(&mut editor, &ctx, vec![primary_button(center, false)]);
        assert!(editor.selection.contains(&Item::Component(0)));

        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(before)]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                primary_button(center, true),
            ],
        );
        let end = center + egui::vec2(44.0, 0.0);
        frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut editor, &ctx, vec![primary_button(end, false)]);
        assert_eq!(editor.circuit.components[0].at, Point(2, 0));
    }

    #[test]
    fn escape_cancels_the_whole_draft_and_completed_wiring_is_undoable() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            cirtam_core::circuit::Component::new(Kind::Ground, Point(2, 0)),
        )
        .unwrap();
        wiring::add_component(
            &mut editor.circuit,
            cirtam_core::circuit::Component::new(Kind::Ground, Point(8, 0)),
        )
        .unwrap();
        let ids = &editor.circuit.connections.terminals;
        let start = Target::Node(ids[0][0], Point(0, 0));
        let end = Target::Node(ids[1][0], Point(6, 0));
        editor.tool = Tool::Wire(Some(start));
        editor.route_corners = vec![Point(2, 2), Point(4, 2)];
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(egui::pos2(500.0, 350.0)),
                key(Key::W),
                egui::Event::Text("w".into()),
            ],
        );
        assert!(editor.palette.is_none());
        assert!(editor.routing());
        frame(&mut editor, &ctx, vec![key(Key::Escape)]);
        assert!(matches!(editor.tool, Tool::Select));
        assert!(editor.route_corners.is_empty());
        assert!(editor.circuit.wires.is_empty());
        assert!(editor.undo.is_empty());

        editor
            .try_change(|c| wiring::connect(c, start, &[Point(2, 2)], end))
            .unwrap();
        let completed = editor.circuit.clone();
        assert_eq!(completed.wires.len(), 2);
        editor.history(false);
        assert!(editor.circuit.wires.is_empty());
        editor.history(true);
        assert_eq!(editor.circuit, completed);
    }

    #[test]
    fn editor_history_caps_snapshots_and_clears_redo_on_new_edit() {
        let mut editor = Editor::default();
        let mut source = Component::new(Kind::Voltage, Point(0, 0));
        source.params = ComponentParams::Voltage { volts: 0.0 };
        wiring::add_component(&mut editor.circuit, source).unwrap();

        for value in 1..=105 {
            editor.change(|c| {
                c.components[0].params = ComponentParams::Voltage {
                    volts: f64::from(value),
                }
            });
        }
        assert_eq!(editor.undo.len(), 100);

        for value in (5..105).rev() {
            editor.history(false);
            assert_eq!(
                editor.circuit.components[0].params.live_dc_source_value(),
                Some(f64::from(value))
            );
        }
        editor.history(false);
        assert_eq!(
            editor.circuit.components[0].params.live_dc_source_value(),
            Some(5.0)
        );
        assert!(editor.undo.is_empty());
        assert_eq!(editor.redo.len(), 100);

        for value in 6..=105 {
            editor.history(true);
            assert_eq!(
                editor.circuit.components[0].params.live_dc_source_value(),
                Some(f64::from(value))
            );
        }
        assert_eq!(editor.undo.len(), 100);
        assert!(editor.redo.is_empty());

        editor.history(false);
        editor
            .try_change(|c| {
                c.components[0].params = ComponentParams::Voltage { volts: 200.0 };
                Ok(())
            })
            .unwrap();
        assert_eq!(editor.undo.len(), 100);
        assert!(editor.redo.is_empty());
        editor.history(true);
        assert_eq!(
            editor.circuit.components[0].params.live_dc_source_value(),
            Some(200.0)
        );
        editor.history(false);
        assert_eq!(
            editor.circuit.components[0].params.live_dc_source_value(),
            Some(104.0)
        );
        editor.history(true);
        assert_eq!(
            editor.circuit.components[0].params.live_dc_source_value(),
            Some(200.0)
        );
    }

    #[test]
    fn resistance_edits_and_paste_keep_samples_in_history() {
        let mut editor = Editor::default();
        let mut resistor = Component::new(Kind::Resistor, Point(0, 0));
        crate::resistance::edit_resistor(&mut resistor, 10_000.0, None, Some(5.0)).unwrap();
        let actual_of = |part: &Component| match part.params {
            ComponentParams::Resistor { actual_ohms, .. } => actual_ohms,
            _ => None,
        };
        let first = actual_of(&resistor).unwrap();
        assert!((9500.0..=10_500.0).contains(&first));
        wiring::add_component(&mut editor.circuit, resistor).unwrap();
        let mut edited = editor.circuit.components[0].clone();
        crate::resistance::edit_resistor(&mut edited, 20_000.0, None, Some(5.0)).unwrap();
        let second = actual_of(&edited).unwrap();
        assert!((19_000.0..=21_000.0).contains(&second));
        crate::resistance::edit_resistor(&mut edited, 20_000.0, Some(0.25), Some(5.0)).unwrap();
        assert_eq!(actual_of(&edited), Some(second));

        editor.change(|c| c.components[0] = edited);
        editor.history(false);
        assert_eq!(actual_of(&editor.circuit.components[0]), Some(first));
        editor.history(true);
        assert_eq!(actual_of(&editor.circuit.components[0]), Some(second));

        // Copy a resistor with tolerance and no sample.
        if let ComponentParams::Resistor { actual_ohms, .. } =
            &mut editor.circuit.components[0].params
        {
            *actual_ohms = None;
        }
        editor.selection.insert(Item::Component(0));
        editor.copy_selection(&egui::Context::default(), ClipboardAction::Copy);
        editor.paste();
        let pasted = actual_of(&editor.circuit.components[1]).unwrap();
        assert!((19_000.0..=21_000.0).contains(&pasted));
        assert!(actual_of(&editor.circuit.components[0]).is_none());
        editor.history(false);
        editor.history(true);
        assert_eq!(actual_of(&editor.circuit.components[1]), Some(pasted));
        crate::resistance::edit_resistor(
            &mut editor.circuit.components[1],
            20_000.0,
            Some(0.25),
            None,
        )
        .unwrap();
        assert!(actual_of(&editor.circuit.components[1]).is_none());
    }

    #[test]
    fn metric_labels_use_case_sensitive_prefixes() {
        assert_eq!(display_metric(10_000.0), "10k");
        assert_eq!(display_metric(2_500_000.0), "2.5M");
        assert_eq!(display_metric(-0.005), "-5m");
        assert_eq!(display_metric(0.0), "0");
    }

    #[test]
    fn branch_removal_preserves_bend_through_undo_and_redo() {
        use cirtam_core::circuit::Wire;
        let mut editor = Editor {
            circuit: Circuit {
                wires: vec![
                    Wire(Point(-3, 0), Point(0, 0)),
                    Wire(Point(0, 0), Point(2, 3)),
                    Wire(Point(0, 0), Point(0, -2)),
                ],
                connections: cirtam_core::topology::Connections {
                    wires: vec![[0, 1], [1, 2], [1, 3]],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let original = editor.circuit.clone();
        editor.selection.insert(Item::Wire(2));
        editor.delete();
        let after = editor.circuit.clone();
        assert_eq!(after.wires, original.wires[..2]);
        assert_eq!(after.connections.bends.len(), 1);
        editor.history(false);
        assert_eq!(editor.circuit, original);
        editor.history(true);
        assert_eq!(editor.circuit, after);
    }

    #[test]
    fn native_clipboard_events_copy_and_paste_circuit_selection() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        let mut part = cirtam_core::circuit::Component::new(Kind::Resistor, Point(0, 0));
        part.label = "R1".into();
        part.rotation = 1;
        wiring::add_component(&mut editor.circuit, part).unwrap();
        editor.selection.insert(Item::Component(0));
        frame(&mut editor, &ctx, vec![]);
        frame(&mut editor, &ctx, vec![egui::Event::Copy]);
        frame(
            &mut editor,
            &ctx,
            vec![egui::Event::Paste(CIRCUIT_CLIPBOARD_MARKER.into())],
        );
        assert_eq!(editor.circuit.components[1].label, "R1");
        assert_eq!(editor.circuit.components[1].rotation, 1);
        assert_ne!(
            editor.circuit.components[0].at,
            editor.circuit.components[1].at
        );
        assert_ne!(
            editor.circuit.connections.terminals[0],
            editor.circuit.connections.terminals[1]
        );
    }

    fn command_key(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
        }
    }

    #[test]
    fn cut_undo_redo_and_paste_preserve_a_wired_selection() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap(),
            ..Editor::default()
        };
        editor.circuit.components[1].params = ComponentParams::Resistor {
            ohms: 1000.0,
            tolerance_percent: Some(5.0),
            power_watts: Some(0.25),
            actual_ohms: Some(1007.25),
        };
        let original = editor.circuit.clone();
        editor
            .selection
            .extend((0..original.components.len()).map(Item::Component));
        editor
            .selection
            .extend((0..original.wires.len()).map(Item::Wire));

        frame(&mut editor, &ctx, vec![]);
        let output = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::Cut, command_key(Key::X)],
        );
        assert_eq!(output.platform_output.commands.iter().filter(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text == CIRCUIT_CLIPBOARD_MARKER)
        }).count(), 1);
        assert_eq!(editor.notice, "Selection cut.");
        assert!(editor.selection.is_empty());
        assert!(editor.circuit.components.is_empty() && editor.circuit.wires.is_empty());
        assert_eq!(editor.undo.len(), 1);
        let empty = editor.circuit.clone();

        frame(&mut editor, &ctx, vec![command_key(Key::Z)]);
        assert_eq!(editor.circuit, original);
        frame(&mut editor, &ctx, vec![command_key(Key::Y)]);
        assert_eq!(editor.circuit, empty);

        frame(
            &mut editor,
            &ctx,
            vec![egui::Event::Paste(CIRCUIT_CLIPBOARD_MARKER.into())],
        );
        assert_eq!(editor.circuit.components, original.components);
        assert_eq!(editor.circuit.wires, original.wires);
        assert_eq!(
            wiring::counts(&editor.circuit)
                .into_values()
                .collect::<HashSet<_>>(),
            wiring::counts(&original)
                .into_values()
                .collect::<HashSet<_>>()
        );
        let pasted = solver::solve(&editor.circuit).unwrap();
        let before = solver::solve(&original).unwrap();
        for (actual, expected) in pasted.readings.iter().zip(before.readings) {
            assert!((actual.voltage - expected.voltage).abs() < 1e-10);
            assert_eq!(actual.current, expected.current);
        }
    }

    #[test]
    fn focused_details_field_handles_cut() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 0)),
        )
        .unwrap();
        editor.selection.insert(Item::Component(0));
        editor.open_details(0, true);
        let original = editor.circuit.clone();
        frame(&mut editor, &ctx, vec![]);
        assert!(editor.other_keyboard_focus(&ctx));
        frame(&mut editor, &ctx, vec![command_key(Key::A)]);
        let output = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::Cut, command_key(Key::X)],
        );
        assert!(editor.details.as_ref().unwrap().value.is_empty());
        assert!(output.platform_output.commands.iter().any(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text == "1000")
        }));
        assert_eq!(editor.circuit, original);
        assert!(editor.clipboard.is_none());
        assert!(editor.undo.is_empty());
    }

    #[test]
    fn cut_menu_keeps_existing_clipboard_on_junction_only_or_failed_cut() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap(),
            ..Editor::default()
        };
        editor.selection.insert(Item::Component(0));
        click_text(&mut editor, &ctx, "Edit");
        click_text(&mut editor, &ctx, "Cut");
        assert_eq!(editor.circuit.components.len(), 5);
        let clipboard = editor.clipboard.clone();
        let after_cut = editor.circuit.clone();

        let (&node, _) = wiring::counts(&editor.circuit)
            .iter()
            .find(|(_, (_, count))| *count > 2)
            .unwrap();
        editor.selection.insert(Item::Node(node));
        frame(&mut editor, &ctx, vec![command_key(Key::X)]);
        assert_eq!(editor.circuit, after_cut);
        assert_eq!(editor.undo.len(), 1);
        assert!(editor.clipboard == clipboard);

        editor.selection.insert(Item::Component(0));
        // Force geometry validation after deletion to fail on an unselected wire.
        editor.circuit.wires[0].1 = editor.circuit.wires[0].0;
        let invalid = editor.circuit.clone();
        editor.copy_selection(&ctx, ClipboardAction::Cut);
        assert_eq!(editor.circuit, invalid);
        assert_eq!(editor.undo.len(), 1);
        assert!(editor.clipboard == clipboard);
    }

    #[test]
    fn group_transforms_keep_divider_geometry_polarity_and_readings() {
        use cirtam_core::circuit::Wire;

        let original = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let (&bend, _) = wiring::counts(&original)
            .iter()
            .find(|(_, (point, _))| *point == Point(-6, -5))
            .unwrap();
        assert!(original.connections.bends.contains(&bend));
        let readings = solver::solve(&original).unwrap().readings;
        let selection: HashSet<_> = (0..original.components.len())
            .map(Item::Component)
            .chain((0..original.wires.len()).map(Item::Wire))
            .collect();

        type PointTransform = fn(Point) -> Point;
        let cases: [(Transform, PointTransform); 3] = [
            (Transform::Rotate, |Point(x, y)| Point(4 - y, x - 1)),
            (Transform::MirrorHorizontal, |Point(x, y)| Point(5 - x, y)),
            (Transform::MirrorVertical, |Point(x, y)| Point(x, 2 - y)),
        ];
        for (transform, map) in cases {
            let ctx = egui::Context::default();
            let mut editor = Editor {
                circuit: original.clone(),
                selection: selection.clone(),
                ..Editor::default()
            };
            match transform {
                Transform::Rotate => {
                    frame(&mut editor, &ctx, vec![]);
                    frame(&mut editor, &ctx, vec![key(Key::R)]);
                }
                Transform::MirrorHorizontal | Transform::MirrorVertical => {
                    click_text(&mut editor, &ctx, "Edit");
                    click_text(&mut editor, &ctx, "Mirror");
                    let direction = match transform {
                        Transform::MirrorHorizontal => "Horizontal",
                        _ => "Vertical",
                    };
                    click_text(&mut editor, &ctx, direction);
                }
            }
            let moved = editor.circuit.clone();
            assert_eq!(moved.connections, original.connections);
            assert_eq!(
                moved.wires,
                original
                    .wires
                    .iter()
                    .map(|&Wire(a, b)| Wire(map(a), map(b)))
                    .collect::<Vec<_>>()
            );
            for (before, after) in original.components.iter().zip(&moved.components) {
                assert_eq!(after.at, map(before.at));
                assert!(before.terminals().map(map).eq(after.terminals()));
            }
            for (actual, expected) in solver::solve(&moved)
                .unwrap()
                .readings
                .iter()
                .zip(&readings)
            {
                assert_eq!(actual.voltage, expected.voltage);
                assert_eq!(actual.current, expected.current);
                assert_eq!(actual.resistor_power, expected.resistor_power);
            }
            assert_eq!(editor.undo.len(), 1);
            editor.history(false);
            assert_eq!(editor.circuit, original);
            editor.history(true);
            assert_eq!(editor.circuit, moved);
        }
        let mut circuit = original.clone();
        for _ in 0..4 {
            circuit = wiring::transformed(&circuit, &selection, Transform::Rotate).unwrap();
        }
        assert_eq!(circuit, original);
    }

    #[test]
    fn partial_transform_keeps_moving_terminal_ids_and_fixed_source_wiring_connected() {
        let circuit = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let selection = HashSet::from([Item::Component(0), Item::Wire(0)]);
        let links = &circuit.connections;
        let moved = wiring::transformed(&circuit, &selection, Transform::Rotate).unwrap();
        assert_eq!(moved.connections.terminals, links.terminals);
        assert_eq!(moved.components[1..], circuit.components[1..]);
        assert_eq!(moved.wires[2..circuit.wires.len()], circuit.wires[2..]);
        let before = solver::solve(&circuit).unwrap();
        let after = solver::solve(&moved).unwrap();
        for (actual, expected) in after.readings.iter().zip(before.readings) {
            assert!((actual.voltage - expected.voltage).abs() < 1e-10);
            assert!(
                (actual.current.unwrap_or_default() - expected.current.unwrap_or_default()).abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn transform_outside_the_grid_keeps_circuit_and_history() {
        use cirtam_core::circuit::Wire;

        let mut editor = Editor {
            circuit: Circuit {
                wires: vec![Wire(Point(99_998, 0), Point(99_998, 8))],
                connections: cirtam_core::topology::Connections {
                    wires: vec![[0, 1]],
                    ..Default::default()
                },
                ..Circuit::default()
            },
            ..Editor::default()
        };
        editor.selection.insert(Item::Wire(0));
        let before = editor.circuit.clone();
        editor.orient(Transform::Rotate);
        assert_eq!(editor.circuit, before);
        assert!(editor.selection.contains(&Item::Wire(0)));
        assert!(editor.undo.is_empty());
        assert!(!editor.notice.is_empty());
    }

    #[test]
    fn diagnostics_window_opens_in_lower_right() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        editor.run();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while editor.current_diagnostics().is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "DC diagnostics did not arrive"
            );
            frame(&mut editor, &ctx, vec![]);
            std::thread::yield_now();
        }
        frame(&mut editor, &ctx, vec![]);
        let bounds = ctx
            .memory(|memory| memory.area_rect(egui::Id::new("diagnostics-window")))
            .expect("missing-ground diagnostic opens the window");
        assert!(
            bounds.center().x > 650.0 && bounds.center().y > 450.0,
            "{bounds:?}"
        );
        assert!(
            bounds.right() <= 1000.0 && bounds.bottom() < 700.0,
            "{bounds:?}"
        );
    }

    #[test]
    fn save_shortcut_uses_keypress_modifiers_and_rejects_ambiguity() {
        let command = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let shifted = egui::Modifiers {
            shift: true,
            ..command
        };
        let press = |modifiers| egui::Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };

        // Shift can be released before the frame is processed.
        let released_shift = egui::Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: command,
        };
        assert_eq!(save_shortcut(&[press(shifted), released_shift]), Some(true));
        assert_eq!(save_shortcut(&[press(command)]), Some(false));
        assert_eq!(save_shortcut(&[press(egui::Modifiers::NONE)]), None);
        assert_eq!(save_shortcut(&[press(shifted), press(command)]), None);
        assert_eq!(save_shortcut(&[]), None);
    }

    #[test]
    fn modified_wire_shortcut_bypasses_search() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        frame(&mut editor, &ctx, vec![]);
        let modifiers = egui::Modifiers {
            ctrl: true,
            command: true,
            shift: true,
            ..Default::default()
        };
        let _ = ctx.run(
            egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key: Key::W,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ctx| editor.frame(ctx),
        );
        assert!(matches!(editor.tool, Tool::Wire(None)));
        assert!(editor.palette.is_none());
    }

    #[test]
    fn modified_wire_and_history_shortcuts_use_keypress_modifiers() {
        let command = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let shifted = egui::Modifiers {
            shift: true,
            ..command
        };
        let press = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };

        for frame_modifiers in [command, shifted, egui::Modifiers::NONE] {
            let ctx = egui::Context::default();
            let mut editor = Editor::default();
            frame(&mut editor, &ctx, vec![]);
            let _ = ctx.run(
                egui::RawInput {
                    modifiers: frame_modifiers,
                    events: vec![press(Key::W, shifted)],
                    ..Default::default()
                },
                |ctx| editor.frame(ctx),
            );
            assert!(matches!(editor.tool, Tool::Wire(None)));
            assert!(editor.palette.is_none());

            editor.tool = Tool::Select;
            editor.change(|circuit| {
                wiring::add_component(circuit, Component::new(Kind::Resistor, Point(0, 0)))
                    .unwrap();
            });
            let changed = editor.circuit.clone();
            editor.history(false);
            assert!(editor.circuit.components.is_empty());
            let _ = ctx.run(
                egui::RawInput {
                    modifiers: frame_modifiers,
                    events: vec![press(Key::Z, shifted)],
                    ..Default::default()
                },
                |ctx| editor.frame(ctx),
            );
            assert_eq!(editor.circuit, changed);
            assert!(editor.redo.is_empty());
            assert_eq!(editor.undo.len(), 1);

            frame(
                &mut editor,
                &ctx,
                vec![egui::Event::Key {
                    key: Key::Z,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: command,
                }],
            );
            let _ = ctx.run(
                egui::RawInput {
                    modifiers: frame_modifiers,
                    events: vec![press(Key::Z, command)],
                    ..Default::default()
                },
                |ctx| editor.frame(ctx),
            );
            assert!(editor.circuit.components.is_empty());
            let _ = ctx.run(
                egui::RawInput {
                    modifiers: frame_modifiers,
                    events: vec![press(Key::Y, command)],
                    ..Default::default()
                },
                |ctx| editor.frame(ctx),
            );
            assert_eq!(editor.circuit, changed);
        }

        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        frame(&mut editor, &ctx, vec![]);
        let alt_shifted = egui::Modifiers {
            alt: true,
            ..shifted
        };
        let _ = ctx.run(
            egui::RawInput {
                modifiers: shifted,
                events: vec![
                    press(Key::W, alt_shifted),
                    press(Key::Z, egui::Modifiers::NONE),
                ],
                ..Default::default()
            },
            |ctx| editor.frame(ctx),
        );
        assert!(matches!(editor.tool, Tool::Select));
        assert!(editor.undo.is_empty() && editor.redo.is_empty());
    }

    #[test]
    fn canvas_typing_keeps_rotate_shortcut_for_placement_and_selection() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        editor.place(Kind::Voltage);
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(egui::pos2(500.0, 350.0))],
        );
        frame(
            &mut editor,
            &ctx,
            vec![key(Key::R), egui::Event::Text("r".into())],
        );
        assert!(matches!(
            editor.tool,
            Tool::Place {
                kind: Kind::Voltage,
                rotation: 1
            }
        ));
        assert!(editor.palette.is_none());
        assert!(editor.circuit.components.is_empty());
        frame(
            &mut editor,
            &ctx,
            vec![
                key(Key::Escape),
                egui::Event::Key {
                    key: Key::R,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert!(matches!(editor.tool, Tool::Select));

        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Voltage, Point(0, 0)),
        )
        .unwrap();
        editor.selection.insert(Item::Component(0));
        frame(&mut editor, &ctx, vec![]);
        frame(
            &mut editor,
            &ctx,
            vec![key(Key::R), egui::Event::Text("r".into())],
        );
        assert_eq!(editor.circuit.components[0].rotation, 1);
        assert!(editor.palette.is_none());
    }

    #[test]
    fn step_source_details_validate_and_apply_initial_final_and_transition() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::StepVoltage, Point(0, 0)),
        )
        .unwrap();
        editor.open_details(0, false);
        let output = sample_ui_frame(&mut editor, &ctx);
        for label in ["Initial voltage", "Final voltage", "Transition time"] {
            assert!(shows_text(&output, label), "{label}");
        }

        let mut details = editor.details.take().unwrap();
        details.value = "-2.5".into();
        details.final_voltage = "5k".into();
        details.transition_time = "10m".into();
        editor.apply_details(&mut details);
        assert!(details.error.is_none(), "{:?}", details.error);
        let ComponentParams::StepVoltage {
            initial_volts,
            final_volts,
            transition_seconds,
        } = editor.circuit.components[0].params
        else {
            panic!("expected step voltage");
        };
        assert_eq!(initial_volts, -2.5);
        assert_eq!(final_volts, 5000.0);
        assert!((transition_seconds - 0.01).abs() < 1e-12);

        let edited = editor.circuit.clone();
        for (initial, final_voltage, transition_time) in [
            ("Inf", "10", "0"),
            ("0", "NaN", "0"),
            ("0", "10", "-1"),
            ("0", "10", "oops"),
        ] {
            details.value = initial.into();
            details.final_voltage = final_voltage.into();
            details.transition_time = transition_time.into();
            editor.apply_details(&mut details);
            assert!(
                details.error.is_some(),
                "{initial} {final_voltage} {transition_time}"
            );
            assert_eq!(editor.circuit, edited);
        }

        details.value = "0".into();
        details.final_voltage = "10".into();
        details.transition_time = "0".into();
        editor.apply_details(&mut details);
        assert!(details.error.is_none());
        assert_eq!(
            editor.circuit.components[0].params,
            ComponentParams::StepVoltage {
                initial_volts: 0.0,
                final_volts: 10.0,
                transition_seconds: 0.0,
            }
        );
    }

    fn step_source_circuit() -> Circuit {
        let mut circuit =
            persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        circuit.components[0].params = ComponentParams::default_for(Kind::StepVoltage);
        circuit
    }

    #[test]
    fn live_rc_run_shows_transient_samples_and_supports_run_controls() {
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        for source_kind in [Kind::StepVoltage, Kind::Voltage] {
            let ctx = egui::Context::default();
            let mut circuit = rc.clone();
            if source_kind == Kind::Voltage {
                circuit.components[0].params = ComponentParams::Voltage { volts: 10.0 };
            }
            let mut editor = Editor {
                saved: circuit.clone(),
                circuit: circuit.clone(),
                sampling: Settings {
                    mode: simulation::Mode::Live,
                    speed: 0.005,
                    ..Settings::default()
                },
                ..Editor::default()
            };

            click_text(&mut editor, &ctx, "Simulation");
            click_text(&mut editor, &ctx, "Run");
            assert!(editor.notice.is_empty(), "{}", editor.notice);
            wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());
            let output = frame(&mut editor, &ctx, vec![]);
            assert!(shows_text(&output, "Transient samples"));
            assert!(shows_text(&output, "C1"));

            editor.open_details(0, false);
            let details = sample_ui_frame(&mut editor, &ctx);
            assert!(shows_text(&details, "Transient power"));
            assert!(!shows_text(&details, "Live source value"));
            assert!(!shows_text(&details, "Queue for next step"));

            click_text(&mut editor, &ctx, "Simulation");
            click_text(&mut editor, &ctx, "Pause");
            wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
            let paused_step = editor.latest_sample().unwrap().step;
            assert!(shows_text(
                &frame(&mut editor, &ctx, vec![]),
                "Live · Paused"
            ));

            click_text(&mut editor, &ctx, "Simulation");
            click_text(&mut editor, &ctx, "Resume");
            wait_for_run(&mut editor, |run| {
                run.snapshot.state == State::Running
                    && run.snapshot.latest.as_ref().unwrap().step > paused_step
            });
            click_text(&mut editor, &ctx, "Simulation");
            click_text(&mut editor, &ctx, "Stop");
            assert!(editor.design());
            assert!(editor.latest_sample().is_none());
            assert_eq!(editor.circuit, circuit);
        }
    }

    #[test]
    fn timed_step_source_run_reports_transient_results() {
        let ctx = egui::Context::default();
        let circuit = step_source_circuit();
        let edited = circuit.clone();
        let mut editor = Editor {
            saved: circuit.clone(),
            circuit,
            sampling: Settings {
                timestep: 0.1,
                end: 0.2,
                ..Settings::default()
            },
            ..Editor::default()
        };

        editor.run();
        assert!(!editor.design());
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        let sample = editor.latest_sample().unwrap();
        assert_eq!(sample.time, 0.2);
        assert_eq!(sample.solution.readings[0].voltage, 10.0);
        assert_eq!(
            editor.active_run().unwrap().snapshot.analysis,
            AnalysisKind::Transient
        );
        assert_eq!(editor.circuit, edited);

        editor.open_details(0, false);
        let output = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&output, "Reading at 0.200000000 s"));
        assert!(shows_text(&output, "Transient power"));
        let status = frame(&mut editor, &ctx, vec![]);
        assert!(status.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text.starts_with("Last transient")
        )));
    }

    #[test]
    fn capacitor_details_keep_the_previous_value_on_invalid_input() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Capacitor, Point(0, 0)),
        )
        .unwrap();
        editor.open_details(0, false);
        assert!(shows_text(
            &sample_ui_frame(&mut editor, &ctx),
            "Capacitance"
        ));
        let mut details = editor.details.take().unwrap();
        let cap_farads = |part: &Component| match part.params {
            ComponentParams::Capacitor { farads } => farads,
            _ => panic!("expected capacitor"),
        };
        for (input, farads) in [("10 µF", 1e-5_f64), ("100 nF", 1e-7)] {
            details.value = input.into();
            editor.apply_details(&mut details);
            assert!(details.error.is_none());
            assert!((cap_farads(&editor.circuit.components[0]) / farads - 1.0).abs() < 1e-12);
        }
        let edited = editor.circuit.clone();
        for input in ["0", "-5 µF", "NaN", "1e308 GF", "1e-320 pF"] {
            details.value = input.into();
            editor.apply_details(&mut details);
            assert!(details.error.is_some(), "{input}");
            assert_eq!(editor.circuit, edited);
        }
        editor.history(false);
        assert!((cap_farads(&editor.circuit.components[0]) / 1e-5 - 1.0).abs() < 1e-12);
    }

    fn temp_crtm_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cirtam-{tag}-{}-{}.crtm",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn wired_capacitor_saves_and_reopens_for_timed_transient_runs() {
        let path = temp_crtm_path("capacitor-save");
        let original = include_str!("../../../examples/divider.crtm");
        std::fs::write(&path, original).unwrap();
        let circuit = persistence::decode(original).unwrap();
        let mut editor = Editor {
            saved: circuit.clone(),
            circuit,
            path: Some(path.clone()),
            ..Editor::default()
        };
        let mut capacitor = Component::new(Kind::Capacitor, Point(15, 0));
        capacitor.rotation = 1;
        capacitor.label = "C1".into();
        capacitor.params = ComponentParams::Capacitor { farads: 4.7e-6 };
        editor
            .try_change(|c| wiring::add_component(c, capacitor))
            .unwrap();
        let index = editor.circuit.components.len() - 1;
        editor
            .try_change(|c| {
                let target = |part: usize, terminal: usize| {
                    wiring::Target::Node(
                        c.connections.terminals[part][terminal],
                        c.components[part].terminal(terminal),
                    )
                };
                let (from, to) = (target(0, 0), target(index, 0));
                wiring::connect(c, from, &[], to)
            })
            .unwrap();
        let edited = editor.circuit.clone();
        assert_ne!(editor.saved, edited);

        assert!(editor.save(false));
        assert_eq!(editor.saved, edited);
        assert_eq!(editor.path, Some(path.clone()));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        let reopened = persistence::decode(&text).unwrap();
        assert_eq!(reopened, edited);
        let part = &reopened.components[index];
        assert_eq!(
            (part.kind(), part.at, part.rotation),
            (Kind::Capacitor, Point(15, 0), 1)
        );
        assert_eq!(
            (part.label.as_str(), part.params),
            ("C1", ComponentParams::Capacitor { farads: 4.7e-6 })
        );
        assert_eq!(
            reopened.connections.terminals[index],
            edited.connections.terminals[index]
        );

        editor.run();
        assert!(!editor.design());
        wait_for_run(&mut editor, |run| {
            matches!(run.snapshot.state, State::Completed | State::Failed)
        });
        assert_eq!(editor.circuit, edited);
        let snapshot = &editor.active_run().unwrap().snapshot;
        assert_eq!(snapshot.analysis, AnalysisKind::Transient);
        assert_eq!(snapshot.state, State::Completed);
        let reading = snapshot.latest.as_ref().unwrap().solution.readings[index];
        assert!(reading.voltage.abs() < 1e-12);
        let diagnostics = solver::solve(&edited).unwrap_err();
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == Severity::Serious
                    && diagnostic.location == Some(Location::Component(index))
                    && diagnostic.message.contains("floating")
            }),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn failed_capacitor_save_keeps_the_file_and_unsaved_edits_until_repaired() {
        let path = temp_crtm_path("capacitor-repair");
        let divider = include_str!("../../../examples/divider.crtm");
        let original = divider
            .replacen(
                "\"components\": [",
                "\"components\": [{\"at\": [15, 0], \"rotation\": 1, \"label\": \"C1\", \
                 \"params\": {\"kind\": \"Capacitor\", \"farads\": 0}},",
                1,
            )
            .replacen("\"terminals\": [", "\"terminals\": [[100, 101],", 1);
        assert_ne!(original, divider);
        std::fs::write(&path, &original).unwrap();
        let circuit = persistence::decode(&original).unwrap();
        let index = 0;
        assert_eq!(circuit.components[index].kind(), Kind::Capacitor);
        let mut editor = Editor {
            saved: circuit.clone(),
            circuit,
            path: Some(path.clone()),
            ..Editor::default()
        };
        editor
            .try_change(|c| wiring::add_component(c, Component::new(Kind::Resistor, Point(15, 8))))
            .unwrap();
        let edited = editor.circuit.clone();

        assert!(!editor.save(false));
        let preserved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(preserved, original);
        assert!(editor
            .notice
            .contains("Capacitance must be greater than zero"));
        assert_ne!(editor.saved, edited);
        assert_eq!(editor.circuit, edited);

        editor.open_details(index, false);
        let mut details = editor.details.take().unwrap();
        details.value = "10 uF".into();
        editor.apply_details(&mut details);
        assert!(details.error.is_none());
        let ComponentParams::Capacitor { farads: repaired } =
            editor.circuit.components[index].params
        else {
            panic!("expected capacitor");
        };
        assert!((repaired / 1e-5 - 1.0).abs() < 1e-12);

        assert!(editor.save(false));
        let reopened = persistence::decode(&std::fs::read_to_string(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        let ComponentParams::Capacitor {
            farads: reopened_farads,
        } = reopened.components[index].params
        else {
            panic!("expected capacitor");
        };
        assert_eq!(reopened_farads.to_bits(), repaired.to_bits());
        assert_eq!(editor.saved, editor.circuit);
    }

    #[test]
    fn failed_capacitor_write_leaves_no_temp_file_and_stays_unsaved() {
        let dir = temp_crtm_path("capacitor-write").with_extension("");
        let target = dir.join("circuit.crtm");
        // A directory at the target makes the final rename fail after the temp file is written.
        std::fs::create_dir_all(&target).unwrap();
        let mut editor = Editor {
            path: Some(target.clone()),
            ..Editor::default()
        };
        editor
            .try_change(|c| wiring::add_component(c, Component::new(Kind::Capacitor, Point(0, 0))))
            .unwrap();
        let edited = editor.circuit.clone();

        let saved = editor.save(false);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        let target_is_dir = target.is_dir();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!saved);
        assert_eq!(leftovers, [std::ffi::OsString::from("circuit.crtm")]);
        assert!(target_is_dir);
        assert!(editor.notice.starts_with("Save failed."));
        assert_ne!(editor.saved, edited);
        assert_eq!(editor.circuit, edited);
    }

    #[test]
    fn transient_run_shows_transient_plot_while_keeping_readings_labels_diagnostics_and_history() {
        let ctx = egui::Context::default();
        let mut rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        rc.components[1].params = ComponentParams::Resistor {
            ohms: 1000.0,
            tolerance_percent: None,
            power_watts: Some(0.01),
            actual_ohms: None,
        };

        let mut editor = Editor {
            circuit: rc.clone(),
            saved: rc,
            sampling: Settings {
                mode: simulation::Mode::Timed,
                timestep: 1e-3,
                end: 10e-3,
                save_from: 5e-3,
                ..Settings::default()
            },
            ..Editor::default()
        };

        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        editor.open_details(2, false);
        let _ = frame(&mut editor, &ctx, vec![]);
        let transient_output = frame(&mut editor, &ctx, vec![]);

        let has_substring = |output: &egui::FullOutput, needle: &str| {
            output.shapes.iter().any(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text.contains(needle)
                )
            })
        };

        assert!(
            shows_text(&transient_output, "Transient samples"),
            "transient run must show the transient plot"
        );
        assert!(
            !shows_text(&transient_output, "DC operating-point samples"),
            "transient run must not show the DC plot"
        );
        assert!(shows_text(&transient_output, "Voltage"));
        assert!(shows_text(&transient_output, "Current"));
        assert!(shows_text(
            &transient_output,
            "Retained steps 5–10 (6 samples)"
        ));
        assert!(has_substring(&transient_output, "Last transient "));
        assert!(shows_text(&transient_output, "Transient power"));
        assert!(shows_text(&transient_output, "Reading at 0.010000000 s"));
        assert!(shows_text(&transient_output, "Diagnostics"));
        assert!(has_substring(&transient_output, "Transient dissipation of"));

        let run = editor.active_run().unwrap();
        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert_eq!(
            run.snapshot
                .history
                .iter()
                .map(|sample| sample.step)
                .collect::<Vec<_>>(),
            [5, 6, 7, 8, 9, 10]
        );
        let latest = run.snapshot.latest.as_ref().unwrap();
        assert!(latest.solution.readings[2].voltage > 6.0);
        assert!(latest.solution.readings[2].current.unwrap() > 0.003);

        // Existing DC plot and its Voltage / Current options stay intact for DC runs.
        editor.stop();
        let divider = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        editor.circuit = divider.clone();
        editor.saved = divider;
        editor.sampling = Settings {
            timestep: 0.1,
            ..Settings::default()
        };
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        let _ = frame(&mut editor, &ctx, vec![]);
        let dc_output = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&dc_output, "DC operating-point samples"));
        assert!(shows_text(&dc_output, "Voltage"));
        assert!(shows_text(&dc_output, "Current"));
    }

    #[test]
    fn saved_rc_example_defaults_to_capacitor_and_inspects_one_ms_readings_on_hover() {
        let ctx = egui::Context::default();
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let mut editor = Editor {
            circuit: rc.clone(),
            saved: rc,
            dynamic_search: true,
            sampling: Settings {
                mode: simulation::Mode::Timed,
                end: 2.5e-3,
                save_from: 0.0,
                ..Settings::default()
            },
            ..Editor::default()
        };

        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        let _ = frame(&mut editor, &ctx, vec![]);
        let initial_output = frame(&mut editor, &ctx, vec![]);

        assert!(shows_text(&initial_output, "Transient samples"));
        assert!(shows_text(&initial_output, "C1"));
        assert!(shows_text(
            &initial_output,
            "Hover over the plot to inspect a sample."
        ));

        let trace_points: Vec<egui::Pos2> = initial_output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Path(path)
                    if path.points.len() == 3 && (path.stroke.width - 1.6).abs() < 0.01 =>
                {
                    Some(path.points.clone())
                }
                _ => None,
            })
            .expect("plotted transient RC line");

        let one_ms_hover = egui::pos2(
            trace_points[0].x + 1.0,
            (trace_points[0].y + trace_points[2].y) * 0.5,
        );
        let hover_voltage = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(one_ms_hover)],
        );
        assert!(shows_text(&hover_voltage, "At 1 ms: 909.090909 mV"));
        assert!(editor.palette.is_none());

        let _ = click_text(&mut editor, &ctx, "Current");
        let hover_current = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(one_ms_hover)],
        );
        assert!(shows_text(&hover_current, "At 1 ms: 9.090909 mA"));

        let combo_pos = hover_current
            .shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "C1" => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()).center())
                }
                _ => None,
            })
            .expect("trace component selector");
        let _ = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(combo_pos)],
        );
        let _ = frame(&mut editor, &ctx, vec![primary_button(combo_pos, true)]);
        let _ = frame(&mut editor, &ctx, vec![primary_button(combo_pos, false)]);
        let _ = click_text(&mut editor, &ctx, "Ground #4");
        let _ = click_text(&mut editor, &ctx, "Current");
        let ground_hover = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(one_ms_hover)],
        );
        assert!(shows_text(&ground_hover, "Ground #4"));
        assert!(!shows_text(
            &ground_hover,
            "No retained samples for this reading."
        ));
        assert!(shows_text(&ground_hover, "At 1 ms: 0 V"));
    }

    #[test]
    fn failed_open_preserves_current_document_history_and_unsaved_state() {
        let divider_raw = include_str!("../../../examples/divider.crtm");
        let original = persistence::decode(divider_raw).unwrap();
        let current_path = temp_crtm_path("open-current");
        let mut editor = Editor {
            saved: original.clone(),
            circuit: original.clone(),
            path: Some(current_path.clone()),
            ..Editor::default()
        };
        editor.change(|circuit| {
            circuit.components[0].params = ComponentParams::Voltage { volts: 12.0 };
        });
        let edited = editor.circuit.clone();
        let undo_before = editor.undo.clone();
        let redo_before = editor.redo.clone();
        assert_ne!(editor.saved, edited);

        for (tag, contents, expected) in [
            (
                "v2",
                divider_raw.replacen("\"version\": 3", "\"version\": 2", 1),
                "version 2",
            ),
            (
                "cirmat",
                divider_raw.replacen("\"format\": \"cirtam\"", "\"format\": \"cirmat\"", 1),
                "cirmat",
            ),
            (
                "extra-field",
                divider_raw.replacen(
                    "\"kind\": \"Ground\"",
                    "\"kind\": \"Ground\", \"extra\": 1",
                    1,
                ),
                "unknown field",
            ),
            (
                "duplicate-key",
                divider_raw.replacen("\"ohms\": 1000", "\"ohms\": 1000, \"ohms\": 2000", 1),
                "duplicate field",
            ),
        ] {
            let bad_path = temp_crtm_path(tag);
            std::fs::write(&bad_path, &contents).unwrap();
            editor.load_document(Some(bad_path.clone()));
            std::fs::remove_file(&bad_path).unwrap();

            assert!(
                editor.notice.starts_with("Open failed.") && editor.notice.contains(expected),
                "{tag}: {}",
                editor.notice
            );
            assert_eq!(editor.circuit, edited, "{tag}");
            assert_eq!(editor.saved, original, "{tag}");
            assert_eq!(editor.path, Some(current_path.clone()), "{tag}");
            assert_eq!(editor.undo, undo_before, "{tag}");
            assert_eq!(editor.redo, redo_before, "{tag}");
            assert_ne!(editor.saved, editor.circuit, "{tag}");
        }
    }

    #[test]
    fn pasting_a_malformed_resistor_fails_without_modifying_circuit_or_history() {
        for (malformed_params, expected) in [
            (
                ComponentParams::Resistor {
                    ohms: 1.5e308,
                    tolerance_percent: Some(50.0),
                    power_watts: None,
                    actual_ohms: None,
                },
                "exceeds the numeric range",
            ),
            (
                ComponentParams::Resistor {
                    ohms: -10.0,
                    tolerance_percent: Some(5.0),
                    power_watts: None,
                    actual_ohms: None,
                },
                "greater than zero",
            ),
        ] {
            let mut editor = Editor::default();
            let mut resistor = Component::new(Kind::Resistor, Point(0, 0));
            resistor.params = malformed_params;
            wiring::add_component(&mut editor.circuit, resistor).unwrap();
            editor.selection.insert(Item::Component(0));
            editor.copy_selection(&egui::Context::default(), ClipboardAction::Copy);
            let before = editor.circuit.clone();

            editor.paste();
            assert!(editor.notice.contains(expected), "{}", editor.notice);
            assert_eq!(editor.circuit, before);
            assert!(editor.undo.is_empty());
        }
    }

    #[test]
    fn analysis_auto_updates_on_edits_and_undo_while_manual_selection_persists() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
        let initial = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&initial, "Auto (DC)"));
        assert!(shows_text(&initial, "Last DC —"));

        // Adding a capacitor updates Auto resolution and status bar immediately.
        editor
            .try_change(|c| wiring::add_component(c, Component::new(Kind::Capacitor, Point(0, 0))))
            .unwrap();
        assert_eq!(editor.resolved_analysis(), AnalysisKind::Transient);
        let with_cap = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&with_cap, "Auto (Transient)"));
        assert!(shows_text(&with_cap, "Last transient —"));

        // Undo and Redo refresh Auto resolution without altering preference.
        editor.history(false);
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
        let undone = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&undone, "Auto (DC)"));
        assert!(shows_text(&undone, "Last DC —"));

        editor.history(true);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::Transient);
        assert!(shows_text(
            &frame(&mut editor, &ctx, vec![]),
            "Auto (Transient)"
        ));

        // Switching to manual DC does not modify schematic, undo/redo, or unsaved status.
        editor.saved = editor.circuit.clone();
        let undo_before = editor.undo.clone();
        let redo_before = editor.redo.clone();
        let circuit_before = editor.circuit.clone();
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        assert_eq!(editor.circuit, circuit_before);
        assert_eq!(editor.saved, editor.circuit);
        assert_eq!(editor.undo, undo_before);
        assert_eq!(editor.redo, redo_before);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
        assert!(shows_text(
            &frame(&mut editor, &ctx, vec![]),
            "DC Operating Point"
        ));

        // Manual selection persists when transient components are removed and re-added.
        editor.selection.insert(Item::Component(0));
        editor.delete();
        assert_eq!(
            editor.sampling.analysis,
            AnalysisPreference::DcOperatingPoint
        );
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
        editor
            .try_change(|c| {
                wiring::add_component(c, Component::new(Kind::StepVoltage, Point(0, 0)))
            })
            .unwrap();
        assert_eq!(
            editor.sampling.analysis,
            AnalysisPreference::DcOperatingPoint
        );
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
    }

    #[test]
    fn analysis_changes_block_during_active_run_and_invalidate_completed_or_failed_results() {
        let ctx = egui::Context::default();
        let divider = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let mut editor = Editor {
            circuit: divider.clone(),
            saved: divider,
            sampling: Settings {
                mode: simulation::Mode::Live,
                timestep: 60.0,
                ..Settings::default()
            },
            ..Editor::default()
        };
        editor.settings_open = true;

        // Running & Paused: analysis changes are blocked and already-open Settings closes.
        editor.run();
        let _ = frame(&mut editor, &ctx, vec![]);
        assert!(!editor.settings_open);
        assert!(!editor.can_change_analysis());
        assert!(!editor.set_analysis_preference(AnalysisPreference::Transient));
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());

        let Simulation::Active(run) = &mut editor.simulation else {
            panic!("expected active Live run")
        };
        run.pause();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
        assert!(!editor.can_change_analysis());
        assert!(!editor.set_analysis_preference(AnalysisPreference::Transient));
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert!(!editor.design());

        // Stop, make an unsaved edit + undo entry + notice, then run Timed to Completed.
        editor.stop();
        editor.change(|c| {
            c.components[0].params = ComponentParams::Voltage { volts: 12.0 };
        });
        let edited = editor.circuit.clone();
        let undo_before = editor.undo.clone();
        let redo_before = editor.redo.clone();
        editor.sampling.mode = simulation::Mode::Timed;
        editor.sampling.timestep = 0.1;
        editor.sampling.end = 0.2;
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        editor.open_details(0, false);
        editor.notice = "Keep unrelated notice".into();
        let completed_out = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&completed_out, "DC operating-point samples"));
        assert!(editor.last_solve.is_some());

        // Reselecting the already-selected preference is a no-op and keeps results intact.
        assert!(editor.can_change_analysis());
        assert!(!editor.set_analysis_preference(AnalysisPreference::Auto));
        assert!(!editor.design());
        assert!(editor.latest_sample().is_some());
        assert!(editor.last_solve.is_some());

        // Switching Completed -> Transient clears run, plot, details, last_solve; preserves circuit/undo/dirty/notice.
        assert!(editor.set_analysis_preference(AnalysisPreference::Transient));
        assert!(editor.design());
        assert!(editor.latest_sample().is_none());
        assert!(editor.solution().is_none());
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.details.is_none());
        assert!(editor.last_solve.is_none());
        assert_eq!(editor.circuit, edited);
        assert_ne!(editor.saved, editor.circuit);
        assert_eq!(editor.undo, undo_before);
        assert_eq!(editor.redo, redo_before);
        assert_eq!(editor.notice, "Keep unrelated notice");
        let after_switch = frame(&mut editor, &ctx, vec![]);
        assert!(!shows_text(&after_switch, "DC operating-point samples"));
        assert!(shows_text(&after_switch, "Last transient —"));

        // Failed manual DC on StepVoltage: switching via Simulation menu clears diagnostics and returns to Design.
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        editor.circuit = rc.clone();
        editor.saved = rc;
        editor.undo.clear();
        editor.redo.clear();
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Failed);
        assert!(!editor.current_diagnostics().is_empty());
        assert!(editor.can_change_analysis());

        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Auto (Transient)");
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert!(editor.design());
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.latest_sample().is_none());
        assert!(editor.last_solve.is_none());
        assert_eq!(editor.saved, editor.circuit);
        assert!(editor.undo.is_empty());
    }

    #[test]
    fn document_lifecycle_resets_to_auto_on_new_and_open_but_preserves_on_failed_open() {
        let valid_path = temp_crtm_path("analysis-open-ok");
        let bad_path = temp_crtm_path("analysis-open-bad");
        std::fs::write(&valid_path, include_str!("../../../examples/divider.crtm")).unwrap();
        std::fs::write(&bad_path, "{ not valid json").unwrap();

        let mut editor = Editor::default();
        assert!(editor.set_analysis_preference(AnalysisPreference::Transient));
        editor.last_solve = Some((AnalysisKind::Transient, Duration::from_millis(1)));

        // Failed open keeps manual preference and existing last_solve.
        editor.load_document(Some(bad_path.clone()));
        assert!(editor.notice.starts_with("Open failed."));
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Transient);
        assert!(editor.last_solve.is_some());

        // Successful open resets preference to Auto and clears last_solve.
        editor.load_document(Some(valid_path.clone()));
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);
        assert!(editor.last_solve.is_none());

        // New document also resets manual preference back to Auto.
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        editor.last_solve = Some((AnalysisKind::DcOperatingPoint, Duration::from_millis(2)));
        editor.load_document(None);
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert!(editor.last_solve.is_none());

        let _ = std::fs::remove_file(valid_path);
        let _ = std::fs::remove_file(bad_path);
    }

    #[test]
    fn status_bar_never_shows_stale_timing_and_avoids_repeating_toolbar_preference() {
        let ctx = egui::Context::default();
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let mut editor = Editor {
            circuit: rc.clone(),
            saved: rc,
            sampling: Settings {
                mode: simulation::Mode::Timed,
                timestep: 1e-3,
                end: 2e-3,
                ..Settings::default()
            },
            ..Editor::default()
        };

        // Before running, status bar shows resolved Transient label, not hardcoded DC.
        let before = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&before, "Last transient —"));
        assert!(!shows_text(&before, "Last DC —"));
        // "Auto (Transient)" appears only once (in the toolbar dropdown, not repeated in the status bar).
        let auto_count = before
            .shapes
            .iter()
            .filter(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text == "Auto (Transient)"
                )
            })
            .count();
        assert_eq!(auto_count, 1);

        // Run transient to populate last_solve, stop, then switch circuit to DC-only -> no stale timing.
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        let during = frame(&mut editor, &ctx, vec![]);
        assert!(during.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text.starts_with("Last transient ")
                && text.galley.job.text.ends_with(" ms")
        )));

        editor.stop();
        editor.circuit =
            persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let switched = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&switched, "Last DC —"));
        assert!(!switched.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text.starts_with("Last transient")
        )));
    }

    #[test]
    fn toolbar_dropdown_menu_and_settings_window_stay_synchronized() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap(),
            ..Editor::default()
        };

        // Click the Toolbar Analysis dropdown and select DC Operating Point.
        click_text(&mut editor, &ctx, "Auto (Transient)");
        click_text(&mut editor, &ctx, "DC Operating Point");
        assert_eq!(
            editor.sampling.analysis,
            AnalysisPreference::DcOperatingPoint
        );
        assert_eq!(editor.resolved_analysis(), AnalysisKind::DcOperatingPoint);

        // Open Simulation settings via Simulation menu and confirm it reflects DC Operating Point
        // while keeping Auto (Transient) accurate for the RC circuit.
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Settings…");
        assert!(editor.settings_open);
        let settings_frame = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&settings_frame, "Simulation settings"));
        assert!(shows_text(&settings_frame, "Resolved"));
        assert!(shows_text(&settings_frame, "DC Operating Point"));

        // Switch via the Settings Analysis ComboBox back to Auto (Transient): locate the
        // "DC Operating Point" text aligned with the Settings "Analysis" row.
        let analysis_row_y = text_rect(&settings_frame, "Analysis").center().y;
        let settings_combo = settings_frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "DC Operating Point" => {
                    let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                    ((rect.center().y - analysis_row_y).abs() < 8.0).then_some(rect.center())
                }
                _ => None,
            })
            .expect("settings Analysis dropdown");
        let _ = frame(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(settings_combo)],
        );
        let _ = frame(
            &mut editor,
            &ctx,
            vec![primary_button(settings_combo, true)],
        );
        let _ = frame(
            &mut editor,
            &ctx,
            vec![primary_button(settings_combo, false)],
        );
        click_text(&mut editor, &ctx, "Auto (Transient)");

        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(editor.resolved_analysis(), AnalysisKind::Transient);
        let synced = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&synced, "Auto (Transient)"));
        assert!(shows_text(&synced, "Transient"));
    }

    #[test]
    fn end_to_end_manual_dc_on_rc_manual_transient_on_divider_and_recovery_work_in_editor() {
        let ctx = egui::Context::default();

        // 1. Manual DC on reference RC (10 V DC -> 1 kOhm -> 10 uF -> Ground): matches core DC solver
        //    and displays exact voltage, current, and power in Details plus DC plot.
        let mut dc_rc =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        dc_rc.components[0].params = ComponentParams::Voltage { volts: 10.0 };
        let core_dc = solver::solve(&dc_rc).unwrap();

        let mut editor = Editor {
            circuit: dc_rc.clone(),
            saved: dc_rc.clone(),
            sampling: Settings {
                mode: simulation::Mode::Timed,
                timestep: 1e-3,
                end: 2e-3,
                ..Settings::default()
            },
            ..Editor::default()
        };
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        assert_eq!(
            editor.active_run().unwrap().snapshot.analysis,
            AnalysisKind::DcOperatingPoint
        );
        let sample = editor.latest_sample().unwrap();
        for (desktop, core) in sample.solution.readings.iter().zip(&core_dc.readings) {
            assert_eq!(desktop.voltage.to_bits(), core.voltage.to_bits());
            assert_eq!(desktop.current, core.current);
            assert_eq!(desktop.power(), core.power());
        }
        // Capacitor Details shows 10 V, 0 A, 0 W and DC plot window is shown.
        editor.open_details(2, false);
        let _ = frame(&mut editor, &ctx, vec![]);
        let cap_out = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&cap_out, "DC operating-point samples"));
        assert!(shows_text(&cap_out, "10 V"));
        assert!(shows_text(&cap_out, "0 A"));
        assert!(shows_text(&cap_out, "DC power"));
        assert!(shows_text(&cap_out, "0 W"));
        // Resistor Details shows 0 V, 0 A, 0 W.
        editor.open_details(1, false);
        let res_out = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&res_out, "0 V"));
        assert!(shows_text(&res_out, "0 A"));
        assert!(shows_text(&res_out, "DC dissipation"));
        assert!(shows_text(&res_out, "0 W"));

        // 2. Manual Transient on purely resistive divider (Timed & Live): constant readings,
        //    Transient samples plot, advancing time, and Live source editing blocked.
        editor.stop();
        let divider = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let divider_dc = solver::solve(&divider).unwrap();
        editor.circuit = divider.clone();
        editor.saved = divider;
        editor.sampling = Settings {
            analysis: AnalysisPreference::Transient,
            mode: simulation::Mode::Timed,
            timestep: 1e-3,
            end: 3e-3,
            ..Settings::default()
        };
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        editor.open_details(1, false);
        let _ = frame(&mut editor, &ctx, vec![]);
        let timed_out = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&timed_out, "Transient samples"));
        assert!(shows_text(&timed_out, "Transient dissipation"));
        assert!(shows_text(&timed_out, "5 V"));
        assert!(shows_text(&timed_out, "0.005 A"));
        let run = editor.active_run().unwrap();
        assert_eq!(run.snapshot.history.len(), 3);
        for entry in &run.snapshot.history {
            assert!(
                (entry.solution.readings[4].voltage - divider_dc.readings[4].voltage).abs() < 1e-12
            );
        }

        editor.stop();
        editor.sampling.mode = simulation::Mode::Live;
        editor.sampling.unlimited = true;
        editor.run();
        wait_for_run(&mut editor, |run| {
            run.snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 2)
        });
        assert!(!editor.active_run().unwrap().can_edit_sources());
        editor.open_details(0, false);
        let live_details = sample_ui_frame(&mut editor, &ctx);
        assert!(shows_text(&live_details, "Transient power"));
        assert!(!shows_text(&live_details, "Live source value"));

        // 3. Repeated switching and recovery from Failed manual DC on StepVoltage -> Transient -> DC.
        editor.stop();
        let step_rc =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        editor.circuit = step_rc.clone();
        editor.saved = step_rc;
        editor.sampling = Settings {
            analysis: AnalysisPreference::DcOperatingPoint,
            mode: simulation::Mode::Timed,
            timestep: 1e-3,
            end: 2e-3,
            ..Settings::default()
        };
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Failed);
        assert!(!editor.current_diagnostics().is_empty());

        // Recover by switching to Transient and running.
        assert!(editor.set_analysis_preference(AnalysisPreference::Transient));
        assert!(editor.design() && editor.current_diagnostics().is_empty());
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        assert_eq!(
            editor.active_run().unwrap().snapshot.analysis,
            AnalysisKind::Transient
        );
        assert!(editor.latest_sample().unwrap().solution.readings[2].voltage > 1.7);

        // Switch back to DC Operating Point: clears transient plot/readings cleanly.
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        assert!(editor.design() && editor.latest_sample().is_none() && editor.last_solve.is_none());
        let after_back = frame(&mut editor, &ctx, vec![]);
        assert!(!shows_text(&after_back, "Transient samples"));
        assert!(shows_text(&after_back, "Last DC —"));
    }

    #[test]
    fn switching_analysis_preserves_serialized_v3_document_resistor_samples_and_history() {
        let mut circuit =
            persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        let sampled_ohms: f64 = 1037.256789123456;
        circuit.components[1].params = ComponentParams::Resistor {
            ohms: 1000.0,
            tolerance_percent: Some(5.0),
            power_watts: Some(0.25),
            actual_ohms: Some(sampled_ohms),
        };
        let encoded_before = persistence::encode(&circuit).unwrap();

        let mut editor = Editor {
            circuit: circuit.clone(),
            saved: circuit.clone(),
            ..Editor::default()
        };
        for pref in [
            AnalysisPreference::DcOperatingPoint,
            AnalysisPreference::Transient,
            AnalysisPreference::Auto,
            AnalysisPreference::Transient,
        ] {
            assert!(editor.set_analysis_preference(pref));
            assert_eq!(editor.circuit, circuit);
            assert_eq!(editor.saved, editor.circuit);
            assert!(editor.undo.is_empty());
            assert!(editor.redo.is_empty());
            let encoded_after = persistence::encode(&editor.circuit).unwrap();
            assert_eq!(encoded_after, encoded_before);
            assert!(!encoded_after.contains("analysis"));
            let actual = match editor.circuit.components[1].params {
                ComponentParams::Resistor { actual_ohms, .. } => actual_ohms.unwrap(),
                _ => panic!("expected resistor"),
            };
            assert_eq!(actual.to_bits(), sampled_ohms.to_bits());
        }
    }

    fn series_capacitors_floating_midpoint() -> Circuit {
        use cirtam_core::circuit::Wire;
        use cirtam_core::topology::Connections;

        let mut source = Component::new(Kind::Voltage, Point(-6, 0));
        source.rotation = 1;
        source.params = ComponentParams::Voltage { volts: 10.0 };
        let mut c1 = Component::new(Kind::Capacitor, Point(0, -2));
        c1.params = ComponentParams::Capacitor { farads: 10e-6 };
        let mut c2 = Component::new(Kind::Capacitor, Point(6, 0));
        c2.rotation = 1;
        c2.params = ComponentParams::Capacitor { farads: 10e-6 };
        let mut ground = Component::new(Kind::Ground, Point(0, 6));
        ground.rotation = 1;

        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
                wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
                ..Default::default()
            },
            components: vec![source, c1, c2, ground],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    }

    #[test]
    fn transient_initialization_setting_persists_across_analysis_locks_on_runs_and_resets_on_new_open(
    ) {
        let ctx = egui::Context::default();
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let encoded_before = persistence::encode(&rc).unwrap();
        let mut editor = Editor {
            circuit: rc.clone(),
            saved: rc.clone(),
            ..Editor::default()
        };
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::Zero
        );

        // Open Simulation settings on Auto (Transient): Initialization selector is visible and defaults to Start at zero.
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Settings…");
        assert!(editor.settings_open);
        let settings_frame = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&settings_frame, "Initialization"));
        assert!(shows_text(&settings_frame, "Start at zero"));

        // Choose "Start from DC operating point" via Settings ComboBox without touching circuit or v3 serialization.
        click_text(&mut editor, &ctx, "Start at zero");
        click_text(&mut editor, &ctx, "Start from DC operating point");
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        assert_eq!(editor.circuit, rc);
        assert_eq!(editor.saved, editor.circuit);
        assert!(editor.undo.is_empty());
        assert_eq!(
            persistence::encode(&editor.circuit).unwrap(),
            encoded_before
        );

        // Switch Analysis to DC Operating Point: Initialization hides, preference stays preserved.
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        let dc_settings = frame(&mut editor, &ctx, vec![]);
        assert!(!shows_text(&dc_settings, "Initialization"));
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );

        // Switch back to Auto (Transient) and manual Transient: selector returns with DC init preserved.
        assert!(editor.set_analysis_preference(AnalysisPreference::Auto));
        let back_auto = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&back_auto, "Initialization"));
        assert!(shows_text(&back_auto, "Start from DC operating point"));
        assert!(editor.set_analysis_preference(AnalysisPreference::Transient));
        let back_manual = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&back_manual, "Initialization"));
        assert!(shows_text(&back_manual, "Start from DC operating point"));

        // Running and Paused runs block changes to transient initialization and close Settings.
        editor.sampling.mode = simulation::Mode::Live;
        editor.sampling.timestep = 1e-3;
        editor.sampling.speed = 0.05;
        editor.run();
        let _ = frame(&mut editor, &ctx, vec![]);
        assert!(!editor.settings_open);
        assert!(!editor.set_transient_initialization(TransientInitialization::Zero));
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());
        if let Simulation::Active(run) = &mut editor.simulation {
            run.pause();
        }
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
        assert!(!editor.set_transient_initialization(TransientInitialization::Zero));
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        editor.stop();

        // Failed Open preserves initialization; successful Open and New reset it to Start at zero.
        let valid_path = temp_crtm_path("init-open-ok");
        let bad_path = temp_crtm_path("init-open-bad");
        std::fs::write(
            &valid_path,
            include_str!("../../../examples/rc-charge.crtm"),
        )
        .unwrap();
        std::fs::write(&bad_path, "{ not valid json").unwrap();

        editor.load_document(Some(bad_path.clone()));
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );

        editor.load_document(Some(valid_path.clone()));
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::Zero
        );

        assert!(editor.set_transient_initialization(TransientInitialization::DcOperatingPoint));
        editor.load_document(None);
        assert_eq!(editor.sampling.analysis, AnalysisPreference::Auto);
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::Zero
        );

        let _ = std::fs::remove_file(valid_path);
        let _ = std::fs::remove_file(bad_path);
    }

    #[test]
    fn failed_dc_initialization_never_starts_a_run_preserves_state_and_shows_diagnostics() {
        let ctx = egui::Context::default();
        let floating = series_capacitors_floating_midpoint();
        let mut editor = Editor {
            circuit: floating.clone(),
            saved: floating,
            sampling: Settings {
                transient_init: TransientInitialization::DcOperatingPoint,
                mode: simulation::Mode::Timed,
                timestep: 1e-3,
                end: 2e-3,
                ..Settings::default()
            },
            last_solve: Some((AnalysisKind::Transient, Duration::from_millis(3))),
            ..Editor::default()
        };

        editor.run();
        assert!(editor.design());
        assert!(editor.active_run().is_none());
        assert!(editor.latest_sample().is_none());
        assert!(editor.solution().is_none());
        assert_eq!(
            editor.last_solve,
            Some((AnalysisKind::Transient, Duration::from_millis(3)))
        );
        assert!(editor.notice.contains("Transient DC initialization failed"));
        assert!(editor.current_diagnostics().iter().any(|d| {
            d.severity == Severity::Serious
                && d.location == Some(Location::Component(1))
                && d.message
                    .contains("floating during DC operating-point initialization")
        }));

        let _ = frame(&mut editor, &ctx, vec![]);
        let out = frame(&mut editor, &ctx, vec![]);
        assert!(shows_text(&out, "Diagnostics"));
        assert!(shows_text(&out, "Capacitor #2"));
        assert!(out.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text)
                if text
                    .galley
                    .job
                    .text
                    .contains("floating during DC operating-point initialization")
        )));
        assert!(!shows_text(&out, "Transient samples"));

        // Switching to Start at zero clears startup diagnostics and the failure notice, and lets the run complete.
        assert!(editor.set_transient_initialization(TransientInitialization::Zero));
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.notice.is_empty());
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        assert!(!editor.design());
        assert!((editor.latest_sample().unwrap().solution.readings[1].voltage - 5.0).abs() < 1e-12);

        // Escape, analysis changes, and circuit edits also clear the failure notice without touching unrelated notices.
        editor.stop();
        assert!(editor.set_transient_initialization(TransientInitialization::DcOperatingPoint));
        editor.run();
        assert_eq!(editor.notice, INIT_FAILED_NOTICE);
        let _ = frame(&mut editor, &ctx, vec![key(Key::Escape)]);
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.notice.is_empty());

        editor.run();
        assert_eq!(editor.notice, INIT_FAILED_NOTICE);
        assert!(editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint));
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.notice.is_empty());

        assert!(editor.set_analysis_preference(AnalysisPreference::Auto));
        editor.run();
        assert_eq!(editor.notice, INIT_FAILED_NOTICE);
        editor.change(|c| c.components[0].label = "Vsrc".into());
        assert!(editor.current_diagnostics().is_empty());
        assert!(editor.notice.is_empty());

        editor.run();
        assert_eq!(editor.notice, INIT_FAILED_NOTICE);
        editor.notice = "Saved circuit.crtm".into();
        assert!(editor.set_transient_initialization(TransientInitialization::Zero));
        assert!(editor.current_diagnostics().is_empty());
        assert_eq!(editor.notice, "Saved circuit.crtm");
    }

    #[test]
    fn simulation_menu_exposes_transient_initialization_after_completed_and_failed_runs() {
        let ctx = egui::Context::default();
        let rc = persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let mut editor = Editor {
            circuit: rc.clone(),
            saved: rc.clone(),
            sampling: Settings {
                mode: simulation::Mode::Timed,
                timestep: 1e-3,
                end: 2e-3,
                ..Settings::default()
            },
            ..Editor::default()
        };

        // Completed Timed transient run: Initialization is available in Simulation menu.
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Completed);
        editor.open_details(2, false);
        editor.notice = "Keep unrelated notice".into();
        assert!(editor.last_solve.is_some());

        // Reselecting the current initialization keeps completed results intact.
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Start at zero");
        assert!(!editor.design());
        assert!(editor.latest_sample().is_some());
        assert!(editor.last_solve.is_some());

        // Switching to Start from DC operating point clears completed run/plot/details/timing and returns to Design.
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Start from DC operating point");
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        assert!(editor.design());
        assert!(editor.latest_sample().is_none());
        assert!(editor.details.is_none());
        assert!(editor.last_solve.is_none());
        assert_eq!(editor.notice, "Keep unrelated notice");
        assert_eq!(editor.circuit, rc);
        assert!(editor.undo.is_empty());

        // Running and Paused Live runs keep Initialization disabled in Simulation menu.
        editor.sampling.mode = simulation::Mode::Live;
        editor.sampling.speed = 0.05;
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.latest.is_some());
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Start at zero");
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        assert!(!editor.design());
        click_text(&mut editor, &ctx, "Simulation");

        if let Simulation::Active(run) = &mut editor.simulation {
            run.pause();
        }
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Paused);
        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Start at zero");
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        assert!(!editor.design());
        click_text(&mut editor, &ctx, "Simulation");
        editor.stop();

        // Failed worker transient run (Start at zero on singular resistor): menu switch clears failure to Design.
        let mut singular = rc;
        singular.components[1].params = ComponentParams::Resistor {
            ohms: f64::MIN_POSITIVE,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        editor.circuit = singular.clone();
        editor.saved = singular;
        editor.sampling = Settings {
            mode: simulation::Mode::Timed,
            timestep: 1e-3,
            end: 2e-3,
            transient_init: TransientInitialization::Zero,
            ..Settings::default()
        };
        editor.run();
        wait_for_run(&mut editor, |run| run.snapshot.state == State::Failed);
        assert!(!editor.current_diagnostics().is_empty());

        click_text(&mut editor, &ctx, "Simulation");
        click_text(&mut editor, &ctx, "Start from DC operating point");
        assert_eq!(
            editor.sampling.transient_init,
            TransientInitialization::DcOperatingPoint
        );
        assert!(editor.design());
        assert!(editor.current_diagnostics().is_empty());

        // DC-resolved circuit hides Initialization in the Simulation menu.
        let divider = persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap();
        editor.circuit = divider.clone();
        editor.saved = divider;
        let menu = click_text(&mut editor, &ctx, "Simulation");
        assert!(!shows_text(&menu, "Initialization"));
    }
}
