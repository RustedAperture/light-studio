use crate::camera::Camera;
use crate::rig::{NAMES, Rig};
use eframe::egui::{self, Color32, Rect, Stroke, Ui, vec2};
use glam::Vec3;
const COLORS: [Color32; 3] = [
    Color32::from_rgb(255, 120, 110),
    Color32::from_rgb(102, 226, 162),
    Color32::from_rgb(114, 183, 255),
];
const AXES: [&str; 3] = ["X", "Y", "Z"];

type Preset = (&'static str, fn(&mut Rig));
pub const PRESETS: [Preset; 5] = [
    ("T-pose", Rig::reset_pose),
    ("Wave", Rig::wave),
    ("Seated", Rig::seated),
    ("Balance", Rig::balance),
    ("Spear", Rig::spear),
];

impl Rig {
    fn select_joint(&mut self, i: usize) {
        self.selected = i;
        self.axis = match i {
            0 => 1,
            3 | 9 => 2,
            _ => 0,
        };
    }
    pub fn wave(&mut self) {
        self.reset_pose();
        self.angles[3] = Vec3::new(-20., 65., 77.);
        self.angles[4].x = -94.;
        self.angles[9].z = -18.;
        self.angles[10].x = -28.;
        self.angles[12].x = -30.;
        self.angles[13].x = 52.;
        self.angles[2].z = -8.;
    }
    pub fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (name, apply) in PRESETS {
                if ui.button(name).clicked() {
                    apply(self);
                }
            }
        });
        ui.checkbox(&mut self.editing, "Pose joints");
        if !self.editing {
            return;
        }
        ui.spacing_mut().item_spacing.y = 7.;
        let mut selected = self.selected;
        egui::ComboBox::from_id_salt("joint")
            .selected_text(NAMES[selected])
            .width(192.)
            .show_ui(ui, |ui| {
                for (i, name) in NAMES.iter().enumerate() {
                    ui.selectable_value(&mut selected, i, *name);
                }
            });
        if selected != self.selected {
            self.select_joint(selected);
        }
        ui.horizontal(|ui| {
            for (i, axis) in AXES.iter().enumerate() {
                ui.selectable_value(
                    &mut self.axis,
                    i,
                    egui::RichText::new(format!("  {axis}  ")).color(COLORS[i]),
                );
            }
        });
        let (lo, hi) = self.range();
        let old = self.angles[self.selected][self.axis];
        if lo == hi && old == 0. {
            ui.small("Axis locked by joint limits");
        } else {
            let mut angle = old;
            if ui
                .add(
                    egui::Slider::new(&mut angle, lo.min(old)..=hi.max(old))
                        .suffix("°")
                        .fixed_decimals(0),
                )
                .changed()
            {
                self.set_angle(angle);
            }
        }
        ui.checkbox(&mut self.limits, "Joint limits");
        ui.horizontal(|ui| {
            if ui.button("Reset joint").clicked() {
                self.reset_joint(self.selected);
            }
            if ui.button("Reset pose").clicked() {
                self.reset_pose();
            }
        });
        ui.small("Select a dot, then drag a coloured ring.");
    }
    pub fn overlay(&mut self, ui: &mut Ui, view: Rect, camera: Camera) -> bool {
        if !self.editing {
            return false;
        }
        let painter = ui.painter().with_clip_rect(view);
        let mut moving = false;
        if let Some((center, _)) = camera.project(view, self.position(self.selected)) {
            let radius = (view.height() * 0.075).clamp(32., 62.);
            let pointer = ui.input(|i| i.pointer.interact_pos());
            for (axis, color) in COLORS.into_iter().enumerate() {
                let r = radius + axis as f32 * 11.;
                let id = ui.id().with(("pose-ring", axis));
                let hovered = pointer.is_some_and(|p| ((p - center).length() - r).abs() < 5.5);
                let active = ui.ctx().is_being_dragged(id);
                let selected = self.axis == axis;
                painter.circle_stroke(
                    center,
                    r,
                    Stroke::new(if selected { 3. } else { 1.5_f32 }, color),
                );
                let angle = -self.angles[self.selected][axis].to_radians();
                painter.circle_filled(
                    center + egui::Vec2::angled(angle) * r,
                    if selected { 5. } else { 3. },
                    color,
                );
                if hovered || active {
                    let resp = ui
                        .interact(view, id, egui::Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::Grab);
                    if resp.clicked() || resp.dragged() {
                        self.axis = axis;
                    }
                    if resp.dragged()
                        && let Some(p) = pointer
                    {
                        // The collarbone moves the shoulder during rotation. Measure
                        // the entire drag around the point where the gesture began.
                        let pivot = ui.data_mut(|data| {
                            if resp.drag_started() {
                                data.insert_temp(id, center);
                            }
                            data.get_temp(id).unwrap_or(center)
                        });
                        let now = p - pivot;
                        let prev = now - resp.drag_delta();
                        if now.length() > 5. && prev.length() > 5. {
                            let diff = egui::emath::normalized_angle(prev.angle() - now.angle());
                            self.set_angle(self.angles[self.selected][axis] + diff.to_degrees());
                        }
                        moving = true;
                    }
                }
            }
        }
        for (i, name) in NAMES.iter().enumerate() {
            let Some((p, _)) = camera.project(view, self.position(i)) else {
                continue;
            };
            if !view.contains(p) {
                continue;
            }
            let resp = ui
                .interact(
                    Rect::from_center_size(p, vec2(16., 16.)),
                    ui.id().with(("joint", i)),
                    egui::Sense::click(),
                )
                .on_hover_text(*name);
            if resp.clicked() {
                self.select_joint(i);
            }
            let c = if i == self.selected || resp.hovered() {
                crate::GOLD
            } else {
                Color32::WHITE
            };
            painter.circle(
                p,
                5.,
                c,
                Stroke::new(1.5_f32, Color32::from_black_alpha(195)),
            );
        }
        moving
    }
}

#[test]
fn drag_ring_rotates_shoulder_after_pointer_leaves_ring() {
    use egui::{Context, Event, Modifiers, PointerButton, RawInput, pos2};
    let ctx = Context::default();
    let mut rig = crate::models::test_rigs().next().unwrap();
    rig.editing = true;
    rig.angles[3].z = 0.;
    let view = Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.));
    let p = rig.position(3);
    let center = view.center() + vec2(p.x, 1.14 - p.y) * 800. * 5. / (3.25 * (5. - p.z));
    let start = center + vec2(82., 0.);
    let mut frame = |events| {
        let _ = ctx.run_ui(
            RawInput {
                screen_rect: Some(view),
                events,
                ..Default::default()
            },
            |ui| {
                rig.overlay(ui, view, Camera::default());
            },
        );
    };
    frame(vec![Event::PointerMoved(start)]);
    frame(vec![Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    frame(vec![Event::PointerMoved(center + vec2(77., -15.))]);
    frame(vec![Event::PointerMoved(center + vec2(0., -110.))]);
    assert!((rig.angles[3].z - 90.).abs() < 1., "{:?}", rig.angles[3]);
}
