use eframe::egui::{self, Context, Pos2, Rect, Ui, vec2};
use std::collections::HashMap;
#[derive(Default)]
struct State {
    rect: Option<Rect>,
    position: Option<Pos2>,
    is_pinned: bool,
    is_open: bool,
    grab: Option<egui::Vec2>,
}
#[derive(Default)]
pub struct Layout {
    panels: HashMap<&'static str, State>,
}

fn snapped(rect: Rect, others: impl Iterator<Item = Rect>) -> Pos2 {
    let mut shift = vec2(13., 13.);
    for other in others.filter(|r| r.expand(21.).intersects(rect)) {
        for axis in 0..2 {
            for d in [
                other.min[axis] - rect.min[axis],
                other.max[axis] - rect.max[axis],
                other.min[axis] - rect.max[axis] - 8.,
                other.max[axis] - rect.min[axis] + 8.,
            ] {
                if d.abs() <= 12. && d.abs() < shift[axis].abs() {
                    shift[axis] = d;
                }
            }
        }
    }
    for i in 0..2 {
        if shift[i] > 12. {
            shift[i] = 0.;
        }
    }
    rect.min + shift
}

impl Layout {
    pub fn show(
        &mut self,
        ctx: &Context,
        name: &'static str,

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
            if start.x > ctx.content_rect().center().x
                && let Some(rect) = state.rect
            {
                start.x = ctx.content_rect().right() - 12. - rect.width();
            }
            let area = egui::Area::new(egui::Id::new(("panel", name)))
                .fixed_pos(state.position.unwrap_or(start))
                .movable(false)
                .show(ctx, |ui| {
                    crate::workspace::frame(ctx).show(ui, |ui| {
                        ui.set_max_width(width.min((ctx.content_rect().width() - 24.).max(120.)));
                        let mut bounds = ui.available_rect_before_wrap();
                        bounds.min.y += 49.;
                        bounds.max.y = bounds.min.y + height.max(64.);
                        let mut content = ui
                            .new_child(egui::UiBuilder::new().id_salt("content").max_rect(bounds));
                        egui::ScrollArea::vertical()
                            .max_height(height.max(64.))
                            .auto_shrink([true, true])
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
                        ui.set_width(content.min_rect().width().max(title_width + 70.));
                        let top = ui
                            .horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                ui.strong(name);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        close = ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(18.),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Close")
                                            .clicked();
                                        if crate::workspace::pin(ui, state.is_pinned) {
                                            state.is_pinned = !state.is_pinned;
                                            state.position = state.rect.map(|r| r.min);
                                        }
                                    },
                                );
                            })
                            .response
                            .rect;
                        let mut handle = top;
                        handle.max.x = (top.right() - 60.).max(top.left());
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
                        ui.separator();
                        ui.advance_cursor_after_rect(content.min_rect());
                    })
                });
            let rect = area.response.rect;
            if let Some(pos) = drag {
                let candidate = Rect::from_min_size(pos, rect.size());
                let aligned = snapped(
                    candidate,
                    self.panels
                        .values()
                        .filter(|s| s.is_open)
                        .filter_map(|s| s.rect),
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
            snapped(rect, [target].into_iter()),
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
    let a = pos2(52., 52.);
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
    let pin = rect.right_top() + vec2(-49., 23.);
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
    ] {
        let (after, is_pinned, is_open) = frame(false, e);
        assert!(is_pinned && is_open);
        assert_eq!(after.min, rect.min);
    }
}
