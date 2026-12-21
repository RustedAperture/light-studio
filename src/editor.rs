use crate::camera::Camera;
use crate::material::Material;
use crate::shapes::{Kind, STUDY, Shape};
use eframe::egui::{self, Color32, DragValue, Pos2, Rect, Sense, Ui, Vec2, vec2};

const AXES: [(&str, Color32); 3] = [
    ("X", Color32::from_rgb(255, 110, 103)),
    ("Y", Color32::from_rgb(107, 225, 150)),
    ("Z", Color32::from_rgb(95, 175, 255)),
];

#[derive(Default, Clone)]
struct Objects {
    items: Vec<Shape>,
    selected: Option<usize>,
}

#[derive(Default)]
pub struct Editor {
    is_floor_selected: bool,
    objects: Objects,
    undo: Vec<Objects>,
    redo: Vec<Objects>,
    drag: Option<Objects>,
}

impl Editor {
    pub fn study() -> Self {
        Self::from_shapes(STUDY.to_vec())
    }
    pub fn from_shapes(items: Vec<Shape>) -> Self {
        Self {
            objects: Objects {
                items,
                selected: None,
            },
            ..Default::default()
        }
    }
    pub fn shapes(&self) -> &[Shape] {
        &self.objects.items
    }
    fn record(&mut self, before: Objects) {
        if before.items != self.objects.items {
            self.redo.clear();
            self.undo.push(before);
        }
    }
    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.objects, prev));
        }
    }
    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.objects, next));
        }
    }
    fn add(&mut self, kind: Kind) {
        let i = self.objects.items.len();
        let mut shape = Shape::new(kind, i);
        while self
            .shapes()
            .iter()
            .any(|s| s.center.distance(shape.center) < 0.1)
        {
            shape.center.y += shape.size.y;
        }
        self.objects.items.push(shape);
        self.objects.selected = Some(i);
    }
    fn history(&mut self, ui: &mut Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
            {
                self.redo();
            }
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                self.undo();
            }
        });
    }

    pub fn materials(&mut self, ui: &mut Ui, floor: &mut Material, figure: Option<&mut Material>) {
        ui.spacing_mut().item_spacing = vec2(6., 8.);
        ui.strong("Surfaces");
        let mut row = |name: &str, mat: Material, selected: bool| {
            let [r, g, b, _] = mat.record();
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
                ui.painter()
                    .rect_filled(rect, 4., Color32::from(egui::Rgba::from_rgb(r, g, b)));
                let response = ui.add_sized([100., 23.], egui::Button::selectable(selected, name));
                ui.small(format!("{:?}", mat.finish));
                response.clicked()
            })
            .inner
        };
        if let Some(mat) = figure.as_deref() {
            if row(
                "Mannequin",
                *mat,
                self.objects.selected.is_none() && !self.is_floor_selected,
            ) {
                self.objects.selected = None;
                self.is_floor_selected = false;
            }
        } else {
            self.is_floor_selected = true;
        }
        if row(
            "Floor",
            *floor,
            self.objects.selected.is_none() && self.is_floor_selected,
        ) {
            self.objects.selected = None;
            self.is_floor_selected = true;
        }
        for (i, obj) in self.objects.items.iter().enumerate() {
            if row(
                &format!("{:?} {}", obj.kind, i + 1),
                obj.material,
                self.objects.selected == Some(i),
            ) {
                self.objects.selected = Some(i);
            }
        }
        ui.separator();
        if self.objects.selected.is_some() {
            ui.horizontal(|ui| {
                ui.strong("Object");
                self.history(ui);
            });
        }
        if let Some(i) = self.objects.selected {
            let before = self.objects.clone();
            self.objects.items[i]
                .material
                .controls(ui, Material::OBJECT);
            self.change(before, ui);
        } else if !self.is_floor_selected
            && let Some(mat) = figure
        {
            mat.controls(ui, Material::FIGURE);
            ui.small("One material covers the whole figure.");
        } else {
            floor.controls(ui, Material::FLOOR);
        }
    }

    pub fn pick_material(&mut self, ui: &mut Ui, view: Rect, camera: Camera) {
        let surface = ui.interact(view, ui.id().with("material-pick"), Sense::click());
        if surface.clicked()
            && let Some(pos) = surface.interact_pointer_pos()
            && let Some(i) = self.pick(view, pos, camera)
        {
            self.objects.selected = Some(i);
        }
    }

    pub fn controls(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Objects");
            self.history(ui);
        });
        let before = self.objects.clone();
        ui.horizontal_wrapped(|ui| {
            for kind in [Kind::Block, Kind::Sphere, Kind::Cylinder, Kind::Plane] {
                if ui.button(format!("+ {kind:?}")).clicked() {
                    self.add(kind);
                }
            }
        });
        if !self.objects.items.is_empty() {
            let label = |i: usize| format!("{:?} {}", self.objects.items[i].kind, i + 1);
            egui::ComboBox::from_id_salt("object")
                .width(203.)
                .selected_text(
                    self.objects
                        .selected
                        .map(label)
                        .unwrap_or("Select an object".into()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.objects.selected, None, "Clear selection");
                    for i in 0..self.objects.items.len() {
                        ui.selectable_value(&mut self.objects.selected, Some(i), label(i));
                    }
                });
        }
        if let Some(i) = self.objects.selected {
            let s = &mut self.objects.items[i];
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 6.);
                ui.small("Position");
                ui.horizontal(|ui| {
                    for (axis, (name, color)) in AXES.into_iter().enumerate() {
                        ui.colored_label(color, name);
                        ui.add(
                            DragValue::new(&mut s.center[axis])
                                .speed(0.01)
                                .fixed_decimals(2),
                        );
                    }
                });
                let old_height = 2. * s.half_height();
                ui.small(match s.kind {
                    Kind::Block => "Width  /  Height  /  Depth",
                    Kind::Sphere => "Diameter",
                    Kind::Cylinder => "Diameter  /  Height",
                    Kind::Plane => "Width  /  Height",
                });
                ui.horizontal(|ui| {
                    let dimensions = match s.kind {
                        Kind::Block => 3,
                        Kind::Sphere => 1,
                        Kind::Cylinder | Kind::Plane => 2,
                    };
                    for axis in 0..dimensions {
                        ui.add(
                            DragValue::new(&mut s.size[axis])
                                .speed(0.01)
                                .fixed_decimals(2)
                                .range(0.02..=5.),
                        );
                    }
                });
                if s.kind == Kind::Plane {
                    ui.small("Rotation · X / Y / Z");
                    ui.horizontal(|ui| {
                        for i in 0..3 {
                            ui.add(
                                DragValue::new(&mut s.rotation[i])
                                    .speed(1.)
                                    .range(-180.0..=180.)
                                    .suffix("°"),
                            );
                        }
                    });
                }
                s.resize_from_base(old_height);
                ui.horizontal(|ui| {
                    s.material.colour_control(ui);
                    if ui.button("Floor").clicked() {
                        s.center.y = 0.;
                    }
                });
                s.constrain();
            });
            ui.horizontal(|ui| {
                if ui.button("Deselect").clicked() {
                    self.objects.selected = None;
                }
                if ui.button("Delete").clicked() {
                    self.objects.items.remove(i);
                    self.objects.selected = None;
                }
            });
        }
        self.change(before, ui);
    }
    fn change(&mut self, before: Objects, ui: &Ui) {
        if ui.input(|i| i.pointer.primary_down()) {
            if before.items != self.objects.items {
                self.drag.get_or_insert(before);
            }
        } else {
            let previous = self.drag.take().unwrap_or(before);
            self.record(previous);
        }
    }
    fn pick(&self, view: Rect, pos: Pos2, camera: Camera) -> Option<usize> {
        let (origin, dir) = camera.ray(view, pos);
        self.shapes()
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.hit(origin, dir).map(|t| (i, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    pub fn overlay(&mut self, ui: &mut Ui, view: Rect, camera: Camera) -> bool {
        if self.shapes().is_empty() {
            return false;
        }
        let before = self.objects.clone();
        let surface = ui.interact(view, ui.id().with("pick"), Sense::click_and_drag());
        if (surface.clicked() || surface.drag_started())
            && let Some(pos) = ui
                .input(|i| i.pointer.press_origin())
                .or(surface.interact_pointer_pos())
        {
            self.objects.selected = self.pick(view, pos, camera);
        }
        if let Some(i) = self.objects.selected
            && let Some((center, scale)) = camera.project(view, self.objects.items[i].center)
        {
            let s = &mut self.objects.items[i];
            translate(ui, view, camera, &mut s.center, center, scale, surface);
            s.constrain();
        }
        self.change(before, ui);
        self.drag.is_some()
    }
}

fn translate(
    ui: &mut Ui,
    view: Rect,
    camera: Camera,
    position: &mut glam::Vec3,
    center: Pos2,
    scale: f32,
    surface: egui::Response,
) {
    let painter = ui.painter().with_clip_rect(view);
    let mut delta = surface.drag_delta();
    if surface.dragged() {
        surface.clone().on_hover_cursor(egui::CursorIcon::Grabbing);
    }
    for (axis, (name, color)) in AXES.into_iter().enumerate() {
        let dir = camera.axis(axis);
        let end = center + dir * 55.;
        let handle = ui
            .interact(
                Rect::from_center_size(end, Vec2::splat(26.)).intersect(view),
                ui.id().with(("axis", axis)),
                Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Grab);
        if handle.dragged() {
            delta = Vec2::ZERO;
            position[axis] += handle.drag_delta().dot(dir) / scale;
        }
        painter.arrow(center, end - center, (2.5, color));
        painter.text(
            end + dir * 11.,
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(13.),
            color,
        );
    }
    painter.circle_filled(center, 5., Color32::WHITE);
    *position += camera.drag(delta, scale);
}

pub fn move_figure(
    ui: &mut Ui,
    view: Rect,
    camera: Camera,
    position: &mut glam::Vec3,
    anchor: glam::Vec3,
) -> bool {
    let Some((center, scale)) = camera.project(view, *position + anchor) else {
        return false;
    };
    let before = *position;
    let surface = ui
        .interact(
            Rect::from_center_size(center, vec2(38., 38.)).intersect(view),
            ui.id().with("move-figure"),
            Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Grab);
    ui.painter()
        .with_clip_rect(view)
        .circle_stroke(center, 13., (2., Color32::WHITE));
    translate(ui, view, camera, position, center, scale, surface);
    before != *position
}

pub fn figure_controls(ui: &mut Ui, p: &mut glam::Vec3) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(4., 6.);
        ui.small("Drag the white centre or an axis tip");
        ui.horizontal(|ui| {
            for (i, (label, color)) in AXES.into_iter().enumerate() {
                ui.colored_label(color, label);
                ui.add(DragValue::new(&mut p[i]).speed(0.01).fixed_decimals(2));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Floor").clicked() {
                p.y = 0.;
            }
            if ui.button("Reset position").clicked() {
                *p = glam::Vec3::ZERO;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput, pos2};

    #[test]
    fn mannequin_handle_moves_freely_or_along_a_single_axis() {
        let camera = Camera::default();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.));
        let anchor = glam::Vec3::Y;
        let (center, scale) = camera.project(view, anchor).unwrap();
        for (offset, expected) in [
            (Vec2::ZERO, glam::vec3(20., 10., 0.)),
            (vec2(55., 0.), glam::Vec3::X * 20.),
        ] {
            let ctx = Context::default();
            let mut p = glam::Vec3::ZERO;
            let start = center + offset;
            for event in [
                Event::PointerMoved(start),
                Event::PointerButton {
                    pos: start,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerMoved(start + vec2(20., -10.)),
            ] {
                let _ = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(view),
                        events: vec![event],
                        ..Default::default()
                    },
                    |ui| {
                        move_figure(ui, view, camera, &mut p, anchor);
                    },
                );
            }
            assert!((p * scale).distance(expected) < 1e-4, "{p:?}");
        }
    }

    #[test]
    fn viewport_drags_select_move_and_undo_once() {
        let view = Rect::from_min_size(pos2(0., 0.), vec2(1200., 650.));
        let ctx = Context::default();
        let mut editor = Editor::study();
        let frame = |editor: &mut Editor, events| {
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(view),
                    events,
                    ..Default::default()
                },
                |ui| {
                    editor.overlay(ui, view, Camera::default());
                },
            );
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let start = editor.shapes()[0].center;
        let project = |p: glam::Vec3| view.center() + vec2(p.x, 1.14 - p.y) * 1000. / (5. - p.z);
        for (offset, axis) in [
            (Vec2::ZERO, None),
            (Camera::default().axis(2) * 55., Some(2)),
        ] {
            let before = editor.shapes()[0].center;
            let at = project(before) + offset;
            frame(&mut editor, vec![Event::PointerMoved(at)]);
            frame(&mut editor, vec![button(at, true)]);
            for distance in [16., 40.] {
                frame(
                    &mut editor,
                    vec![Event::PointerMoved(at + vec2(-distance, -distance * 0.3))],
                );
            }
            frame(&mut editor, vec![button(at + vec2(-40., -12.), false)]);
            let after = editor.shapes()[0].center;
            assert_eq!(editor.objects.selected, Some(0));
            if axis.is_some() {
                assert!(after.z > before.z);
                assert_eq!(after.x, before.x);
            } else {
                assert!(after.x < before.x && after.y > before.y);
                assert_eq!(after.z, before.z);
            }
            editor.undo();
            assert_eq!(editor.shapes()[0].center, before);
            editor.redo();
            assert_eq!(editor.shapes()[0].center, after);
        }
        editor.undo();
        editor.undo();
        assert_eq!(editor.shapes()[0].center, start);
    }
}
