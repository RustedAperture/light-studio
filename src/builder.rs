use crate::{
    App, GOLD, Tab,
    room::{Opening, Room, Wall, simple},
    shapes::{Kind, Shape},
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Ui, vec2};
use glam::{Vec2, Vec3, Vec3Swizzles};
#[derive(Default, PartialEq, Copy, Clone)]
enum Tool {
    Floor,
    Wall,
    #[default]
    Object,
}
#[derive(Clone, Copy)]
enum Drag {
    Corner(usize),
    Endpoint(usize, usize, Vec2, Vec2),
    Draw(Vec2),
    Opening(Option<usize>, Vec2, Option<Vec2>),
    Move(Vec3, Option<usize>),
    Rotate(usize, Vec3, f32),
}
#[derive(Default)]
pub struct Builder {
    pub is_open: bool,
    tool: Tool,
    is_plan: bool,
    zoom: f32,
    focus: Vec2,
    draft: Option<Vec<Vec2>>,
    corner: Option<usize>,
    wall: Option<usize>,
    detail: Option<bool>,
    opening: Option<usize>,
    drag: Option<Drag>,
    add_at: Option<Vec2>,
    menu: Option<Pos2>,
    message: String,
}
#[derive(Copy, Clone)]
struct View {
    origin: Pos2,
    k: f32,
    plan: bool,
}
impl View {
    fn at(self, p: Vec2, h: f32) -> Pos2 {
        self.origin
            + if self.plan {
                vec2(p.x, p.y)
            } else {
                vec2((p.x - p.y) * 0.866, (p.x + p.y) * 0.5 - h)
            } * self.k
    }
    fn world(self, p: Pos2) -> Vec2 {
        let q = (p - self.origin) / self.k;
        if self.plan {
            Vec2::new(q.x, q.y)
        } else {
            Vec2::new(q.y + q.x / 1.732, q.y - q.x / 1.732)
        }
    }
    fn project(self, p: Vec3) -> Pos2 {
        self.at(p.xz(), p.y)
    }
}
fn segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.))
}
fn label(ui: &Ui, p: Pos2, text: &str) {
    ui.painter().text(
        p,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.),
        Color32::WHITE,
    );
}
impl Builder {
    fn close_outline(&mut self, room: &mut Room) {
        if let Some(points) = &self.draft {
            if simple(points) {
                room.outline = self.draft.take().unwrap();
                self.corner = None;
                self.message.clear();
            } else {
                self.message = "Use at least three corners without crossing edges".into();
            }
        }
    }
    fn toolbar(&mut self, ui: &mut Ui, room: &mut Room) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Return to scene").clicked() {
                self.is_open = false;
            }
            if self.detail.is_some() {
                if ui.button("Done").clicked() {
                    self.detail = None;
                    self.opening = None;
                }
                ui.selectable_value(&mut self.detail, Some(false), "Windows");
                ui.selectable_value(&mut self.detail, Some(true), "Doors");
                return;
            }
            ui.selectable_value(&mut self.is_plan, false, "Isometric");
            ui.selectable_value(&mut self.is_plan, true, "Plan");
            ui.selectable_value(&mut room.is_outside, false, "Indoor");
            if ui
                .selectable_value(&mut room.is_outside, true, "Outdoor")
                .clicked()
            {
                self.wall = None;
                self.tool = Tool::Object;
            }
            if !room.is_outside {
                ui.label("Wall height");
                ui.add(
                    egui::DragValue::new(&mut room.wall_height)
                        .speed(0.05)
                        .range(0.5..=20.),
                );
                ui.checkbox(&mut room.has_ceiling, "Ceiling");
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut room.is_snapping, "Snap");
            ui.menu_button(format!("{} · {}° ▾", room.grid, room.angle), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Grid size");
                    for step in [0.05, 0.1, 0.25, 0.5, 1., 2.] {
                        ui.selectable_value(&mut room.grid, step, step.to_string());
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Rotation");
                    for step in [0., 1., 5., 15., 30., 45., 90.] {
                        ui.selectable_value(
                            &mut room.angle,
                            step,
                            if step == 0. {
                                "Free".into()
                            } else {
                                format!("{step}°")
                            },
                        );
                    }
                });
            });
            if self.tool == Tool::Floor {
                if ui.button("New outline").clicked() {
                    self.draft = Some(vec![]);
                    self.corner = None;
                }
                if self.draft.is_some() && ui.button("Close outline").clicked() {
                    self.close_outline(room);
                }
                if self.draft.is_some() && ui.button("Cancel").clicked() {
                    self.draft = None;
                    self.corner = None;
                }
                if ui.button("Clear floor boundary").clicked() {
                    room.outline.clear();
                    self.draft = None;
                    self.corner = None;
                }
            }
            if self.detail.is_none()
                && let Some(i) = self.wall.filter(|&i| i < room.walls.len())
            {
                let w = &room.walls[i];
                ui.label(format!("Wall {} · {:.2}", i + 1, w.start.distance(w.end)));
                if ui.button("Wall detail").clicked() {
                    self.detail = Some(false);
                    self.opening = None;
                }
                if ui.button("Done").clicked() {
                    self.wall = None;
                    self.detail = None;
                }
            }
        });
        if !self.message.is_empty() {
            ui.colored_label(GOLD, &self.message);
        }
    }
    fn remove_corner(&mut self, room: &mut Room, index: usize) {
        let draft = self.draft.is_some();
        let points = self.draft.as_mut().unwrap_or(&mut room.outline);
        if index >= points.len() {
            return;
        }
        let mut next = points.clone();
        next.remove(index);
        if draft || simple(&next) {
            *points = next;
            self.corner = None;
        }
    }
    fn detail_view(&mut self, ui: &mut Ui, rect: Rect, room: &mut Room, i: usize) {
        let wall = &room.walls[i];
        let size = Vec2::new(wall.start.distance(wall.end), room.wall_height);
        let k = (rect.width() * 0.82 / size.x).min(rect.height() * 0.64 / size.y);
        let face = Rect::from_center_size(rect.center(), vec2(size.x, size.y) * k);
        let to = |v: Vec2| face.left_bottom() + vec2(v.x, -v.y) * k;
        let from = |p: Pos2| Vec2::new(p.x - face.left(), face.bottom() - p.y) / k;
        let painter = ui.painter();
        painter.rect_filled(face, 2., Color32::from_rgb(155, 140, 125));
        let r = ui.interact(face, ui.id().with("detail"), egui::Sense::click_and_drag());
        let pointer = r.interact_pointer_pos().unwrap_or_default();
        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
        let mut hit = None;
        for (j, o) in wall.openings.iter().enumerate() {
            let bounds = Rect::from_two_pos(to(o.min * size), to(o.max * size));
            painter.rect_filled(
                bounds,
                1.,
                if o.is_door {
                    Color32::from_rgb(62, 51, 46)
                } else {
                    Color32::from_rgb(69, 107, 133)
                },
            );
            let selected = self.opening == Some(j);
            painter.rect_stroke(
                bounds,
                1.,
                Stroke::new(2_f32, if selected { GOLD } else { Color32::WHITE }),
                egui::StrokeKind::Inside,
            );
            let d = (o.max - o.min) * size;
            label(ui, bounds.center(), &format!("{:.2} × {:.2}", d.x, d.y));
            if bounds.contains(start) {
                hit = Some(Drag::Opening(Some(j), from(start) - o.min * size, None));
            }
            for corner in [
                bounds.left_bottom(),
                bounds.right_top(),
                bounds.left_top(),
                bounds.right_bottom(),
            ] {
                painter.circle_filled(corner, 4., GOLD);
                if corner.distance(start) < 10. {
                    hit = Some(Drag::Opening(
                        Some(j),
                        from(bounds.center() + (bounds.center() - corner)),
                        Some(from(corner)),
                    ));
                }
            }
        }
        if r.clicked() || r.drag_started() {
            self.opening = match hit {
                Some(Drag::Opening(j, _, _)) => j,
                _ => None,
            };
        }
        if r.drag_started() {
            self.drag = hit.or(Some(Drag::Opening(None, room.snap(from(start)), None)));
        }
        if let Some(Drag::Opening(id, a, corner)) = self.drag {
            let b = room.snap(from(pointer)).clamp(Vec2::ZERO, size);
            let old = id.and_then(|j| wall.openings.get(j)).copied();
            let door = old.map_or(self.detail == Some(true), |o| o.is_door);
            let mut o = if let Some(old) = old.filter(|_| corner.is_none()) {
                let wh = old.max - old.min;
                let min = (room.snap(from(pointer) - a) / size).clamp(Vec2::ZERO, Vec2::ONE - wh);
                Opening {
                    min,
                    max: min + wh,
                    is_door: door,
                }
            } else {
                Opening {
                    min: a.min(b) / size,
                    max: a.max(b) / size,
                    is_door: door,
                }
            };
            if door {
                if let Some(old) = old
                    && corner.is_none_or(|p| p.y < 0.001)
                {
                    o.max.y = old.max.y;
                }
                o.min.y = 0.;
            }
            let valid = wall.fits(o, id) && (id.is_some() || wall.openings.len() < 32);
            painter.rect_stroke(
                Rect::from_two_pos(to(o.min * size), to(o.max * size)),
                0.,
                (2., if valid { GOLD } else { Color32::RED }),
                egui::StrokeKind::Inside,
            );
            if r.drag_stopped() && valid {
                let holes = &mut room.walls[i].openings;
                if let Some(j) = id {
                    holes[j] = o;
                } else {
                    self.opening = Some(holes.len());
                    holes.push(o);
                }
            }
        }
        if r.secondary_clicked() {
            self.menu = Some(pointer);
        }
        if let Some(j) = self.opening.filter(|&j| j < room.walls[i].openings.len()) {
            let name = if room.walls[i].openings[j].is_door {
                "Delete door"
            } else {
                "Delete window"
            };
            if ui
                .put(
                    Rect::from_center_size(face.center_bottom() + vec2(0., 24.), vec2(112., 25.)),
                    egui::Button::new(name),
                )
                .clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Delete))
            {
                room.walls[i].openings.remove(j);
                self.opening = None;
            }
        }
    }
}
impl Builder {
    fn floor(
        &mut self,
        ui: &mut Ui,
        v: View,
        r: &egui::Response,
        room: &mut Room,
        p: Pos2,
        start: Pos2,
    ) {
        if room.outline.is_empty() && self.draft.is_none() {
            self.draft = Some(vec![]);
        }
        let draft = self.draft.is_some();
        let point = room.snap(v.world(p));
        let points = self.draft.as_mut().unwrap_or(&mut room.outline);
        let mut hit = None;
        let mut insert = None;
        for (i, &point) in points.iter().enumerate() {
            let a = v.at(point, 0.);
            ui.painter().circle_filled(
                a,
                6.,
                if self.corner == Some(i) {
                    Color32::WHITE
                } else {
                    GOLD
                },
            );
            if a.distance(start) < 10. {
                hit = Some(i);
            }
            if !draft {
                let b = v.at(points[(i + 1) % points.len()], 0.);
                label(ui, a + (b - a) * 0.5, "+");
                if (a + (b - a) * 0.5).distance(start) < 10. {
                    insert = Some(i + 1);
                }
            }
        }
        if r.secondary_clicked()
            && let Some(i) = hit
        {
            self.remove_corner(room, i);
            return;
        }
        if r.clicked() {
            self.corner = hit;
            if draft {
                if hit == Some(0) && points.len() >= 3 {
                    self.close_outline(room);
                } else if hit.is_none() && points.len() < crate::room::MAX_CORNERS {
                    points.push(point);
                }
            }
            return;
        }
        if r.drag_started() {
            if let Some(i) = insert.filter(|_| points.len() < crate::room::MAX_CORNERS) {
                points.insert(i, (points[i - 1] + points[i % points.len()]) * 0.5);
                hit = Some(i);
            }
            self.corner = hit;
            self.drag = hit.map(Drag::Corner);
        }
        if let Some(Drag::Corner(i)) = self.drag
            && i < points.len()
        {
            let mut next = points.clone();
            next[i] = v.world(p);
            if room.is_snapping {
                next[i] = (next[i] / room.grid).round() * room.grid;
            }
            if draft || simple(&next) {
                *points = next;
            }
        }
        if let Some(i) = self.corner
            && (ui.input(|i| i.key_pressed(egui::Key::Delete))
                || ui
                    .put(
                        Rect::from_center_size(
                            r.rect.center_bottom() - vec2(0., 74.),
                            vec2(120., 26.),
                        ),
                        egui::Button::new("Delete corner"),
                    )
                    .clicked())
        {
            self.remove_corner(room, i);
        }
    }
    fn walls(
        &mut self,
        ui: &Ui,
        v: View,
        r: &egui::Response,
        room: &mut Room,
        p: Pos2,
        start: Pos2,
    ) -> bool {
        let mut hit = None;
        for (i, w) in room.walls.iter().enumerate() {
            let a = v.at(w.start, 0.);
            let b = v.at(w.end, 0.);
            let c = v.at(w.end, room.wall_height);
            let d = v.at(w.start, room.wall_height);
            let selected = self.wall == Some(i);
            let stroke = Stroke::new(
                if selected { 3_f32 } else { 2_f32 },
                if selected { GOLD } else { Color32::WHITE },
            );
            let art = ui.painter();
            if !v.plan {
                art.add(egui::Shape::convex_polygon(
                    vec![a, b, c, d],
                    Color32::from_white_alpha(43),
                    stroke,
                ));
                for o in &w.openings {
                    let f = |x: f32, y: f32| v.at(w.start.lerp(w.end, x), room.wall_height * y);
                    art.add(egui::Shape::convex_polygon(
                        vec![
                            f(o.min.x, o.min.y),
                            f(o.max.x, o.min.y),
                            f(o.max.x, o.max.y),
                            f(o.min.x, o.max.y),
                        ],
                        Color32::from_black_alpha(125),
                        stroke,
                    ));
                }
            }
            art.line_segment([a, b], stroke);
            let t = if (b.x - a.x).abs() < 0.001 {
                0.
            } else {
                ((start.x - a.x) / (b.x - a.x)).clamp(0., 1.)
            };
            let line = a.lerp(b, t);
            if segment(start, a, b) < 9.
                || segment(start, c, d) < 9.
                || segment(start, line, line + (d - a)) < 6.
            {
                hit = Some(i);
            }
            if selected {
                for (k, q) in [a, b, a.lerp(b, 0.5)].into_iter().enumerate() {
                    art.circle_filled(q, 6., GOLD);
                    if self.tool == Tool::Wall && r.drag_started() && q.distance(start) < 12. {
                        self.drag = Some(Drag::Endpoint(i, k, w.start, w.end));
                    }
                }
            }
        }
        if (r.secondary_clicked() || (r.clicked() && ui.input(|i| i.any_touches())))
            && self.tool != Tool::Floor
            && let Some(i) = hit
        {
            self.wall = Some(i);
            self.menu = Some(p);
            return true;
        }
        if self.tool != Tool::Wall {
            return false;
        }
        if r.clicked() {
            self.wall = hit;
        }
        if r.drag_started() && self.drag.is_none() {
            self.drag = Some(Drag::Draw(room.snap(v.world(start))));
        }
        let q = room.snap(v.world(p));
        match self.drag {
            Some(Drag::Draw(a)) => {
                ui.painter()
                    .line_segment([v.at(a, 0.), v.at(q, 0.)], (3., GOLD));
                label(ui, p - vec2(0., 16.), &format!("{:.2}", a.distance(q)));
                if r.drag_stopped() && a.distance(q) > 0.01 && room.walls.len() < 128 {
                    self.wall = Some(room.walls.len());
                    room.walls.push(Wall {
                        start: a,
                        end: q,
                        openings: vec![],
                    });
                }
            }
            Some(Drag::Endpoint(i, k, a, b)) if i < room.walls.len() => {
                let delta = room.snap(v.world(p) - v.world(start));
                let (x, y) = match k {
                    0 => (q, b),
                    1 => (a, q),
                    _ => (a + delta, b + delta),
                };
                if x.distance(y) > 0.01 {
                    room.walls[i].start = x;
                    room.walls[i].end = y;
                }
            }
            _ => {}
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete))
            && let Some(i) = self.wall.take()
        {
            room.walls.remove(i);
        }
        true
    }
    fn wall_menu(&mut self, ui: &mut Ui, room: &mut Room, index: usize) {
        if ui.button("Edit wall").clicked() {
            self.detail = None;
            self.tool = Tool::Wall;
            self.menu = None;
        }
        for (text, door) in [("Windows", false), ("Doors", true)] {
            if ui.button(text).clicked() {
                self.detail = Some(door);
                self.opening = None;
                self.menu = None;
            }
        }
        if ui.button("Delete wall").clicked() {
            room.walls.remove(index);
            self.wall = None;
            self.menu = None;
            self.detail = None;
        }
    }
}
fn counter(ui: &mut Ui, title: &str, x: &mut f32, step: f32, min: f32, max: f32) {
    ui.horizontal(|ui| {
        ui.add_sized([65., 22.], egui::Label::new(title));
        if ui.small_button("−").clicked() {
            *x = (*x - step).max(min);
        }
        ui.add(
            egui::DragValue::new(x)
                .range(min..=max)
                .speed(step * 0.1)
                .max_decimals(3),
        );
        if ui.small_button("+").clicked() {
            *x = (*x + step).min(max);
        }
    });
}
pub fn dimensions(ui: &mut Ui, s: &mut Shape) {
    let old = 2. * s.half_height();
    ui.horizontal(|ui| {
        ui.strong(format!("{:?}", s.kind));
        if ui.button("↺").on_hover_text("Reset size & angle").clicked() {
            s.size = Shape::new(s.kind, 0).size;
            s.rotation = Vec3::ZERO;
        }
    });
    counter(
        ui,
        if matches!(s.kind, Kind::Sphere | Kind::Cylinder) {
            "Diameter"
        } else {
            "Width"
        },
        &mut s.size.x,
        0.1,
        0.02,
        5.,
    );
    if s.kind != Kind::Sphere {
        counter(ui, "Height", &mut s.size.y, 0.1, 0.02, 5.);
    }
    if s.kind == Kind::Block {
        counter(ui, "Depth", &mut s.size.z, 0.1, 0.02, 5.);
    }
    s.resize_from_base(old);
}
fn gizmo(
    ui: &Ui,
    v: View,
    r: &egui::Response,
    room: &Room,
    p: Pos2,
    start: Pos2,
    drag: &mut Option<Drag>,
    center: Vec3,
    position: &mut Vec3,
    angles: &mut Vec3,
) {
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let colors = [
        Color32::from_rgb(255, 110, 103),
        Color32::from_rgb(107, 225, 150),
        Color32::from_rgb(95, 175, 255),
    ];
    let origin = v.project(center);
    let vector = |i: usize| (v.project(axes[i]) - v.origin) / v.k;
    let art = ui.painter();
    let mut nearest = 7.;
    let mut colors = colors;
    if let Some(Drag::Move(_, Some(axis)) | Drag::Rotate(axis, _, _)) = *drag {
        for (j, c) in colors.iter_mut().enumerate() {
            if j != axis {
                *c = c.gamma_multiply(0.32);
            }
        }
    }
    for i in 0..3 {
        if v.plan && i != 1 {
            continue;
        }
        let a = vector((i + 1) % 3);
        let b = vector((i + 2) % 3);
        let angle = |p: Pos2| {
            let q = p - origin;
            let det = a.x * b.y - a.y * b.x;
            ((a.x * q.y - a.y * q.x) / det).atan2((q.x * b.y - q.y * b.x) / det)
        };
        let ring: Vec<_> = (0..=64)
            .map(|j| {
                let t = j as f32 * std::f32::consts::TAU / 64.;
                origin + 44. * (a * t.cos() + b * t.sin())
            })
            .collect();
        for pair in ring.windows(2) {
            let d = segment(start, pair[0], pair[1]);
            if r.drag_started() && d < nearest {
                nearest = d;
                *drag = Some(Drag::Rotate(i, *angles, angle(start)));
            }
        }
        art.add(egui::Shape::line(ring, (2., colors[i])));
        if let Some(Drag::Rotate(axis, initial, t)) = *drag
            && axis == i
        {
            let mut d = (angle(p) - t).to_degrees();
            if room.is_snapping && room.angle > 0. {
                d = (d / room.angle).round() * room.angle;
            }
            let a = initial * std::f32::consts::PI / 180.;
            let rot = glam::Quat::from_axis_angle(axes[i], d.to_radians())
                * glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
            let (y, x, z) = rot.to_euler(glam::EulerRot::YXZ);
            *angles = glam::vec3(x, y, z) * (180. / std::f32::consts::PI);
            label(ui, p - vec2(0., 16.), &format!("{:.1}°", d));
        }
    }
    for i in 0..3 {
        if v.plan && i == 1 {
            continue;
        }
        let dir = vector(i).normalized();
        let tip = origin + dir * 76.;
        art.arrow(origin, dir * 76., (2.5, colors[i]));
        label(ui, tip + dir * 10., ["X", "Y", "Z"][i]);
        if r.drag_started() && segment(start, origin + dir * 12., tip) < 8. {
            *drag = Some(Drag::Move(*position, Some(i)));
        }
    }
    if let Some(Drag::Move(initial, axis)) = *drag {
        *position = initial;
        if let Some(i) = axis {
            let d = vector(i);
            let delta = (p - start).dot(d) / d.length_sq() / v.k;
            position[i] += room.snap(Vec2::splat(delta)).x;
        } else {
            let delta = room.snap(v.world(p) - v.world(start));
            position.x += delta.x;
            position.z += delta.y;
        }
    }
}
impl Builder {
    fn objects(
        &mut self,
        ui: &Ui,
        app: &mut App,
        v: View,
        r: &egui::Response,
        p: Pos2,
        start: Pos2,
    ) {
        let editor = &mut app.editors[app.s.is_study as usize];
        let mut hit = None;
        for (i, s) in editor.shapes().iter().enumerate() {
            let q = v.project(s.center);
            let color = Color32::from(egui::Rgba::from_rgb(
                s.material.color[0],
                s.material.color[1],
                s.material.color[2],
            ));
            let radius = (s.size.x * v.k * 0.45).max(7.);
            if s.kind == Kind::Cylinder {
                let a = s.rotation * std::f32::consts::PI / 180.;
                let rot = glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
                let ring = |h: f32| {
                    (0..32)
                        .map(|i| {
                            let t = std::f32::consts::TAU * i as f32 / 32.;
                            v.project(
                                s.center + rot * (glam::vec3(t.cos(), h, t.sin()) * s.size * 0.5),
                            )
                        })
                        .collect::<Vec<_>>()
                };
                let lower = ring(-1.);
                let upper = ring(1.);
                for i in 0..32 {
                    let j = (i + 1) % 32;
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![lower[i], lower[j], upper[j], upper[i]],
                        color.gamma_multiply(0.8),
                        Stroke::NONE,
                    ));
                }
                ui.painter().add(egui::Shape::convex_polygon(
                    upper,
                    color,
                    (1., Color32::WHITE),
                ));
            } else if s.kind == Kind::Sphere {
                ui.painter().circle_filled(q, radius, color);
            } else {
                let a = s.rotation * std::f32::consts::PI / 180.;
                let rot = glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
                for side in [-1., 1.] {
                    for k in 0..3 {
                        let pts = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| {
                            let mut pt = Vec3::ZERO;
                            pt[k] = side;
                            pt[(k + 1) % 3] = x;
                            pt[(k + 2) % 3] = y;
                            v.project(s.center + rot * (pt * s.size * 0.5))
                        });
                        ui.painter().add(egui::Shape::convex_polygon(
                            pts.to_vec(),
                            color.gamma_multiply(0.68),
                            (1., Color32::LIGHT_GRAY),
                        ));
                    }
                }
            }
            if start.distance(q) < radius.max(16.) {
                hit = Some((Some(i), 0));
            }
        }
        if app.s.is_figure_visible {
            for (i, f) in app
                .s
                .figures
                .iter()
                .enumerate()
                .filter(|(_, f)| f.is_visible)
            {
                let q = v.project(f.center());
                let h = v.k * f.scale;
                let art = ui.painter();
                if let Some(rig) = app.r.rig_for(&f.model) {
                    rig.restore(f.pose());
                    let joints: [Pos2; 15] =
                        std::array::from_fn(|j| v.project(f.position + rig.position(j) * f.scale));
                    for (j, parent) in crate::rig::PARENT.into_iter().enumerate().skip(1) {
                        let width = match j {
                            1 => 0.31,
                            6 | 7 | 12 | 13 => 0.15,
                            _ => 0.105,
                        };
                        art.line_segment(
                            [joints[parent], joints[j]],
                            (width * h, Color32::from_rgb(218, 204, 182)),
                        );
                        art.circle_filled(
                            joints[j],
                            width * h * 0.45,
                            Color32::from_rgb(170, 151, 124),
                        );
                        if segment(start, joints[parent], joints[j]) < 10. {
                            hit = Some((None, i));
                        }
                    }
                    art.circle_filled(
                        joints[2] + (joints[2] - joints[1]).normalized() * h * 0.12,
                        h * 0.14,
                        Color32::from_rgb(235, 220, 198),
                    );
                } else {
                    art.circle_filled(q, h * 0.2, Color32::LIGHT_GRAY);
                }
                if (start.x - q.x).abs() < h * 0.23
                    && (start.y - q.y).abs() < h * if v.plan { 0.23 } else { 1. }
                {
                    hit = Some((None, i));
                }
            }
        }
        if self.tool != Tool::Object {
            return;
        }
        let selected = editor
            .selected_center()
            .unwrap_or_else(|| app.s.figures[app.selected].center());
        let near_handles = start.distance(v.project(selected)) < 85.;
        if r.clicked() || r.secondary_clicked() || (r.drag_started() && !near_handles) {
            if let Some((shape, f)) = hit {
                editor.objects.selected = shape;
                if shape.is_none() {
                    app.selected = f;
                }
            }
            if self.menu.is_some() && self.wall.is_some() {
                return;
            }
            if r.secondary_clicked() || (r.clicked() && ui.input(|i| i.any_touches())) {
                self.menu = Some(p);
                self.wall = None;
                self.add_at = hit.is_none().then_some(app.s.room.snap(v.world(p)));
            }
        }
        if let Some(s) = editor
            .objects
            .selected
            .and_then(|i| editor.objects.items.get_mut(i))
        {
            if r.drag_started() && hit.is_some_and(|(id, _)| id.is_some()) {
                self.drag = Some(Drag::Move(s.center, None));
            }
            gizmo(
                ui,
                v,
                r,
                &app.s.room,
                p,
                start,
                &mut self.drag,
                s.center,
                &mut s.center,
                &mut s.rotation,
            );
            s.constrain();
        } else if app.s.is_figure_visible {
            let f = &mut app.s.figures[app.selected];
            if r.drag_started() && hit.is_some_and(|(id, i)| id.is_none() && i == app.selected) {
                self.drag = Some(Drag::Move(f.position, None));
            }
            let mut angles = f.pose().angles[0];
            gizmo(
                ui,
                v,
                r,
                &app.s.room,
                p,
                start,
                &mut self.drag,
                f.center(),
                &mut f.position,
                &mut angles,
            );
            f.pose_mut().angles[0] = angles;
            if !f.is_ground_ignored {
                f.position.y = f.position.y.max(0.);
            }
        }
    }
    fn object_menu(&mut self, ui: &mut Ui, app: &mut App) {
        let stage = app.s.is_study as usize;
        let ed = &mut app.editors[stage];
        if let Some(at) = self.add_at {
            egui::containers::menu::SubMenuButton::new("Add object").ui(ui, |ui| {
                for (label, kind) in [
                    ("Box", Kind::Block),
                    ("Sphere", Kind::Sphere),
                    ("Cylinder", Kind::Cylinder),
                    ("2D plane", Kind::Plane),
                ] {
                    if ui.button(label).clicked() {
                        let mut s = Shape::new(kind, 0);
                        s.center.x = at.x;
                        s.center.z = at.y;
                        s.constrain();
                        ed.objects.selected = Some(ed.objects.items.len());
                        ed.objects.items.push(s);
                        self.menu = None;
                    }
                }
                for (name, _) in crate::models::BUNDLED {
                    if ui
                        .add_enabled(
                            app.s.figures.len() < app.r.capacity,
                            egui::Button::new(name),
                        )
                        .clicked()
                    {
                        let mut f = crate::Mannequin::new(name);
                        f.position = glam::vec3(at.x, 0., at.y);
                        app.selected = app.s.figures.len();
                        app.s.figures.push(f);
                        app.s.is_figure_visible = true;
                        ed.objects.selected = None;
                        self.menu = None;
                    }
                }
            });
            return;
        }
        ui.set_width(176.);
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        if let Some(i) = ed.objects.selected {
            dimensions(ui, &mut ed.objects.items[i]);
        } else {
            let f = &mut app.s.figures[app.selected];
            ui.horizontal(|ui| {
                ui.strong(&f.model);
                if ui.button("↺").on_hover_text("Reset size & angle").clicked() {
                    f.scale = 1.;
                    f.pose_mut().angles[0] = Vec3::ZERO;
                }
            });
            let initial = f.scale * 100.;
            let mut scale = initial;
            counter(ui, "Scale %", &mut scale, 5., 10., 300.);
            if scale != initial {
                f.scale = scale / 100.;
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Undo").clicked() {
                app.undo();
                self.menu = None;
            }
            if ui.button("Delete").clicked() {
                app.remove_selected();
                self.menu = None;
            }
        });
    }
}
impl Builder {
    pub fn show(&mut self, ui: &mut Ui, app: &mut App) {
        let ctx = ui.ctx().clone();
        let room = &mut app.s.room;
        if room.is_outside && self.tool == Tool::Wall {
            self.tool = Tool::Object;
        }
        if self.wall.is_some_and(|i| i >= room.walls.len()) || room.is_outside {
            self.wall = None;
            self.detail = None;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.menu = None;
            self.wall = None;
            self.detail = None;
            self.drag = None;
            self.draft = None;
        }
        let rect = ui.max_rect();
        let r = ui.interact(rect, ui.id().with("build"), egui::Sense::click_and_drag());
        let p = r
            .interact_pointer_pos()
            .or_else(|| ctx.pointer_hover_pos())
            .unwrap_or_default();
        let start = ctx.input(|i| i.pointer.press_origin()).unwrap_or(p);
        ui.painter()
            .rect_filled(rect, 0., Color32::from_rgb(79, 75, 72));
        if let (Some(_), Some(i)) = (self.detail, self.wall) {
            self.detail_view(ui, rect, room, i);
        } else {
            let k = (rect.height() / 10.) * self.zoom.exp();
            let mut v = View {
                origin: rect.center() + vec2(0., rect.height() * 0.08),
                k,
                plan: self.is_plan,
            };
            v.origin -= v.at(self.focus, 0.) - v.origin;
            let n = (12. / room.grid).ceil() as i32;
            for j in -n..=n {
                let a = j as f32 * room.grid;
                for (x, y) in [
                    (Vec2::new(a, -12.), Vec2::new(a, 12.)),
                    (Vec2::new(-12., a), Vec2::new(12., a)),
                ] {
                    ui.painter().line_segment(
                        [v.at(x, 0.), v.at(y, 0.)],
                        (1., Color32::from_white_alpha(if j == 0 { 90 } else { 24 })),
                    );
                }
            }
            let outline = self.draft.as_ref().unwrap_or(&room.outline);
            let mut path: Vec<_> = outline.iter().map(|&x| v.at(x, 0.)).collect();
            if self.draft.is_none() && !path.is_empty() {
                paint_floor(
                    ui,
                    v,
                    outline,
                    0.,
                    Color32::from_rgba_unmultiplied(246, 205, 155, 45),
                );
                if room.has_ceiling && !room.is_outside && !v.plan {
                    paint_floor(
                        ui,
                        v,
                        outline,
                        room.wall_height,
                        Color32::from_white_alpha(22),
                    );
                }
                path.push(path[0]);
            }
            if path.len() > 1 {
                if room.has_ceiling && !room.is_outside && !v.plan {
                    ui.painter().add(egui::Shape::line(
                        path.iter()
                            .map(|q| *q - vec2(0., k * room.wall_height))
                            .collect(),
                        (2., Color32::from_white_alpha(96)),
                    ));
                }
                ui.painter().add(egui::Shape::line(path, (2., GOLD)));
            }
            if self.tool == Tool::Floor {
                self.floor(ui, v, &r, room, p, start);
            }
            if !room.is_outside {
                self.walls(ui, v, &r, room, p, start);
            }
            self.objects(ui, app, v, &r, p, start);
        }
        if self.tool == Tool::Object
            && self.detail.is_none()
            && self.menu.is_none()
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            app.remove_selected();
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        egui::Area::new("tools".into())
            .anchor(Align2::CENTER_BOTTOM, vec2(0., -12.))
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (tool, name) in [
                            (Tool::Floor, "Floor"),
                            (Tool::Wall, "Wall"),
                            (Tool::Object, "Object"),
                        ] {
                            if tool == Tool::Wall && app.s.room.is_outside {
                                continue;
                            }
                            if ui.selectable_value(&mut self.tool, tool, name).clicked() {
                                self.detail = None;
                                self.wall = None;
                                self.menu = None;
                            }
                        }
                        if ui.button("−").clicked() {
                            self.zoom = (self.zoom - 0.2).max(-1.);
                        }
                        if ui.button("+").clicked() {
                            self.zoom = (self.zoom + 0.2).min(1.5);
                        }
                        if ui.button("Centre selection").clicked() {
                            self.focus = app.orbit_selection().xz();
                        }
                    })
                });
            });
        self.menu(&ctx, app, r.secondary_clicked());
    }
    pub fn edit_at(&mut self, q: Pos2) {
        self.menu = Some(q);
        self.add_at = None;
        self.wall = None;
        self.detail = None;
    }
    pub fn menu(&mut self, ctx: &egui::Context, app: &mut App, opened: bool) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.menu = None;
        }
        if self.wall.is_some_and(|i| i >= app.s.room.walls.len()) {
            self.menu = None;
            self.wall = None;
        }
        if let Some(q) = self.menu {
            let panel = egui::Area::new("edit menu".into())
                .order(egui::Order::Foreground)
                .fixed_pos(q)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        if let Some(i) = self.wall {
                            self.wall_menu(ui, &mut app.s.room, i);
                        } else {
                            self.object_menu(ui, app);
                        }
                    });
                });
            if panel.response.clicked_elsewhere()
                && !egui::Popup::is_any_open(&ctx)
                && !opened
                && !ctx.input(|i| i.pointer.secondary_clicked())
            {
                self.menu = None;
            }
        }
    }
}
impl App {
    fn remove_selected(&mut self) {
        let ed = &mut self.editors[self.s.is_study as usize];
        if let Some(index) = ed.objects.selected.take() {
            ed.objects.items.remove(index);
            self.s
                .lighting
                .target_removed(crate::lighting::AimTarget::Shape {
                    is_study: self.s.is_study,
                    index,
                });
        } else if self.s.figures.len() > 1 {
            self.s
                .lighting
                .target_removed(crate::lighting::AimTarget::Mannequin(self.selected));
            self.s.figures.remove(self.selected);
            self.selected = 0;
            if self.s.figures.len() == 1 {
                self.s.figures[0].is_visible = true;
            }
        } else {
            self.s.is_figure_visible = false;
        }
    }
    pub fn building(&self) -> bool {
        self.tab == Tab::Stage && self.builder.is_open
    }
    pub fn build_controls(&mut self, ui: &mut Ui) {
        if ui
            .toggle_value(&mut self.builder.is_open, "Build room")
            .clicked()
        {
            self.builder.menu = None;
        }
        if self.building() {
            self.builder.toolbar(ui, &mut self.s.room);
        }
    }
}

// Between vertex heights, every pair of boundary intersections encloses a trapezoid.
fn paint_floor(ui: &Ui, v: View, outline: &[Vec2], h: f32, color: Color32) {
    let mut levels: Vec<_> = outline.iter().map(|p| p.y).collect();
    levels.sort_by(f32::total_cmp);
    levels.dedup();
    for pair in levels.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        let mut cuts = vec![];
        for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            if a.y.min(b.y) > lo || a.y.max(b.y) < hi {
                continue;
            }
            let x = |y| a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y);
            cuts.push([x(lo), x(hi)]);
        }
        cuts.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        for c in cuts.chunks_exact(2) {
            let points = [(c[0][0], lo), (c[1][0], lo), (c[1][1], hi), (c[0][1], hi)];
            ui.painter().add(egui::Shape::convex_polygon(
                points.map(|(x, y)| v.at(Vec2::new(x, y), h)).to_vec(),
                color,
                Stroke::NONE,
            ));
        }
    }
}
