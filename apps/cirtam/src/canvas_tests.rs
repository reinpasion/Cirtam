use crate::app::{Editor, Item, Tool};
use cirtam_core::circuit::{Component, Kind, Point, Wire};
use eframe::egui::{
    vec2, CentralPanel, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect,
};

fn frame(ctx: &Context, editor: &mut Editor, events: Vec<Event>) -> Pos2 {
    let mut center = Pos2::ZERO;
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                center = ui.available_rect_before_wrap().center();
                crate::canvas::show(editor, ui);
            });
        },
    );
    center
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn drag(ctx: &Context, editor: &mut Editor, start: Pos2, end: Pos2) {
    frame(
        ctx,
        editor,
        vec![Event::PointerMoved(start), button(start, true)],
    );
    frame(ctx, editor, vec![Event::PointerMoved(end)]);
    frame(ctx, editor, vec![button(end, false)]);
}

fn click(ctx: &Context, editor: &mut Editor, pos: Pos2) {
    frame(
        ctx,
        editor,
        vec![Event::PointerMoved(pos), button(pos, true)],
    );
    frame(ctx, editor, vec![button(pos, false)]);
}

fn desktop_frame(ctx: &Context, editor: &mut Editor, events: Vec<Event>) -> Pos2 {
    desktop_frame_output(ctx, editor, events).0
}

fn desktop_frame_output(
    ctx: &Context,
    editor: &mut Editor,
    events: Vec<Event>,
) -> (Pos2, eframe::egui::FullOutput) {
    let mut center = Pos2::ZERO;
    let output = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..Default::default()
        },
        |ctx| {
            editor.frame(ctx);
            center = ctx
                .read_response(editor.view.focus_id.unwrap())
                .unwrap()
                .rect
                .center();
        },
    );
    (center, output)
}

#[test]
fn independent_text_drags_rotate_and_round_trip_without_rewiring() {
    use cirtam_core::persistence;
    let ctx = Context::default();
    let mut editor = Editor::default();
    let mut part = Component::new(Kind::Resistor, Point(0, 0));
    part.label = "R1".into();
    crate::wiring::add_component(&mut editor.circuit, part).unwrap();
    let original = editor.circuit.clone();
    assert!(!persistence::encode(&original)
        .unwrap()
        .contains("appearance"));
    let layout = |editor: &mut Editor| {
        let mut center = Pos2::ZERO;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    center = ui.available_rect_before_wrap().center();
                    crate::canvas::show(editor, ui);
                });
            },
        );
        let bounds = |name: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    eframe::egui::Shape::Text(t) if t.galley.job.text == name => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        (center, bounds("R1"), bounds("1 kΩ"))
    };
    let (center, label, value) = layout(&mut editor);
    assert!((value.left() - label.right() - 12.0).abs() < 1.1);
    let dest = center + vec2(-65.0, -43.0);
    drag(&ctx, &mut editor, label.center(), dest);
    let (_, new_label, same_value) = layout(&mut editor);
    assert!(new_label.center().distance(dest) < 1.1);
    assert_eq!(same_value, value);
    assert!(editor.circuit.components[0]
        .appearance
        .value_offset
        .is_none());
    let other = center + vec2(71.0, 52.0);
    drag(&ctx, &mut editor, value.center(), other);
    let (_, l, v) = layout(&mut editor);
    assert_eq!(l, new_label);
    assert!(v.center().distance(other) < 1.1);
    assert_eq!(original.connections, editor.circuit.connections);
    assert_eq!(original.components[0].at, editor.circuit.components[0].at);
    let saved = persistence::encode(&editor.circuit).unwrap();
    assert_eq!(persistence::decode(&saved).unwrap(), editor.circuit);
    editor.circuit = crate::wiring::transformed(
        &editor.circuit,
        &editor.selection,
        crate::wiring::Transform::Rotate,
    )
    .unwrap();
    let (_, l, v) = layout(&mut editor);
    assert!(l.center().distance(center + vec2(43.0, -65.0)) < 1.5);
    assert!(v.center().distance(center + vec2(-52.0, 71.0)) < 1.5);
    editor.view.zoom_by(2.0);
    let (_, _, v) = layout(&mut editor);
    assert!(v.center().distance(center + vec2(-104.0, 142.0)) < 2.0);
}

#[test]
fn terminal_numbers_clear_their_nodes_in_all_orientations() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(0, 0)),
    )
    .unwrap();

    for rotation in 0..4 {
        editor.circuit.components[0].rotation = rotation;
        let (_, output) = desktop_frame_output(&ctx, &mut editor, vec![]);
        let nodes: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                eframe::egui::Shape::Circle(circle) if circle.radius == 3.2 => Some(circle),
                _ => None,
            })
            .collect();
        assert_eq!(nodes.len(), 2);
        for (index, node) in nodes.into_iter().enumerate() {
            let number = (index + 1).to_string();
            let label = output.shapes.iter().find_map(|shape| match &shape.shape {
                eframe::egui::Shape::Text(text) if text.galley.job.text == number => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            });
            let label = label.expect("each terminal has a number");
            let edge = node.radius + node.stroke.width / 2.0;
            if rotation % 2 == 0 {
                assert!(label.top() > node.center.y + edge, "rotation {rotation}");
                assert!((label.center().x - node.center.x).abs() < 2.0);
            } else {
                assert!(label.left() > node.center.x + edge, "rotation {rotation}");
                assert!((label.center().y - node.center.y).abs() < 2.0);
            }
        }
    }
}

fn desktop_click(ctx: &Context, editor: &mut Editor, pos: Pos2) {
    desktop_frame(
        ctx,
        editor,
        vec![Event::PointerMoved(pos), button(pos, true)],
    );
    desktop_frame(ctx, editor, vec![button(pos, false)]);
}

fn key(key: eframe::egui::Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn resistor_pair() -> Editor {
    let mut editor = Editor::default();
    for x in [-5, 5] {
        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(x, 0)),
        )
        .unwrap();
    }
    editor
}

#[test]
fn rapid_body_clicks_select_and_delete_the_last_component() {
    let ctx = Context::default();
    let mut editor = resistor_pair();
    let center = desktop_frame(&ctx, &mut editor, vec![]);
    for x in [-110.0, 110.0, 110.0] {
        desktop_click(&ctx, &mut editor, center + vec2(x, 0.0));
        assert_eq!(editor.selection.len(), 1);
        assert!(editor
            .selection
            .contains(&Item::Component(usize::from(x > 0.0))));
        assert_eq!(ctx.memory(|memory| memory.focused()), editor.view.focus_id);
    }

    desktop_frame(
        &ctx,
        &mut editor,
        vec![key(eframe::egui::Key::Delete, Modifiers::NONE)],
    );
    assert_eq!(editor.circuit.components.len(), 1);
    assert_eq!(editor.circuit.components[0].at, Point(-5, 0));
}

#[test]
fn only_two_clicks_on_the_same_value_focus_its_editor() {
    use eframe::egui::Key;

    let ctx = Context::default();
    let mut editor = resistor_pair();
    let center = desktop_frame(&ctx, &mut editor, vec![]);
    let left = center + vec2(-110.0, 24.0);
    let right = center + vec2(110.0, 24.0);
    desktop_click(&ctx, &mut editor, left);
    desktop_click(&ctx, &mut editor, right);
    assert_eq!(editor.selection.len(), 1);
    assert!(editor.selection.contains(&Item::Component(1)));
    assert_eq!(ctx.memory(|memory| memory.focused()), editor.view.focus_id);

    desktop_click(&ctx, &mut editor, right);
    let focused = ctx.memory(|memory| memory.focused());
    assert!(focused.is_some() && focused != editor.view.focus_id);
    desktop_frame(
        &ctx,
        &mut editor,
        vec![key(Key::A, Modifiers::COMMAND), Event::Text("2200".into())],
    );
    desktop_frame(&ctx, &mut editor, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(
        editor.circuit.components[0].effective_resistance(),
        Some(1000.0)
    );
    assert_eq!(
        editor.circuit.components[1].effective_resistance(),
        Some(2200.0)
    );
}

#[test]
fn wire_tool_snaps_to_component_terminals() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(0, 0)),
    )
    .unwrap();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Ground, Point(7, 2)),
    )
    .unwrap();
    let center = frame(&ctx, &mut editor, vec![]);
    let start = center + vec2(46.0, 1.0);
    click(&ctx, &mut editor, start);
    assert!(matches!(
        editor.tool,
        Tool::Wire(Some(crate::wiring::Target::Node(_, Point(2, 0))))
    ));
    click(&ctx, &mut editor, start);
    click(&ctx, &mut editor, center + vec2(88.0, 66.0));
    assert!(matches!(
        editor.tool,
        Tool::Wire(Some(crate::wiring::Target::Node(_, Point(2, 0))))
    ));
    assert!(editor.circuit.wires.is_empty());
    assert_eq!(editor.route_corners, [Point(4, 3)]);
    click(&ctx, &mut editor, center + vec2(110.0, 46.0));
    assert!(matches!(editor.tool, Tool::Select));
    assert_eq!(
        editor.circuit.wires,
        [
            Wire(Point(2, 0), Point(4, 3)),
            Wire(Point(4, 3), Point(5, 2))
        ]
    );
}

#[test]
fn route_highlights_the_same_crossing_segment_the_click_attaches_to() {
    use eframe::egui::{epaint::Shape, Stroke};

    for offset in [vec2(3.0, 0.0), vec2(0.0, 3.0)] {
        let ctx = Context::default();
        let mut editor = Editor::default();
        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Resistor, Point(0, 5)),
        )
        .unwrap();
        editor.circuit.wires = vec![
            Wire(Point(-4, 0), Point(4, 0)),
            Wire(Point(0, -4), Point(0, 4)),
        ];
        editor.circuit.connections.wires = vec![[2, 3], [4, 5]];
        editor.tool = Tool::Wire(None);
        let center = frame(&ctx, &mut editor, vec![]);
        let pin = center + vec2(-44.0, 110.0);
        click(&ctx, &mut editor, pin);
        let expected = usize::from(offset.y != 0.0);
        let highlighted = |editor: &mut Editor, pos| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        crate::canvas::show(editor, ui);
                    });
                },
            )
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                Shape::LineSegment {
                    points,
                    stroke: Stroke { width: 3.5, .. },
                } => Some(points),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        assert!(highlighted(&mut editor, center).is_empty());
        click(&ctx, &mut editor, center);
        assert_eq!(editor.circuit.wires.len(), 2);
        assert!(editor.route_corners.is_empty());
        let Wire(a, b) = editor.circuit.wires[expected];
        let screen = |Point(x, y)| center + vec2(x as f32, y as f32) * 22.0;
        assert_eq!(
            highlighted(&mut editor, center + offset),
            [[screen(a), screen(b)]]
        );
        let unrelated = editor.circuit.wires[1 - expected];
        let separate = editor.circuit.connections.wires[1 - expected];
        click(&ctx, &mut editor, center + offset);
        let links = &editor.circuit.connections;
        assert_eq!(editor.circuit.wires[expected], Wire(a, Point(0, 0)));
        assert_eq!(links.wires[expected][1], links.wires[3][1]);
        assert_eq!(editor.circuit.wires[1 - expected], unrelated);
        assert_eq!(links.wires[1 - expected], separate);
    }
}

#[test]
fn sliding_uses_the_pressed_segment_and_escape_undo_and_redo_restore_geometry() {
    use eframe::egui::Key;

    let ctx = Context::default();
    let mut editor = resistor_pair();
    let start = crate::wiring::Target::Node(1, Point(-3, 0));
    let end = crate::wiring::Target::Node(2, Point(3, 0));
    crate::wiring::connect(
        &mut editor.circuit,
        start,
        &[Point(-3, -2), Point(3, -2)],
        end,
    )
    .unwrap();
    let before = editor.circuit.clone();
    let center = desktop_frame(&ctx, &mut editor, vec![]);
    let from = center + vec2(0.0, -44.0);
    let to = center + vec2(20.0, -67.0);
    desktop_click(&ctx, &mut editor, from);
    assert!(editor.selection.len() == 1 && editor.selection.contains(&Item::Wire(0)));
    for cancel in [true, false] {
        desktop_frame(
            &ctx,
            &mut editor,
            vec![Event::PointerMoved(from), button(from, true)],
        );
        let (_, preview) = desktop_frame_output(&ctx, &mut editor, vec![Event::PointerMoved(to)]);
        assert!(preview.shapes.iter().any(|shape| matches!(
            shape.shape,
            eframe::egui::epaint::Shape::LineSegment { points, .. }
                if points == [center + vec2(-66.0, -66.0), center + vec2(66.0, -66.0)]
        )));
        assert!(matches!(
            editor.view.drag,
            Some(crate::canvas::Drag::Segment {
                index: 1,
                steps: -1,
                ..
            })
        ));
        assert_eq!(editor.circuit, before);
        if cancel {
            desktop_frame(&ctx, &mut editor, vec![key(Key::Escape, Modifiers::NONE)]);
            assert!(editor.view.drag.is_none());
        }
        desktop_frame(&ctx, &mut editor, vec![button(to, false)]);
        if cancel {
            assert_eq!(editor.circuit, before);
        }
    }
    let after = editor.circuit.clone();
    assert_eq!(
        after.wires,
        [
            Wire(Point(-3, 0), Point(-3, -3)),
            Wire(Point(-3, -3), Point(3, -3)),
            Wire(Point(3, -3), Point(3, 0)),
        ]
    );
    desktop_frame(&ctx, &mut editor, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(editor.circuit, before);
    desktop_frame(&ctx, &mut editor, vec![key(Key::Y, Modifiers::COMMAND)]);
    assert_eq!(editor.circuit, after);
}

#[test]
fn a_one_grid_wire_between_pins_is_draggable() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(-2, 0)),
    )
    .unwrap();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(3, 0)),
    )
    .unwrap();
    editor.circuit.wires = vec![Wire(Point(0, 0), Point(1, 0))];
    editor.circuit.connections.wires = vec![[1, 2]];
    let center = frame(&ctx, &mut editor, vec![]);
    let from = center + vec2(11.0, 0.0);
    drag(&ctx, &mut editor, from, from + vec2(0.0, -22.0));
    assert_eq!(editor.circuit.components[0].at, Point(-2, 0));
    assert_eq!(editor.circuit.components[1].at, Point(3, 0));
    assert_eq!(editor.circuit.wires[0], Wire(Point(0, -1), Point(1, -1)));
}

#[test]
fn box_direction_controls_partial_selection() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(0, 0)),
    )
    .unwrap();
    editor.circuit.wires = vec![Wire(Point(3, 1), Point(3, 5))];
    editor.circuit.connections.wires = vec![[2, 3]];
    let center = frame(&ctx, &mut editor, vec![]);
    drag(
        &ctx,
        &mut editor,
        center + vec2(8.0, -80.0),
        center + vec2(90.0, 60.0),
    );
    assert!(editor.selection.is_empty());
    drag(
        &ctx,
        &mut editor,
        center + vec2(90.0, -80.0),
        center + vec2(8.0, 60.0),
    );
    assert_eq!(editor.selection.len(), 2);
    assert!(editor.selection.contains(&Item::Component(0)));
    assert!(editor.selection.contains(&Item::Wire(0)));
}

#[test]
fn placed_component_keeps_preview_orientation() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    editor.tool = Tool::Place {
        kind: Kind::Voltage,
        rotation: 3,
    };
    let center = frame(&ctx, &mut editor, vec![]);
    click(&ctx, &mut editor, center);
    assert_eq!(editor.circuit.components.len(), 1);
    let placed = &editor.circuit.components[0];
    assert_eq!(placed.rotation, 3);
    assert_eq!(placed.terminal(0), Point(0, 2));
}

#[test]
fn capacitor_wiring_follows_terminal_identity_through_rotation_move_and_undo() {
    use eframe::egui::Key;

    let ctx = Context::default();
    let mut editor = Editor::default();
    for x in [-4, 4] {
        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Ground, Point(x + 2, 3)),
        )
        .unwrap();
    }
    let empty = editor.circuit.clone();
    editor.tool = Tool::Place {
        kind: Kind::Capacitor,
        rotation: 0,
    };
    let center = desktop_frame(&ctx, &mut editor, vec![]);
    desktop_click(&ctx, &mut editor, center);
    desktop_frame(&ctx, &mut editor, vec![key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(editor.circuit.components[2].kind(), Kind::Capacitor);
    assert_eq!(
        editor.circuit.components[2].params,
        cirtam_core::circuit::ComponentParams::Capacitor { farads: 1e-5 }
    );
    let placed = editor.circuit.clone();

    // Wire each capacitor terminal to its own ground symbol.
    let [first_wire, wired] = [-44.0, 44.0].map(|x| {
        let terminal = center + vec2(x, 0.0);
        desktop_click(&ctx, &mut editor, terminal);
        desktop_click(&ctx, &mut editor, center + vec2(x * 2.0, 66.0));
        editor.circuit.clone()
    });
    let connections = wired.connections.clone();
    let terminals = &connections.terminals[2];
    assert_eq!(connections.wires.len(), 2);
    for (terminal, wire) in terminals.iter().zip(&connections.wires) {
        assert!(wire.contains(terminal));
    }

    desktop_click(&ctx, &mut editor, center);
    assert!(editor.selection.contains(&Item::Component(2)));
    desktop_frame(&ctx, &mut editor, vec![key(Key::R, Modifiers::NONE)]);
    assert_eq!(editor.circuit.components[2].rotation, 1);
    let rotated = editor.circuit.clone();

    desktop_frame(
        &ctx,
        &mut editor,
        vec![Event::PointerMoved(center), button(center, true)],
    );
    let moved = center + vec2(110.0, 22.0);
    desktop_frame(&ctx, &mut editor, vec![Event::PointerMoved(moved)]);
    desktop_frame(&ctx, &mut editor, vec![button(moved, false)]);
    assert_eq!(editor.circuit.components[2].at, Point(5, 1));

    for circuit in [&rotated, &editor.circuit] {
        circuit.validate_geometry().unwrap();
        assert_eq!(&circuit.connections, &connections);
    }
    for previous in [&rotated, &wired, &first_wire, &placed, &empty] {
        desktop_frame(&ctx, &mut editor, vec![key(Key::Z, Modifiers::COMMAND)]);
        desktop_frame(
            &ctx,
            &mut editor,
            vec![Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
        );
        assert_eq!(&editor.circuit, previous);
    }
}

#[test]
fn scroll_wheel_changes_reported_zoom() {
    let ctx = Context::default();
    let mut editor = Editor::default();
    let center = frame(&ctx, &mut editor, vec![]);
    assert_eq!(editor.view.zoom_percent(), 100.0);
    frame(
        &ctx,
        &mut editor,
        vec![
            Event::PointerMoved(center),
            Event::MouseWheel {
                unit: eframe::egui::MouseWheelUnit::Point,
                delta: vec2(0.0, 120.0),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert!(editor.view.zoom_percent() > 100.0);
}

fn disconnected_overlap(extra_terminal: bool) -> Editor {
    let mut editor = Editor::default();
    crate::wiring::add_component(
        &mut editor.circuit,
        Component::new(Kind::Resistor, Point(2, 0)),
    )
    .unwrap();
    if extra_terminal {
        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Ground, Point(2, 0)),
        )
        .unwrap();
    }
    editor.circuit.wires.push(Wire(Point(0, 0), Point(-4, 0)));
    let links = &mut editor.circuit.connections;
    let mut allocator = links.node_allocator();
    links
        .wires
        .push([allocator.allocate().unwrap(), allocator.allocate().unwrap()]);
    editor
}

#[test]
fn double_click_reconnects_two_overlapping_nodes() {
    let ctx = Context::default();
    let mut editor = disconnected_overlap(false);
    let center = frame(&ctx, &mut editor, vec![]);
    let before = editor.circuit.connections.clone();
    assert_ne!(before.terminals[0][0], before.wires[0][0]);
    click(&ctx, &mut editor, center);
    assert_eq!(&editor.circuit.connections, &before);
    assert!(matches!(editor.tool, Tool::Select));
    click(&ctx, &mut editor, center);
    let after = &editor.circuit.connections;
    assert_eq!(after.terminals[0][0], after.wires[0][0]);
    assert_eq!(after.terminals[0][1], before.terminals[0][1]);
    assert_eq!(after.wires[0][1], before.wires[0][1]);
    assert!(matches!(editor.tool, Tool::Select));
}

#[test]
fn double_click_does_not_join_three_overlapping_nodes() {
    let ctx = Context::default();
    let mut editor = disconnected_overlap(true);
    let center = frame(&ctx, &mut editor, vec![]);
    let before = editor.circuit.clone();
    click(&ctx, &mut editor, center);
    click(&ctx, &mut editor, center);
    assert_eq!(editor.circuit, before);
    assert!(editor.notice.contains("More than two"));
}

#[test]
fn inductor_wiring_follows_terminal_identity_through_rotation_move_and_undo() {
    use cirtam_core::circuit::ComponentParams;
    use eframe::egui::Key;

    let ctx = Context::default();
    let mut editor = Editor::default();
    for x in [-4, 4] {
        crate::wiring::add_component(
            &mut editor.circuit,
            Component::new(Kind::Ground, Point(x + 2, 3)),
        )
        .unwrap();
    }
    let empty = editor.circuit.clone();
    editor.tool = Tool::Place {
        kind: Kind::Inductor,
        rotation: 0,
    };
    let center = desktop_frame(&ctx, &mut editor, vec![]);
    desktop_click(&ctx, &mut editor, center);
    desktop_frame(&ctx, &mut editor, vec![key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(editor.circuit.components[2].kind(), Kind::Inductor);
    assert_eq!(editor.circuit.components[2].label, "L1");
    assert_eq!(
        editor.circuit.components[2].params,
        ComponentParams::Inductor {
            henries: 0.01,
            winding_ohms: None,
            rated_amperes: None,
        }
    );
    let placed = editor.circuit.clone();

    // Wire each inductor terminal to its own ground symbol.
    let [first_wire, wired] = [-44.0, 44.0].map(|x| {
        let terminal = center + vec2(x, 0.0);
        desktop_click(&ctx, &mut editor, terminal);
        desktop_click(&ctx, &mut editor, center + vec2(x * 2.0, 66.0));
        editor.circuit.clone()
    });
    let connections = wired.connections.clone();
    let terminals = &connections.terminals[2];
    assert_eq!(connections.wires.len(), 2);
    for (terminal, wire) in terminals.iter().zip(&connections.wires) {
        assert!(wire.contains(terminal));
    }

    // Rotate through all four orientations and verify geometry + explicit IDs stay intact.
    desktop_click(&ctx, &mut editor, center);
    assert!(editor.selection.contains(&Item::Component(2)));
    let mut rotations = Vec::new();
    for expected in [1_u8, 2, 3, 0] {
        desktop_frame(&ctx, &mut editor, vec![key(Key::R, Modifiers::NONE)]);
        desktop_frame(
            &ctx,
            &mut editor,
            vec![Event::Key {
                key: Key::R,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(editor.circuit.components[2].rotation, expected);
        editor.circuit.validate_geometry().unwrap();
        assert_eq!(editor.circuit.connections, connections);
        rotations.push(editor.circuit.clone());
    }

    // Move by dragging on canvas.
    desktop_frame(
        &ctx,
        &mut editor,
        vec![Event::PointerMoved(center), button(center, true)],
    );
    let moved = center + vec2(110.0, 22.0);
    desktop_frame(&ctx, &mut editor, vec![Event::PointerMoved(moved)]);
    desktop_frame(&ctx, &mut editor, vec![button(moved, false)]);
    assert_eq!(editor.circuit.components[2].at, Point(5, 1));
    editor.circuit.validate_geometry().unwrap();
    assert_eq!(editor.circuit.connections, connections);

    // Undo step-by-step back to the empty circuit.
    let mut expected_history: Vec<&cirtam_core::circuit::Circuit> =
        rotations.iter().rev().collect();
    expected_history.extend([&wired, &first_wire, &placed, &empty]);
    for previous in expected_history {
        desktop_frame(&ctx, &mut editor, vec![key(Key::Z, Modifiers::COMMAND)]);
        desktop_frame(
            &ctx,
            &mut editor,
            vec![Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
        );
        assert_eq!(&editor.circuit, previous);
    }
}

#[test]
fn inductor_coil_symbol_renders_across_rotations_themes_selection_and_zoom() {
    use eframe::egui::Shape;

    for theme in [eframe::egui::Theme::Light, eframe::egui::Theme::Dark] {
        let ctx = Context::default();
        ctx.set_theme(theme);
        for rotation in 0..4_u8 {
            for zoom_factor in [0.5_f32, 1.0, 2.2] {
                let mut editor = Editor::default();
                editor.view.zoom_by(zoom_factor);
                let mut inductor = Component::new(Kind::Inductor, Point(0, 0));
                inductor.rotation = rotation;
                inductor.label = "L1".into();
                crate::wiring::add_component(&mut editor.circuit, inductor).unwrap();
                editor.selection.insert(Item::Component(0));

                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                        ..Default::default()
                    },
                    |ctx| {
                        eframe::egui::CentralPanel::default()
                            .show(ctx, |ui| crate::canvas::show(&mut editor, ui));
                    },
                );

                // Verify the 4-arch coil path (49 vertices) is drawn with consistent stroke width
                // and no fallback source/meter circle encloses the body.
                let coil_path = output
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Path(path) if path.points.len() == 49 => Some(path),
                        _ => None,
                    });
                let coil_path = coil_path.expect("inductor coil polyline");
                assert_eq!(coil_path.stroke.width, 1.8);
                assert!(
                    !output.shapes.iter().any(|clipped| matches!(
                        &clipped.shape,
                        Shape::Circle(circle) if circle.radius > 6.5
                    )),
                    "unexpected circular fallback body on inductor"
                );
                let text_bounds = |name: &str| {
                    output
                        .shapes
                        .iter()
                        .find_map(|clipped| match &clipped.shape {
                            Shape::Text(text) if text.galley.job.text == name => Some(
                                eframe::egui::Rect::from_min_size(text.pos, text.galley.size()),
                            ),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {name}"))
                };
                let label = text_bounds("L1");
                let value = text_bounds("10 mH");
                let lead = coil_path.points[0];
                if rotation % 2 == 1 {
                    assert!(label.left() > lead.x && label.bottom() < value.top());
                    assert!((label.left() - value.left()).abs() < 1.0);
                } else {
                    assert!(label.top() > lead.y && label.right() < value.left());
                    assert!((label.center().y - value.center().y).abs() < 1.1);
                }
            }
        }
    }
}
