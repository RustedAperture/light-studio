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
pub(crate) struct Objects {
    pub(crate) items: Vec<Shape>,
    pub(crate) selected: Option<usize>,
}

#[derive(Default, Clone)]
pub struct Editor {
    pub(crate) is_floor_selected: bool,
    pub(crate) objects: Objects,
}

pub(crate) enum SceneIcon {
    Figure,
    Shape(Kind),
}

pub(crate) fn scene_row(
    ui: &mut Ui,
    icon: SceneIcon,
    name: &str,
    selected: bool,
    material: Option<Material>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, name));
    let p = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(
            rect,
            6.,
            if selected {
                crate::controls::SELECTED
            } else {
                Color32::from_white_alpha(18)
            },
        );
    }
    let ink = if selected {
        Color32::from_rgb(255, 204, 137)
    } else {
        crate::controls::TEXT
    };
    let c = rect.left_center() + vec2(16., 0.);
    let stroke = egui::Stroke::new(1.35_f32, ink);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match icon {
        SceneIcon::Figure => {
            p.circle_stroke(c - vec2(0., 4.), 3., stroke);
            line(&[(-6., 7.), (-5., 3.), (0., 1.), (5., 3.), (6., 7.)]);
        }
        SceneIcon::Shape(Kind::Plane) => {
            line(&[(-8., 4.), (-3., -4.), (8., -4.), (3., 4.), (-8., 4.)])
        }
        SceneIcon::Shape(Kind::Sphere) => {
            p.circle_stroke(c, 6.5, stroke);
            line(&[(-4., 0.), (-3., -2.), (-1., -3.)]);
        }
        SceneIcon::Shape(Kind::Cylinder) => {
            p.add(egui::epaint::EllipseShape::stroke(
                c - vec2(0., 4.),
                vec2(6., 2.5),
                stroke,
            ));
            line(&[
                (-6., -4.),
                (-6., 4.),
                (-3., 6.),
                (3., 6.),
                (6., 4.),
                (6., -4.),
            ]);
        }
        SceneIcon::Shape(Kind::Block) => {
            crate::workspace::glyph(p, c, crate::Tab::Stage, ink, 0.72)
        }
    }
    p.text(
        c + vec2(16., 0.),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.),
        ink,
    );
    if let Some(mat) = material {
        let [r, g, b, _] = mat.record();
        p.circle(
            rect.right_center() - vec2(15., 0.),
            5.5,
            Color32::from(egui::Rgba::from_rgb(r, g, b)),
            (1., Color32::from_white_alpha(45)),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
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
    pub fn selected_plane(&mut self) -> Option<&mut Shape> {
        self.objects
            .items
            .get_mut(self.objects.selected?)
            .filter(|s| s.kind == Kind::Plane)
    }
    pub fn selected_center(&self) -> Option<glam::Vec3> {
        self.objects.selected.map(|i| self.objects.items[i].center)
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.objects.items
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
    pub fn surfaces(
        &mut self,
        ui: &mut Ui,
        floor: &Material,
        figure: Option<&Material>,
        pane: &mut Option<crate::room::PaneId>,
    ) {
        ui.spacing_mut().item_spacing.y = 2.;
        let mut row = |icon, name: &str, mat, selected| {
            let clicked =
                scene_row(ui, icon, name, selected && pane.is_none(), Some(mat)).clicked();
            if clicked {
                *pane = None;
            }
            clicked
        };
        if let Some(mat) = figure {
            if row(
                SceneIcon::Figure,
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
            SceneIcon::Shape(Kind::Plane),
            "Floor",
            *floor,
            self.objects.selected.is_none() && self.is_floor_selected,
        ) {
            self.objects.selected = None;
            self.is_floor_selected = true;
        }
        for (i, obj) in self.objects.items.iter().enumerate() {
            if row(
                SceneIcon::Shape(obj.kind),
                &format!("{:?} {}", obj.kind, i + 1),
                obj.material,
                self.objects.selected == Some(i),
            ) {
                self.objects.selected = Some(i);
            }
        }
    }
    pub fn surface_name(&self) -> String {
        match self.objects.selected {
            Some(i) => format!("{:?} {}", self.objects.items[i].kind, i + 1),
            None if self.is_floor_selected => "Floor".into(),
            None => "Mannequin".into(),
        }
    }

    pub fn materials(&mut self, ui: &mut Ui, floor: &mut Material, figure: Option<&mut Material>) {
        if let Some(i) = self.objects.selected {
            self.objects.items[i]
                .material
                .controls(ui, Material::OBJECT);
        } else if !self.is_floor_selected
            && let Some(mat) = figure
        {
            mat.controls(ui, Material::FIGURE);
        } else {
            floor.controls(ui, Material::FLOOR);
        }
    }

    pub fn pick_material(&mut self, surface: &egui::Response, view: Rect, camera: Camera) {
        if surface.clicked()
            && let Some(pos) = surface.interact_pointer_pos()
            && let Some(i) = self.pick(view, pos, camera)
        {
            self.objects.selected = Some(i);
        }
    }

    pub fn object_list(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.strong("Objects");
        ui.horizontal_wrapped(|ui| {
            for kind in [Kind::Block, Kind::Sphere, Kind::Cylinder, Kind::Plane] {
                if ui.button(format!("+ {kind:?}")).clicked() {
                    self.add(kind);
                }
            }
        });
    }
    pub fn controls(&mut self, ui: &mut Ui) -> Option<usize> {
        let mut deleted = None;
        if let Some(i) = self.objects.selected {
            let s = &mut self.objects.items[i];
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 6.);
                crate::controls::switch(ui, &mut s.is_ground_ignored, "Ignore ground collision");
                crate::builder::dimensions(ui, s);
                ui.horizontal(|ui| {
                    s.material.colour_control(ui);
                    if ui.button("Floor").clicked() {
                        s.center.y = s.floor_height();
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
                    deleted = Some(i);
                    self.objects.selected = None;
                }
            });
        }
        deleted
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
    pub fn overlay(
        &mut self,
        ui: &mut Ui,
        view: Rect,
        camera: Camera,
        surface: &egui::Response,
    ) -> bool {
        if self.shapes().is_empty() {
            return false;
        }

        let drag_id = surface.id.with("moving-object");
        if surface.drag_started() {
            // Route the entire gesture by its press location. Crossing an object
            // during an orbit must not move it or change the selection.
            let picked = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|pos| self.pick(view, pos, camera));
            ui.data_mut(|data| data.insert_temp(drag_id, picked.is_some()));
            if picked.is_some() {
                self.objects.selected = picked;
            }
        }
        if surface.clicked()
            && let Some(pos) = surface.interact_pointer_pos()
        {
            self.objects.selected = self.pick(view, pos, camera);
        }
        let is_object_drag =
            surface.dragged() && ui.data(|data| data.get_temp::<bool>(drag_id).unwrap_or(false));
        if let Some(i) = self.objects.selected
            && let Some((center, scale)) = camera.project(view, self.objects.items[i].center)
        {
            let s = &mut self.objects.items[i];
            let before = s.center;
            let delta = if is_object_drag {
                surface.drag_delta()
            } else {
                Vec2::ZERO
            };
            translate(ui, view, camera, &mut s.center, center, scale, delta);
            s.constrain();
            return is_object_drag || before != s.center;
        }
        false
    }
}

fn translate(
    ui: &mut Ui,
    view: Rect,
    camera: Camera,
    position: &mut glam::Vec3,
    center: Pos2,
    scale: f32,
    mut delta: Vec2,
) {
    let painter = ui.painter().with_clip_rect(view);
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
    translate(
        ui,
        view,
        camera,
        position,
        center,
        scale,
        surface.drag_delta(),
    );
    before != *position
}

pub fn figure_controls(ui: &mut Ui, p: &mut glam::Vec3, bottom: f32) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(4., 6.);
        ui.small("Drag the white centre or an axis tip");
        ui.horizontal(|ui| {
            for (i, (label, color)) in AXES.into_iter().enumerate() {
                ui.colored_label(color, label);
                ui.add(
                    DragValue::new(&mut p[i])
                        .speed(0.01)
                        .custom_formatter(crate::inspector::metres)
                        .custom_parser(crate::inspector::parse_metres)
                        .suffix(" m"),
                );
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Floor").clicked() {
                p.y = -bottom;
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
    fn orbit_drag_keeps_its_pivot_when_crossing_a_selected_object() {
        let view = Rect::from_min_size(pos2(0., 0.), vec2(1200., 650.));
        let ctx = Context::default();
        let mut editor = Editor::study();
        editor.objects.selected = Some(0);
        let pivot = editor.selected_center().unwrap();
        let start = Camera::default();
        let at = start.project(view, pivot).unwrap().0;
        let mut camera = start;
        let mut drag = |camera: &mut Camera, locked: bool, from: Pos2, to: Pos2| {
            let mut nav = crate::camera::Navigation::default();
            nav.is_locked = locked;
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            for event in [
                Event::PointerMoved(from),
                button(from, true),
                Event::PointerMoved(from.lerp(to, 0.5)),
                Event::PointerMoved(to),
                button(to, false),
            ] {
                let _ = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(view),
                        events: vec![event],
                        ..Default::default()
                    },
                    |ui| {
                        let surface =
                            ui.interact(view, ui.id().with("viewport"), Sense::click_and_drag());
                        let moving = editor.overlay(ui, view, *camera, &surface);
                        nav.point_handle(ui, view, camera);
                        if !moving {
                            nav.orbit_drag(camera, pivot, &surface);
                        }
                    },
                );
            }
            assert_eq!(editor.selected_center(), Some(pivot));
        };
        let empty = at - vec2(180., 130.);
        drag(&mut camera, true, empty, at);
        assert_eq!(camera, start);
        drag(&mut camera, false, empty, at);
        assert_ne!(camera, start);
        assert!(camera.project(view, pivot).unwrap().0.distance(at) < 0.001);
        camera.orbit_point = Some(pivot);
        let dest = at + vec2(42., -48.);
        drag(&mut camera, false, at, dest);
        assert!(
            camera
                .project(view, camera.orbit_point.unwrap())
                .unwrap()
                .0
                .distance(dest)
                < 0.001
        );
    }

    #[test]
    fn viewport_drags_select_and_move_on_axes() {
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
                    let surface =
                        ui.interact(view, ui.id().with("viewport"), Sense::click_and_drag());
                    editor.overlay(ui, view, Camera::default(), &surface);
                },
            );
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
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
        }
    }
}
