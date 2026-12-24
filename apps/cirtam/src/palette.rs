use cirtam_core::circuit::Kind;
use eframe::egui::{self, pos2, vec2, Key, Modifiers, Pos2, Rect};

const FIELD_WIDTH: f32 = 168.0;
const FIELD_HEIGHT: f32 = 24.0;
const POINTER_GAP: f32 = 14.0;
const ROW_HEIGHT: f32 = 22.0;
const HINT: &str = "Search…";

pub fn field_rect(canvas: Rect, pointer: Pos2) -> Option<Rect> {
    let right = canvas.right() - pointer.x - POINTER_GAP;
    let left = pointer.x - canvas.left() - POINTER_GAP;
    let width = right.max(left).min(FIELD_WIDTH);
    if width < 36.0 || canvas.height() < FIELD_HEIGHT {
        return None;
    }
    let x = if right >= width {
        pointer.x + POINTER_GAP
    } else {
        pointer.x - POINTER_GAP - width
    };
    let y = (pointer.y - FIELD_HEIGHT * 0.5).clamp(canvas.top(), canvas.bottom() - FIELD_HEIGHT);
    Some(Rect::from_min_size(pos2(x, y), vec2(width, FIELD_HEIGHT)))
}

fn input_id() -> egui::Id {
    egui::Id::new("canvas-search-input")
}

pub fn other_input_has_focus(canvas: &egui::Response) -> bool {
    canvas.ctx.memory(|memory| {
        memory
            .focused()
            .is_some_and(|id| id != canvas.id && id != input_id())
    })
}

#[derive(Clone, Copy)]
pub enum Action {
    Select,
    Wire,
    Run,
    Stop,
    Place(Kind),
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Wire => "Wire",
            Self::Run => "Run",
            Self::Stop => "Stop",
            Self::Place(kind) => kind.name(),
        }
    }

    fn matches(self, query: &str) -> bool {
        self.label().to_ascii_lowercase().contains(query)
            || matches!(self, Self::Place(Kind::Ground)) && "gnd".contains(query)
    }
}

fn suggestions(query: &str, design: bool) -> Vec<Action> {
    let query = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let mut actions = if design {
        [Action::Select, Action::Wire, Action::Run]
            .into_iter()
            .chain(Kind::ALL.into_iter().map(Action::Place))
            .collect()
    } else {
        vec![Action::Stop]
    };
    actions.retain(|action| action.matches(&query));
    actions.sort_by_key(|action| !action.label().to_ascii_lowercase().starts_with(&query));
    actions
}

pub enum Outcome {
    Keep,
    Close(Option<Action>),
}

pub struct Search {
    query: String,
    selected: usize,
    initial_focus: bool,
}

impl Search {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            selected: 0,
            initial_focus: true,
        }
    }

    pub fn surrender_focus(&self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.surrender_focus(input_id()));
    }

    pub fn show(&mut self, canvas: &egui::Response, field: Rect, design: bool) -> Outcome {
        let ctx = &canvas.ctx;
        let bounds = canvas.interact_rect;
        let input_id = input_id();
        let (escape, enter, up, down) = ctx.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::Escape),
                input.consume_key(Modifiers::NONE, Key::Enter),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
            )
        });
        if escape {
            return Outcome::Close(None);
        }

        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("canvas-search"),
            egui::UiBuilder::new()
                .layer_id(canvas.layer_id)
                .max_rect(field),
        );
        ui.set_clip_rect(field);
        if std::mem::take(&mut self.initial_focus) {
            egui::text_edit::TextEditState::default().store(ctx, input_id);
            ctx.memory_mut(|memory| memory.request_focus(input_id));
            // egui installs the text field's arrow-key focus lock on its next pass.
            ctx.request_discard("Set keyboard focus for canvas search");
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(input_id)
                .hint_text(HINT)
                .margin(egui::Margin::symmetric(6, 3))
                .vertical_align(egui::Align::Center)
                .desired_width(f32::INFINITY)
                .min_size(field.size()),
        );
        let actions = suggestions(&self.query, design);
        let count = actions.len();
        if response.changed() || self.selected >= count {
            self.selected = 0;
        }
        if count != 0 {
            self.selected = (self.selected + usize::from(down) + count - usize::from(up)) % count;
        }
        if enter {
            if let Some(action) = actions.get(self.selected) {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
                return Outcome::Close(Some(*action));
            }
        }

        let wanted = count.max(1) as f32 * ROW_HEIGHT;
        let below = bounds.bottom() - field.bottom();
        let above = field.top() - bounds.top();
        let show_below = below >= wanted || below >= above;
        let available = if show_below { below } else { above };
        let height = wanted.min(available);
        let top = if show_below {
            field.bottom()
        } else {
            field.top() - height
        };
        let results = Rect::from_min_size(pos2(field.left(), top), vec2(field.width(), height));
        let painter = egui::Painter::new(ctx.clone(), canvas.layer_id, results);
        let visuals = ui.visuals();
        painter.rect_filled(results, 0, visuals.window_fill());
        // Thin divider between the query and its results.
        let divider = if show_below {
            results.top()
        } else {
            results.bottom()
        };
        painter.hline(
            results.x_range(),
            divider,
            visuals.widgets.noninteractive.bg_stroke,
        );
        let rows = ((height / ROW_HEIGHT) as usize).max(1);
        let first = self.selected.saturating_sub(rows - 1);
        for index in first..count.max(1).min(first + rows) {
            let row = Rect::from_min_size(
                results.min + vec2(0.0, (index - first) as f32 * ROW_HEIGHT),
                vec2(results.width(), ROW_HEIGHT.min(height)),
            );
            let color = if count == 0 {
                visuals.weak_text_color()
            } else if index == self.selected {
                painter.rect_filled(row, 0, visuals.selection.bg_fill);
                painter.rect_filled(
                    Rect::from_min_size(row.min, vec2(2.0, row.height())),
                    0,
                    visuals.selection.stroke.color,
                );
                visuals.selection.stroke.color
            } else {
                visuals.text_color()
            };
            painter.text(
                row.left_center() + vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                actions
                    .get(index)
                    .map_or("No matches", |action| action.label()),
                egui::TextStyle::Body.resolve(ui.style()),
                color,
            );
        }
        ctx.set_cursor_icon(egui::CursorIcon::None);
        Outcome::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_filters_to_supported_actions_for_current_mode() {
        assert!(matches!(suggestions("wi", true).as_slice(), [Action::Wire]));
        assert!(matches!(
            suggestions("gnd", true).as_slice(),
            [Action::Place(Kind::Ground)]
        ));
        assert!(matches!(
            suggestions("capacitor", true).as_slice(),
            [Action::Place(Kind::Capacitor)]
        ));
        assert!(matches!(
            suggestions("inductor", true).as_slice(),
            [Action::Place(Kind::Inductor)]
        ));
        assert!(matches!(
            suggestions("step", true).as_slice(),
            [Action::Place(Kind::StepVoltage)]
        ));
        assert!(matches!(suggestions("", false).as_slice(), [Action::Stop]));
    }
}
