use super::{ClipboardAction, Editor, FileAction, Item, Simulation, Tool, DIM};
use crate::{
    simulation::{Mode, State},
    simulation_ui,
    wiring::Transform,
};
use eframe::egui::{self, vec2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};

const BUTTON: f32 = 28.0;
const GAP: f32 = 2.0;
const SEPARATOR: f32 = 11.0;
const OVERFLOW: f32 = BUTTON + GAP;
// Fixed width fits the widest option ("DC Operating Point") so switching Auto (DC)
// <-> Auto (Transient) never shifts adjacent toolbar controls.
const ANALYSIS_COMBO_WIDTH: f32 = 152.0;
const ANALYSIS_CONTROL: f32 = ANALYSIS_COMBO_WIDTH + GAP * 2.0;
// Start and End labels plus two compact drag fields, with the separator before them.
const TIMED_FIELDS: f32 = 250.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cmd {
    Save,
    Open,
    Select,
    Wire,
    Rotate,
    MirrorHorizontal,
    MirrorVertical,
    Copy,
    Cut,
    Paste,
    Run,
    Stop,
}

use Cmd::*;

/// Toolbar groups in display order.
const GROUPS: [&[Cmd]; 5] = [
    &[Save, Open],
    &[Select, Wire],
    &[Rotate, MirrorHorizontal, MirrorVertical],
    &[Copy, Cut, Paste],
    &[Run, Stop],
];
/// Groups move into the overflow menu in this order; Run and Stop never do.
const OVERFLOW_ORDER: [usize; 4] = [3, 2, 1, 0];

fn group_width(group: &[Cmd]) -> f32 {
    group.len() as f32 * (BUTTON + GAP)
}

/// How many groups, in `OVERFLOW_ORDER`, must move into the overflow menu to fit `width`.
fn hidden_groups(width: f32, timed: bool) -> usize {
    let fields = if timed { TIMED_FIELDS } else { 0.0 };
    (0..=OVERFLOW_ORDER.len())
        .find(|&hidden| {
            let shown = GROUPS
                .iter()
                .enumerate()
                .filter(|(i, _)| !OVERFLOW_ORDER[..hidden].contains(i));
            let (count, buttons) =
                shown.fold((0, 0.0), |(n, w), (_, g)| (n + 1, w + group_width(g)));
            let overflow = if hidden > 0 { OVERFLOW } else { 0.0 };
            buttons + SEPARATOR * (count - 1) as f32 + ANALYSIS_CONTROL + fields + overflow <= width
        })
        .unwrap_or(OVERFLOW_ORDER.len())
}

impl Editor {
    fn run_state(&self) -> Option<(State, bool)> {
        self.active_run()
            .map(|run| (run.snapshot.state, run.pause_pending))
    }

    fn cmd_name(&self, cmd: Cmd) -> &'static str {
        match cmd {
            Save => "Save",
            Open => "Open",
            Select => "Select",
            Wire => "Wire",
            Rotate => "Rotate",
            MirrorHorizontal => "Mirror horizontally (left ↔ right)",
            MirrorVertical => "Mirror vertically (up ↔ down)",
            Copy => "Copy",
            Cut => "Cut",
            Paste => "Paste",
            Stop => "Stop",
            Run => match self.run_state() {
                Some((State::Running, _)) => "Pause",
                Some((State::Paused, _)) => "Resume",
                _ => "Run",
            },
        }
    }

    fn cmd_shortcut(&self, cmd: Cmd) -> Option<&'static str> {
        match cmd {
            Save => Some("Ctrl+S"),
            Open => Some("Ctrl+O"),
            Wire => Some(if self.dynamic_search {
                "Ctrl+Shift+W"
            } else {
                "W"
            }),
            Rotate => Some("R"),
            Copy => Some("Ctrl+C"),
            Cut => Some("Ctrl+X"),
            Paste => Some("Ctrl+V"),
            Stop => Some("Esc"),
            Run => match self.run_state() {
                Some((State::Running, _)) => None,
                _ => Some("Space"),
            },
            Select | MirrorHorizontal | MirrorVertical => None,
        }
    }

    fn cmd_enabled(&self, cmd: Cmd) -> bool {
        let editing = self.design() && !self.routing();
        match cmd {
            Select => true,
            Save | Open | Wire => editing,
            Rotate | MirrorHorizontal | MirrorVertical => editing && self.can_orient(),
            Copy | Cut => {
                editing
                    && self
                        .selection
                        .iter()
                        .any(|item| !matches!(item, Item::Node(_)))
            }
            Paste => editing && self.clipboard.is_some(),
            Stop => !self.design(),
            Run => match self.run_state() {
                None | Some((State::Paused, _)) => true,
                Some((State::Running, pending)) => !pending,
                Some(_) => false,
            },
        }
    }

    fn cmd_active(&self, cmd: Cmd) -> bool {
        match cmd {
            Select => matches!(self.tool, Tool::Select),
            Wire => matches!(self.tool, Tool::Wire(_)),
            _ => false,
        }
    }

    fn do_cmd(&mut self, ctx: &egui::Context, cmd: Cmd) {
        match cmd {
            Save => {
                self.save(false);
            }
            Open => self.file_action(FileAction::Open),
            Select => self.tool = Tool::Select,
            Wire => self.tool = Tool::Wire(None),
            Rotate => self.orient(Transform::Rotate),
            MirrorHorizontal => self.orient(Transform::MirrorHorizontal),
            MirrorVertical => self.orient(Transform::MirrorVertical),
            Copy => self.copy_selection(ctx, ClipboardAction::Copy),
            Cut => self.copy_selection(ctx, ClipboardAction::Cut),
            Paste => self.paste(),
            Stop => self.stop(),
            Run => {
                if let Simulation::Active(run) = &mut self.simulation {
                    if run.snapshot.state == State::Running {
                        run.pause();
                        return;
                    }
                }
                self.run();
            }
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        let timed = self.sampling.mode == Mode::Timed;
        let hidden = hidden_groups(ui.available_width(), timed);
        ui.spacing_mut().item_spacing.x = GAP;
        ui.spacing_mut().interact_size.x = 64.0;
        ui.horizontal(|ui| {
            let shown = GROUPS
                .iter()
                .enumerate()
                .filter(|(i, _)| !OVERFLOW_ORDER[..hidden].contains(i));
            for (n, (_, group)) in shown.enumerate() {
                if n > 0 {
                    ui.add(egui::Separator::default().spacing(4.0));
                }
                for &cmd in *group {
                    self.cmd_button(ui, cmd);
                }
            }
            self.analysis_selector(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if hidden > 0 {
                    self.overflow_menu(ui, hidden);
                }
                if timed {
                    let enabled = self.design();
                    let end = &mut self.sampling.end;
                    time_field(ui, enabled, "End", "End time", "End time", end);
                    let start = &mut self.sampling.save_from;
                    time_field(
                        ui,
                        enabled,
                        "Start",
                        "Save results from",
                        "Begin saving results at this time. Simulation still starts at 0 s.",
                        start,
                    );
                }
            });
        });
    }

    fn analysis_selector(&mut self, ui: &mut Ui) {
        let auto_resolved = self.auto_resolved_analysis();
        let can_change = self.can_change_analysis();
        let mut selected = self.sampling.analysis;
        let current_label = simulation_ui::analysis_preference_label(selected, auto_resolved);
        let current_tip = simulation_ui::analysis_preference_tooltip(selected, auto_resolved);
        ui.add_space(GAP);
        ui.add_enabled_ui(can_change, |ui| {
            let combo = egui::ComboBox::from_id_salt("toolbar-analysis")
                .width(ANALYSIS_COMBO_WIDTH)
                .selected_text(current_label)
                .show_ui(ui, |ui| {
                    for preference in simulation_ui::ANALYSIS_OPTIONS {
                        let label =
                            simulation_ui::analysis_preference_label(preference, auto_resolved);
                        let tip =
                            simulation_ui::analysis_preference_tooltip(preference, auto_resolved);
                        ui.selectable_value(&mut selected, preference, label)
                            .on_hover_text(tip);
                    }
                });
            combo
                .response
                .on_hover_text(current_tip)
                .on_disabled_hover_text(simulation_ui::ACTIVE_RUN_ANALYSIS_BLOCKED_TIP);
        });
        if selected != self.sampling.analysis {
            self.set_analysis_preference(selected);
        }
    }

    fn cmd_button(&mut self, ui: &mut Ui, cmd: Cmd) {
        let name = self.cmd_name(cmd);
        let tip = match self.cmd_shortcut(cmd) {
            Some(shortcut) => format!("{name} ({shortcut})"),
            None => name.to_owned(),
        };
        let enabled = self.cmd_enabled(cmd);
        let response = icon_button(
            ui,
            self.icon(cmd),
            name,
            &tip,
            enabled,
            self.cmd_active(cmd),
        );
        if response.clicked() {
            let ctx = ui.ctx().clone();
            self.do_cmd(&ctx, cmd);
        }
    }

    fn icon(&self, cmd: Cmd) -> Icon {
        match cmd {
            Save => Icon::Save,
            Open => Icon::Open,
            Select => Icon::Select,
            Wire => Icon::Wire,
            Rotate => Icon::Rotate,
            MirrorHorizontal => Icon::MirrorHorizontal,
            MirrorVertical => Icon::MirrorVertical,
            Copy => Icon::Copy,
            Cut => Icon::Cut,
            Paste => Icon::Paste,
            Stop => Icon::Stop,
            Run => match self.cmd_name(Run) {
                "Pause" => Icon::Pause,
                _ => Icon::Play,
            },
        }
    }

    fn overflow_menu(&mut self, ui: &mut Ui, hidden: usize) {
        let response = icon_button(ui, Icon::More, "More actions", "More actions", true, false);
        let id = ui.make_persistent_id("toolbar-overflow");
        if response.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let mut chosen = None;
        let groups = OVERFLOW_ORDER[..hidden].iter().rev().map(|&i| GROUPS[i]);
        egui::popup::popup_below_widget(
            ui,
            id,
            &response,
            egui::popup::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(200.0);
                for (n, group) in groups.enumerate() {
                    if n > 0 {
                        ui.separator();
                    }
                    for &cmd in group {
                        let mut button =
                            egui::Button::new(self.cmd_name(cmd)).selected(self.cmd_active(cmd));
                        if let Some(shortcut) = self.cmd_shortcut(cmd) {
                            button =
                                button.shortcut_text(egui::RichText::new(shortcut).monospace());
                        }
                        if ui.add_enabled(self.cmd_enabled(cmd), button).clicked() {
                            chosen = Some(cmd);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                }
            },
        );
        let ctx = ui.ctx().clone();
        if let Some(cmd) = chosen {
            self.do_cmd(&ctx, cmd);
        }
    }
}

fn time_field(ui: &mut Ui, enabled: bool, label: &str, name: &str, tip: &str, value: &mut f64) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // Right-to-left layout: the field is added before its label.
        let field = ui.add(
            egui::DragValue::new(value)
                .speed(0.1)
                .max_decimals(12)
                .suffix(" s")
                .update_while_editing(false),
        );
        field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::DragValue, enabled, name));
        field.on_hover_text(tip).on_disabled_hover_text(tip);
        ui.label(label);
    });
}

#[derive(Clone, Copy)]
enum Icon {
    Save,
    Open,
    Select,
    Wire,
    Rotate,
    MirrorHorizontal,
    MirrorVertical,
    Copy,
    Cut,
    Paste,
    Play,
    Pause,
    Stop,
    More,
}

fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    tip: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    let visuals = ui.visuals();
    let (fill, mut color) = if selected {
        (visuals.selection.bg_fill, visuals.selection.stroke.color)
    } else if enabled && response.hovered() {
        (visuals.widgets.hovered.weak_bg_fill, visuals.text_color())
    } else {
        (egui::Color32::TRANSPARENT, visuals.text_color())
    };
    if !enabled {
        color = color.gamma_multiply(DIM);
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, fill);
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.5_f32, visuals.selection.stroke.color),
            StrokeKind::Inside,
        );
    }
    draw_icon(
        painter,
        Rect::from_center_size(rect.center(), vec2(16.0, 16.0)),
        icon,
        color,
    );
    response.on_hover_text(tip)
}

fn draw_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: egui::Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let p = |x: f32, y: f32| {
        let point = if matches!(icon, Icon::MirrorVertical) {
            vec2(1.0 - y, x)
        } else {
            vec2(x, y)
        };
        rect.min + point * rect.size()
    };
    let line = |points: &[(f32, f32)], closed: bool| {
        let points = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(if closed {
            Shape::closed_line(points, stroke)
        } else {
            Shape::line(points, stroke)
        });
    };
    let boxed = |x0, y0, x1, y1| line(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true);
    match icon {
        Icon::Save => {
            boxed(0.15, 0.15, 0.85, 0.85);
            boxed(0.3, 0.15, 0.65, 0.38);
            boxed(0.3, 0.58, 0.7, 0.85);
        }
        Icon::Open => line(
            &[
                (0.1, 0.22),
                (0.4, 0.22),
                (0.5, 0.34),
                (0.9, 0.34),
                (0.9, 0.8),
                (0.1, 0.8),
            ],
            true,
        ),
        Icon::Select => line(
            &[
                (0.3, 0.1),
                (0.3, 0.78),
                (0.46, 0.64),
                (0.58, 0.9),
                (0.68, 0.85),
                (0.56, 0.6),
                (0.78, 0.58),
            ],
            true,
        ),
        Icon::Wire => {
            line(&[(0.2, 0.75), (0.2, 0.25), (0.8, 0.25)], false);
            painter.circle_filled(p(0.2, 0.75), 2.2, color);
            painter.circle_filled(p(0.8, 0.25), 2.2, color);
        }
        Icon::Rotate => {
            let arc = |a: f32| p(0.5 + 0.34 * a.cos(), 0.5 + 0.34 * a.sin());
            let end = 5.0_f32; // radians, clockwise on screen
            let points = (0..=20)
                .map(|i| arc(0.5 + (end - 0.5) * i as f32 / 20.0))
                .collect();
            painter.add(Shape::line(points, stroke));
            let (tip, tangent, normal) = (
                arc(end),
                vec2(-end.sin(), end.cos()),
                vec2(end.cos(), end.sin()),
            );
            let size = rect.width();
            for side in [-1.0, 1.0] {
                painter.line_segment(
                    [
                        tip,
                        tip - tangent * 0.2 * size + normal * side * 0.15 * size,
                    ],
                    stroke,
                );
            }
        }
        Icon::MirrorHorizontal | Icon::MirrorVertical => {
            for i in 0..4 {
                let y = 0.1 + 0.22 * i as f32;
                painter.line_segment([p(0.5, y), p(0.5, y + 0.12)], stroke);
            }
            line(&[(0.4, 0.25), (0.4, 0.75), (0.1, 0.75)], true);
            line(&[(0.6, 0.25), (0.6, 0.75), (0.9, 0.75)], true);
        }
        Icon::Copy => {
            line(
                &[(0.15, 0.7), (0.15, 0.12), (0.62, 0.12), (0.62, 0.3)],
                false,
            );
            boxed(0.35, 0.3, 0.88, 0.88);
        }
        Icon::Cut => {
            line(&[(0.35, 0.1), (0.65, 0.62)], false);
            line(&[(0.65, 0.1), (0.35, 0.62)], false);
            painter.circle_stroke(p(0.3, 0.78), 0.12 * rect.width(), stroke);
            painter.circle_stroke(p(0.7, 0.78), 0.12 * rect.width(), stroke);
        }
        Icon::Paste => {
            boxed(0.18, 0.2, 0.82, 0.9);
            boxed(0.36, 0.08, 0.64, 0.3);
            line(&[(0.32, 0.52), (0.68, 0.52)], false);
            line(&[(0.32, 0.7), (0.68, 0.7)], false);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(0.28, 0.12), p(0.28, 0.88), p(0.84, 0.5)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.14), p(0.42, 0.86)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.58, 0.14), p(0.76, 0.86)), 0.0, color);
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_min_max(p(0.2, 0.2), p(0.8, 0.8)), 0.0, color);
        }
        Icon::More => {
            for x in [0.2, 0.5, 0.8] {
                painter.circle_filled(p(x, 0.5), 1.6, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_toolbar_hides_whole_groups_but_keeps_run_stop_and_timed_fields() {
        assert_eq!(hidden_groups(2000.0, true), 0);
        // Live needs less room than Timed for the same hidden count.
        assert!(hidden_groups(420.0, false) <= hidden_groups(420.0, true));
        let mut last = 0;
        for width in (100..800).rev().step_by(10) {
            let hidden = hidden_groups(width as f32, true);
            assert!(hidden >= last && hidden <= OVERFLOW_ORDER.len());
            last = hidden;
        }
        assert_eq!(hidden_groups(0.0, true), 4);
    }

    fn top_height(editor: &mut Editor, ctx: &egui::Context, width: f32) -> f32 {
        let mut height = 0.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 700.0))),
            ..Default::default()
        };
        // Two passes: panels size themselves from the previous pass.
        for _ in 0..2 {
            let _ = ctx.run(raw.clone(), |ctx| {
                editor.top(ctx);
                height = ctx.available_rect().top();
            });
        }
        height
    }

    #[test]
    fn toolbar_stays_one_row_in_both_modes_and_themes() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            crate::style::apply(&ctx);
            ctx.set_theme(theme);
            for mode in [Mode::Live, Mode::Timed] {
                let mut editor = Editor::default();
                editor.sampling.mode = mode;
                let wide = top_height(&mut editor, &ctx, 1180.0);
                for width in [700.0, 420.0, 200.0] {
                    assert_eq!(
                        top_height(&mut editor, &ctx, width),
                        wide,
                        "{width} wide, timed: {}",
                        mode == Mode::Timed
                    );
                }
            }
        }
    }

    #[test]
    fn run_slot_cycles_run_pause_resume_and_stop_keeps_its_own_slot() {
        let ctx = egui::Context::default();
        let mut editor = Editor {
            circuit: cirtam_core::persistence::decode(include_str!(
                "../../../../examples/divider.crtm"
            ))
            .unwrap(),
            ..Editor::default()
        };
        editor.sampling.mode = Mode::Live;
        assert_eq!(editor.cmd_name(Run), "Run");
        assert!(editor.cmd_enabled(Run) && !editor.cmd_enabled(Stop));
        editor.do_cmd(&ctx, Run);
        assert!(!editor.design() && editor.cmd_enabled(Stop));
        assert_eq!(editor.cmd_name(Run), "Pause");
        assert!(!matches!(editor.icon(Run), Icon::Play));
        editor.do_cmd(&ctx, Run);
        assert!(!editor.cmd_enabled(Run), "pause is pending");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        while editor.cmd_name(Run) != "Resume" {
            assert!(std::time::Instant::now() < deadline, "run never paused");
            editor.poll_run();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(editor.cmd_enabled(Run) && editor.cmd_enabled(Stop));
        editor.do_cmd(&ctx, Run);
        while editor.cmd_name(Run) != "Pause" {
            assert!(std::time::Instant::now() < deadline, "run never resumed");
            editor.poll_run();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        editor.do_cmd(&ctx, Stop);
        assert!(editor.design());
        assert_eq!(editor.cmd_name(Run), "Run");
        assert!(!editor.cmd_enabled(Stop));
    }

    #[test]
    fn mirror_buttons_flip_placement_on_separate_axes() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        for (command, rotation, expected) in [(MirrorHorizontal, 0, 2), (MirrorVertical, 1, 3)] {
            editor.tool = Tool::Place {
                kind: cirtam_core::circuit::Kind::Resistor,
                rotation,
            };
            assert!(editor.cmd_enabled(command));
            editor.do_cmd(&ctx, command);
            assert!(matches!(editor.tool, Tool::Place { rotation, .. } if rotation == expected));
        }
    }

    #[test]
    fn tooltips_carry_existing_shortcuts_and_edit_actions_dim_without_a_selection() {
        let editor = Editor::default();
        assert_eq!(editor.cmd_shortcut(Save), Some("Ctrl+S"));
        assert_eq!(editor.cmd_shortcut(Stop), Some("Esc"));
        assert_eq!(editor.cmd_shortcut(MirrorHorizontal), None);
        assert_eq!(editor.cmd_shortcut(MirrorVertical), None);
        assert!(!editor.cmd_enabled(MirrorHorizontal) && !editor.cmd_enabled(MirrorVertical));
        assert!(
            !editor.cmd_enabled(Copy) && !editor.cmd_enabled(Cut) && !editor.cmd_enabled(Paste)
        );
        assert!(!editor.cmd_enabled(Rotate));
        assert!(editor.cmd_active(Select) && !editor.cmd_active(Wire));
    }

    #[test]
    fn toolbar_analysis_dropdown_keeps_fixed_width_across_auto_and_manual_labels() {
        use cirtam_core::analysis::AnalysisPreference;
        use cirtam_core::circuit::{Component, Kind, Point};

        let ctx = egui::Context::default();
        crate::style::apply(&ctx);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1180.0, 700.0))),
            ..Default::default()
        };

        let combo_width = |editor: &mut Editor, expected_label: &str| -> f32 {
            let mut last = egui::FullOutput::default();
            for _ in 0..2 {
                last = ctx.run(raw.clone(), |ctx| editor.top(ctx));
            }
            let text_pos = last
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == expected_label => {
                        Some(Rect::from_min_size(text.pos, text.galley.size()).center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing toolbar label {expected_label}"));
            // Find the smallest enclosing widget rect around the ComboBox label.
            last.shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.rect.contains(text_pos) && rect.rect.width() < 400.0 =>
                    {
                        Some(rect.rect.width())
                    }
                    _ => None,
                })
                .fold(f32::INFINITY, f32::min)
        };

        let mut editor = Editor::default();
        let auto_dc = combo_width(&mut editor, "Auto (DC)");
        assert!(auto_dc.is_finite());

        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Capacitor, Point(0, 0)),
        )
        .unwrap();
        let auto_transient = combo_width(&mut editor, "Auto (Transient)");
        editor.set_analysis_preference(AnalysisPreference::DcOperatingPoint);
        let manual_dc = combo_width(&mut editor, "DC Operating Point");
        editor.set_analysis_preference(AnalysisPreference::Transient);
        let manual_transient = combo_width(&mut editor, "Transient");

        assert_eq!(auto_dc, auto_transient);
        assert_eq!(auto_dc, manual_dc);
        assert_eq!(auto_dc, manual_transient);
    }
}
