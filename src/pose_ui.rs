use crate::camera::Camera;
use crate::camera::Ring;
use crate::rig::{NAMES, Rig};
use eframe::egui::{self, Color32, Rect, Stroke, Ui, vec2};
const COLORS: [Color32; 3] = [
    Color32::from_rgb(255, 120, 110),
    Color32::from_rgb(102, 226, 162),
    Color32::from_rgb(114, 183, 255),
];
const AXES: [&str; 3] = ["X", "Y", "Z"];

pub use crate::poses::PRESETS;

impl Rig {
    fn select_joint(&mut self, i: usize) {
        self.selected = i;
        self.axis = match i {
            0 => 1,
            3 | 9 => 2,
            _ => 0,
        };
    }
    pub fn controls(&mut self, ui: &mut Ui) {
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
        let [lo, hi] = self.pose().editable_range(self.selected, self.axis);
        let old = self.angles[self.selected][self.axis];
        if lo == hi {
            ui.small("Axis locked by joint limits");
        } else {
            let mut angle = old;
            if ui
                .add(
                    egui::Slider::new(&mut angle, lo..=hi)
                        .clamping(egui::SliderClamping::Edits)
                        .suffix("°")
                        .fixed_decimals(0),
                )
                .changed()
            {
                self.set_angle(angle);
            }
        }
        crate::controls::switch(ui, &mut self.limits, "Joint limits");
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
        let pivot = self.position(self.selected);
        if let Some((_, scale)) = camera.project(view, pivot) {
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let mut nearest = 5.5;
            let id = ui.id().with("pose-ring");
            let mut pick = None;
            let radius = (view.height() * 0.075).clamp(32., 62.);
            for (axis, normal) in self.rotation_axes().into_iter().enumerate() {
                let ring = Ring {
                    pivot,
                    normal,
                    radius: (radius + axis as f32 * 11.) / scale,
                };
                let points = ring.project(camera, view);
                if let Some(p) = pointer {
                    let distance = Ring::distance(&points, p);
                    if distance < nearest {
                        nearest = distance;
                        pick = Some((axis, ring));
                    }
                }
                painter.add(egui::Shape::line(
                    points,
                    Stroke::new(if self.axis == axis { 3. } else { 1.7_f32 }, COLORS[axis]),
                ));
            }
            if pick.is_some() || ui.ctx().is_being_dragged(id) {
                let response = ui
                    .interact(view, id, egui::Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if let Some((axis, ring)) = pick
                    && ui.input(|i| i.pointer.primary_pressed())
                {
                    self.axis = axis;
                    ui.data_mut(|data| data.insert_temp(id, ring));
                }
                if response.dragged()
                    && let Some(p) = pointer
                    && let Some(ring) = ui.data(|data| data.get_temp::<Ring>(id))
                {
                    let angle = ring.delta(camera, view, p - response.drag_delta(), p);
                    self.set_angle(self.angles[self.selected][self.axis] + angle.to_degrees());
                    moving = true;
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
fn projected_rings_follow_the_joint_and_drag_in_the_axis_plane() {
    let view = Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.));
    let camera = Camera::default();
    for mut rig in crate::models::test_rigs() {
        rig.wave();
        let pivot = rig.position(3);
        let scale = camera.project(view, pivot).unwrap().1;
        for normal in rig.rotation_axes() {
            let ring = Ring {
                pivot,
                normal,
                radius: 60. / scale,
            };
            let points = ring.project(camera, view);
            let turn = ring.delta(camera, view, points[0], points[12]);
            assert!((turn.to_degrees() - 45.).abs() < 0.1, "{normal:?}: {turn}");
        }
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

use crate::poses::Library;
impl Library {
    pub fn controls(&mut self, ui: &mut egui::Ui, rig: &mut Rig) {
        ui.horizontal(|ui| {
            ui.label("Pose");
            egui::ComboBox::from_id_salt("poses")
                .selected_text(
                    self.selected
                        .map_or("Choose pose", |i| self.entries[i].0.as_str()),
                )
                .show_ui(ui, |ui| {
                    for (i, (name, data)) in self.entries.iter().enumerate() {
                        if ui
                            .selectable_label(self.selected == Some(i), name)
                            .clicked()
                        {
                            data.apply(rig);
                            self.selected = Some(i);
                            self.edit = None;
                        }
                    }
                });
        });
        ui.add_enabled_ui(self.path.is_some(), |ui| {
            ui.horizontal(|ui| {
                if ui.button("+ Add").clicked() {
                    self.edit = Some((None, String::new()));
                }
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Edit"))
                    .clicked()
                    && let Some(i) = self.selected
                {
                    self.edit = Some((Some(i), self.entries[i].0.clone()));
                }
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Delete"))
                    .on_hover_text("Delete from all projects’ pose menus")
                    .clicked()
                    && let Some(i) = self.selected
                {
                    let mut entries = self.entries.clone();
                    entries.remove(i);
                    self.save(entries, None);
                }
            });
            if let Some((index, name)) = &mut self.edit {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Pose name")
                        .desired_width(170.),
                );
                let name = name.trim().to_string();
                let index = *index;
                let valid = self.is_name_available(index, &name);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(valid, egui::Button::new("Save current pose"))
                        .clicked()
                    {
                        self.save_pose(index, &name, &rig.pose());
                    }
                    if ui.button("Cancel").clicked() {
                        self.edit = None
                    }
                });
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(crate::GOLD, &self.error);
        }
    }
}
