use crate::alignment::snapped;
use eframe::egui::{self, Context, Pos2, Rect, Ui, vec2};
use std::collections::HashMap;
#[derive(Default)]
struct State {
    rect: Option<Rect>,
    position: Option<Pos2>,
    is_pinned: bool,
    is_open: bool,
    size: Option<egui::Vec2>,
    grab: Option<egui::Vec2>,
}
#[derive(Default)]
pub struct Layout {
    pub targets: Vec<Rect>,
    panels: HashMap<&'static str, State>,
}

impl Layout {
    pub fn show(
        &mut self,
        ctx: &Context,
        name: &'static str,
        subtitle: Option<String>,
        active: bool,
        start: Pos2,
        width: f32,
        height: f32,
        body: impl FnOnce(&mut Ui),
    ) -> bool {
        let mut state = self.panels.remove(name).unwrap_or_default();
        state.is_open = active || state.is_pinned;
        if state.is_open {
            let mut close = false;
            let mut drag = None;
            let mut start = start;
            let screen = ctx.content_rect();
            let frame = crate::workspace::frame(ctx);
            let margins = frame.total_margin().sum();
            let header = ctx.global_style().spacing.interact_size.y.max(20.) + 4.;
            let (width, height) = if let Some(size) = state.size {
                let size = size.min(screen.size());
                (size.x - margins.x, size.y - margins.y - header)
            } else {
                (width, height)
            };
            if start.x > ctx.content_rect().center().x
                && let Some(rect) = state.rect
            {
                start.x = ctx.content_rect().right() - 12. - rect.width();
            }
            let area = egui::Area::new(egui::Id::new(("panel", name)))
                .fixed_pos(state.position.unwrap_or(start))
                .movable(false)
                .show(ctx, |ui| {
                    frame.show(ui, |ui| {
                        ui.set_max_width(width.min((ctx.content_rect().width() - 24.).max(120.)));
                        let mut bounds = ui.available_rect_before_wrap();
                        bounds.min.y += header;
                        bounds.max.y = bounds.min.y + height.max(1.);
                        let mut content = ui
                            .new_child(egui::UiBuilder::new().id_salt("content").max_rect(bounds));
                        egui::ScrollArea::new([state.size.is_some(), true])
                            .min_scrolled_height(1.)
                            .max_height(height.max(1.))
                            .auto_shrink([state.size.is_none(); 2])
                            .show(&mut content, body);
                        let title_width = ui
                            .painter()
                            .layout_no_wrap(
                                name.to_owned(),
                                egui::FontId::proportional(14.),
                                egui::Color32::WHITE,
                            )
                            .size()
                            .x;
                        ui.set_width(content.min_rect().width().max(title_width + 50.));
                        let top = ui
                            .horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                ui.strong(name);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (rect, response) = ui.allocate_exact_size(
                                            vec2(16., 20.),
                                            egui::Sense::click(),
                                        );
                                        let ink = ui.style().interact(&response).fg_stroke.color;
                                        let half =
                                            ui.text_style_height(&egui::TextStyle::Button) * 0.26;
                                        for sign in [-1., 1.] {
                                            let d = vec2(half, sign * half);
                                            ui.painter().line_segment(
                                                [rect.center() - d, rect.center() + d],
                                                (1.25, ink),
                                            );
                                        }
                                        close = response.on_hover_text("Close").clicked();
                                        if crate::workspace::pin(ui, state.is_pinned) {
                                            state.is_pinned = !state.is_pinned;
                                            state.position = state.rect.map(|r| r.min);
                                        }
                                    },
                                );
                            })
                            .response
                            .rect;
                        if let Some(text) = subtitle {
                            let slot = top.shrink2(vec2((title_width + 6.).max(46.), 0.));
                            if slot.is_positive() {
                                ui.painter().with_clip_rect(slot).text(
                                    slot.center() - vec2(0., 1.),
                                    egui::Align2::CENTER_CENTER,
                                    text,
                                    egui::FontId::proportional(13.),
                                    crate::controls::TEXT,
                                );
                            }
                        }
                        let mut handle = top;
                        handle.max.x = (top.right() - 46.).max(top.left());
                        if !state.is_pinned {
                            let r = ui
                                .interact(handle, ui.id().with("drag"), egui::Sense::drag())
                                .on_hover_cursor(egui::CursorIcon::Grab);
                            if r.drag_started() {
                                state.grab = ctx
                                    .input(|i| i.pointer.press_origin())
                                    .zip(state.rect)
                                    .map(|(p, r)| p - r.min);
                            }
                            if r.dragged() || r.drag_stopped() {
                                drag = r.interact_pointer_pos().zip(state.grab).map(|(p, d)| p - d);
                            }
                        }
                        ui.painter().hline(
                            ui.min_rect().x_range(),
                            bounds.top() - 3.,
                            ui.visuals().window_stroke,
                        );
                        ui.advance_cursor_after_rect(content.min_rect());
                    });
                    if !state.is_pinned {
                        let rect = ui.min_rect();
                        for axis in 0..2 {
                            for high in [false, true] {
                                let mut edge = rect;
                                if high {
                                    edge.min[axis] = rect.max[axis] - 6.;
                                } else {
                                    edge.max[axis] = rect.min[axis] + 6.;
                                }
                                let response = ui
                                    .interact(
                                        edge,
                                        ui.id().with(("resize", axis, high)),
                                        egui::Sense::drag(),
                                    )
                                    .on_hover_cursor(if axis == 0 {
                                        egui::CursorIcon::ResizeHorizontal
                                    } else {
                                        egui::CursorIcon::ResizeVertical
                                    });
                                if response.dragged() && response.drag_delta()[axis] != 0. {
                                    let mut next = rect;
                                    let delta = response.drag_delta()[axis];
                                    let min = if axis == 0 { 150. } else { 78. };
                                    if high {
                                        next.max[axis] = (rect.max[axis] + delta).clamp(
                                            rect.min[axis] + min,
                                            screen.max[axis].max(rect.min[axis] + min),
                                        );
                                    } else {
                                        next.min[axis] = (rect.min[axis] + delta).clamp(
                                            screen.min[axis].min(rect.max[axis] - min),
                                            rect.max[axis] - min,
                                        );
                                    }
                                    state.size = Some(next.size());
                                    state.position = Some(next.min);
                                    ctx.request_repaint();
                                }
                            }
                        }
                    }
                });
            let rect = area.response.rect;
            if let Some(pos) = drag {
                let candidate = Rect::from_min_size(pos, rect.size());
                let aligned = snapped(
                    candidate,
                    ctx.content_rect(),
                    self.panels
                        .values()
                        .filter(|s| s.is_open)
                        .filter_map(|s| s.rect)
                        .chain(self.targets.iter().copied()),
                );
                let screen = ctx.content_rect();
                state.position =
                    Some(aligned.clamp(screen.min, (screen.max - rect.size()).max(screen.min)));
                ctx.request_repaint();
            } else if state.is_pinned {
                state.position = Some(rect.min);
            }
            state.rect = Some(rect);
            if close {
                state.is_open = false;
                state.is_pinned = false;
            }
        }
        let open = state.is_open;
        self.panels.insert(name, state);
        open
    }
}
#[test]
fn snap_aligns_nearby_edges_only() {
    let target = Rect::from_min_size(egui::pos2(20., 20.), vec2(100., 100.));
    for (x, expected) in [(116., 128.), (140., 128.), (141., 141.), (400., 400.)] {
        let rect = Rect::from_min_size(egui::pos2(x, 25.), vec2(80., 100.));
        assert_eq!(
            snapped(rect, Rect::EVERYTHING, [target].into_iter()),
            egui::pos2(expected, if x == 400. { 25. } else { 20. })
        );
    }
}

#[test]
fn title_drag_and_pin_survive_workspace_switch() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = Context::default();
    let mut layout = Layout::default();
    let mut frame = |active, event| {
        let _ = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                events: vec![event],
                ..Default::default()
            },
            |ui| {
                layout.show(
                    ui.ctx(),
                    "Scene",
                    None,
                    active,
                    pos2(30., 30.),
                    200.,
                    300.,
                    |ui| {
                        ui.label("Objects");
                    },
                );
            },
        );
        let state = &layout.panels["Scene"];
        (state.rect.unwrap(), state.is_pinned, state.is_open)
    };
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    let a = pos2(48., 45.);
    let b = a + vec2(110., 90.);
    for e in [
        Event::PointerMoved(a),
        Event::PointerMoved(a),
        press(a, true),
        Event::PointerMoved(b),
        press(b, false),
    ] {
        frame(true, e);
    }
    let (rect, _, _) = frame(true, Event::PointerMoved(b));
    assert!(rect.min.distance(pos2(140., 120.)) < 2., "{rect:?}");
    let edge = rect.right_center() - vec2(2., 0.);
    let end = edge + vec2(98., 0.);
    for e in [
        Event::PointerMoved(edge),
        press(edge, true),
        Event::PointerMoved(end),
        press(end, false),
    ] {
        frame(true, e);
    }
    let (resized, _, _) = frame(true, Event::PointerMoved(end));
    assert!(
        (resized.width() - rect.width() - 98.).abs() < 1.,
        "{rect:?} -> {resized:?}"
    );
    let edge = resized.center_bottom() - vec2(0., 2.);
    let end = edge + vec2(0., 90.);
    for e in [
        Event::PointerMoved(edge),
        press(edge, true),
        Event::PointerMoved(end),
        press(end, false),
    ] {
        frame(true, e);
    }
    let (rect, _, _) = frame(true, Event::PointerMoved(end));
    assert!(
        (rect.height() - resized.height() - 90.).abs() < 1.,
        "{resized:?} -> {rect:?}"
    );
    let pin = rect.right_top() + vec2(-34., 16.);
    for e in [
        Event::PointerMoved(pin),
        press(pin, true),
        press(pin, false),
    ] {
        frame(true, e);
    }
    for e in [
        Event::PointerMoved(b),
        press(b, true),
        Event::PointerMoved(a),
        press(a, false),
        Event::PointerMoved(edge),
        press(edge, true),
        Event::PointerMoved(end),
        press(end, false),
    ] {
        let (after, is_pinned, is_open) = frame(false, e);
        assert!(is_pinned && is_open);
        assert_eq!(after, rect);
    }
}

#[test]
fn snap_to_left_tabs_and_screen_insets() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    let rail = Rect::from_min_size(egui::pos2(12., 12.), vec2(46., 160.));
    for (x, y, a, b) in [
        (62., 14., 66., 12.),
        (19., 202., 8., 202.),
        (600., 395., 592., 392.),
        (24., 250., 24., 250.),
    ] {
        let rect = Rect::from_min_size(egui::pos2(x, y), vec2(200., 200.));
        assert_eq!(snapped(rect, screen, [rail].into_iter()), egui::pos2(a, b));
    }
}
