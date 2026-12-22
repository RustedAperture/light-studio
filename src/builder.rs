use crate::{
    App, GOLD, Tab,
    room::{Opening, Room, Wall, simple},
    scene::{METRES_PER_UNIT, STANDING_METRES},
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
    Move(Vec3, Pos2, Option<usize>),
    Rotate(usize, Vec3, f32),
}
#[derive(Default)]
pub struct Builder {
    pub is_open: bool,
    tool: Tool,
    zoom: f32,
    focus: Vec2,
    draft: Option<Vec<Vec2>>,
    corner: Option<usize>,
    wall: Option<usize>,
    detail: Option<bool>,
    opening: Option<usize>,
    drag: Option<Drag>,
    add_at: Option<Vec2>,
    is_floor_menu: bool,
    menu: Option<Pos2>,
    message: String,
}
#[derive(Copy, Clone)]
struct View {
    origin: Pos2,
    k: f32,
}
impl View {
    fn at(self, p: Vec2, h: f32) -> Pos2 {
        self.origin + vec2((p.x - p.y) * 0.866, (p.x + p.y) * 0.5 - h) * self.k
    }
    fn world(self, p: Pos2) -> Vec2 {
        let q = (p - self.origin) / self.k;
        Vec2::new(q.y + q.x / 1.732, q.y - q.x / 1.732)
    }
    fn project(self, p: Vec3) -> Pos2 {
        self.at(p.xz(), p.y)
    }
}
pub fn segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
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
    pub fn snap_controls(ui: &mut Ui, room: &mut Room) {
        ui.horizontal(|ui| {
            crate::controls::switch(ui, &mut room.is_snapping, "Snap");
            ui.menu_button(
                format!("{:.2} m · {}°", room.grid * METRES_PER_UNIT, room.angle),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Grid (m)");
                        for step in [0.05, 0.1, 0.25, 0.5, 1., 2.] {
                            ui.selectable_value(
                                &mut room.grid,
                                step / METRES_PER_UNIT,
                                step.to_string(),
                            );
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
                },
            );
        });
    }
    fn toolbar(&mut self, ui: &mut Ui, room: &mut Room, floor_size: Vec2) {
        ui.horizontal_wrapped(|ui| {
            if self.detail.is_some() {
                if ui.button("Done").clicked() {
                    self.detail = None;
                    self.opening = None;
                }
                ui.selectable_value(&mut self.detail, Some(false), "Windows");
                ui.selectable_value(&mut self.detail, Some(true), "Doors");
                return;
            }
        });
        if self.detail == Some(true) {
            let d = crate::room::DOOR_PANEL * METRES_PER_UNIT;
            ui.label(format!("Door · {:.3} × {:.3} m", d.x, d.y))
                .on_hover_text("Click to place · Drag for a custom size");
        }
        if self.detail.is_none() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut room.is_outside, false, "Indoor");
                if ui
                    .selectable_value(&mut room.is_outside, true, "Outdoor")
                    .clicked()
                {
                    self.wall = None;
                    self.tool = Tool::Object;
                }
            });
            let mut is_unlimited = room.outline.is_empty();
            if crate::controls::switch(ui, &mut is_unlimited, "Ground plane").changed() {
                room.toggle_floor(floor_size);
                self.draft = None;
                self.corner = None;
                self.drag = None;
            }
            if !room.is_outside {
                ui.horizontal(|ui| {
                    ui.label("Wall height");
                    let mut height = room.wall_height;
                    if ui
                        .add(
                            egui::DragValue::new(&mut height)
                                .speed(0.01 / METRES_PER_UNIT)
                                .custom_formatter(crate::inspector::metres)
                                .custom_parser(crate::inspector::parse_metres)
                                .suffix(" m")
                                .range(0.5..=20.),
                        )
                        .changed()
                    {
                        room.resize_height(height);
                    }
                });
                crate::controls::switch(ui, &mut room.has_ceiling, "Ceiling");
            }
        }
        if self.tool != Tool::Floor && self.wall.is_none() {
            return;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if self.tool == Tool::Floor && !room.outline.is_empty() {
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
            }
            if self.detail.is_none()
                && let Some(i) = self.wall.filter(|&i| i < room.walls.len())
            {
                let w = &room.walls[i];
                ui.label(format!(
                    "Wall {} · {:.2} m",
                    i + 1,
                    w.start.distance(w.end) * METRES_PER_UNIT
                ));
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
        let pointer = r
            .interact_pointer_pos()
            .or(r.hover_pos())
            .unwrap_or_default();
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
            let d = if o.is_door {
                o.door_panel_size(size)
            } else {
                (o.max - o.min) * size
            } * METRES_PER_UNIT;
            label(ui, bounds.center(), &format!("{:.3} × {:.3} m", d.x, d.y));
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
        let mut placement = None;
        if self.detail == Some(true)
            && self.drag.is_none()
            && hit.is_none()
            && !r.drag_started()
            && let Some(pos) = r.hover_pos().or(r.interact_pointer_pos())
        {
            let center = room.snap(from(pos)).x;
            if let Some(door) = wall.standard_door(room.wall_height, center) {
                let bounds = Rect::from_two_pos(to(door.min * size), to(door.max * size));
                painter.rect_filled(bounds, 2., GOLD.gamma_multiply(0.18));
                painter.rect_stroke(bounds, 2., (2., GOLD), egui::StrokeKind::Inside);
                if r.clicked() {
                    placement = Some(door);
                }
            } else {
                label(ui, pos - vec2(0., 18.), "No room for a standard door");
            }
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
                let offset = if old.is_door {
                    Vec2::new(wh.x * size.x * 0.5, 0.)
                } else {
                    Vec2::ZERO
                };
                let min = ((room.snap(from(pointer) - a + offset) - offset) / size)
                    .clamp(Vec2::ZERO, Vec2::ONE - wh);
                Opening {
                    min,
                    max: min + wh,
                    ..old
                }
            } else {
                Opening {
                    min: a.min(b) / size,
                    max: a.max(b) / size,
                    is_door: door,
                    pane: old.map_or_else(crate::room::glass, |o| o.pane),
                    is_open: old.is_some_and(|o| o.is_open),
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
        if let Some(door) = placement {
            let openings = &mut room.walls[i].openings;
            self.opening = Some(openings.len());
            openings.push(door);
        }
        if r.secondary_clicked() {
            self.menu = Some(pointer);
        }
        if let Some(j) = self.opening.filter(|&j| j < room.walls[i].openings.len()) {
            let is_door = room.walls[i].openings[j].is_door;
            let name = if is_door {
                let door = &mut room.walls[i].openings[j];
                if ui
                    .put(
                        Rect::from_center_size(
                            face.center_bottom() + vec2(-60., 24.),
                            vec2(112., 25.),
                        ),
                        egui::Button::new(if door.is_open {
                            "Close door"
                        } else {
                            "Open door"
                        }),
                    )
                    .clicked()
                {
                    door.is_open ^= true;
                }
                "Delete door"
            } else {
                "Delete window"
            };
            if ui
                .put(
                    Rect::from_center_size(
                        face.center_bottom() + vec2(if is_door { 60. } else { 0. }, 24.),
                        vec2(112., 25.),
                    ),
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
            if !draft || i + 1 < points.len() {
                let next = points[(i + 1) % points.len()];
                let mid = a.lerp(v.at(next, 0.), 0.5);
                label(
                    ui,
                    mid - vec2(0., 17.),
                    &format!("{:.2} m", point.distance(next) * METRES_PER_UNIT),
                );
            }
            if !draft {
                let b = v.at(points[(i + 1) % points.len()], 0.);
                label(ui, a + (b - a) * 0.5, "+");
                if (a + (b - a) * 0.5).distance(start) < 10. {
                    insert = Some(i + 1);
                }
            }
        }
        if r.hovered() && self.menu.is_none() {
            let node = v.at(point, 0.);
            if draft && let Some(&last) = points.last() {
                let a = v.at(last, 0.);
                if a.distance(node) > 1. {
                    ui.painter()
                        .extend(egui::Shape::dashed_line(&[a, node], (2., GOLD), 7., 4.));
                    ui.painter().text(
                        a.lerp(node, 0.5) - vec2(0., 16.),
                        Align2::CENTER_CENTER,
                        format!("{:.2} m", point.distance(last) * METRES_PER_UNIT),
                        FontId::proportional(14.),
                        GOLD,
                    );
                }
                if points.len() >= 2 && node.distance(v.at(points[0], 0.)) > 1. {
                    ui.painter().extend(egui::Shape::dashed_line(
                        &[node, v.at(points[0], 0.)],
                        (1.5, Color32::LIGHT_GRAY),
                        2.,
                        5.,
                    ));
                }
            }
            ui.painter().circle_stroke(node, 8., (2., GOLD));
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
                if (hit == Some(0) || points.first() == Some(&point)) && points.len() >= 3 {
                    self.close_outline(room);
                } else if hit.is_none()
                    && !points.contains(&point)
                    && points.len() < crate::room::MAX_CORNERS
                {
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
            {
                art.add(egui::Shape::convex_polygon(
                    vec![a, b, c, d],
                    preview_colour(w.colours[w.visible_side()], 0.72),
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
                        if o.is_door {
                            if o.is_open {
                                Color32::from_black_alpha(125)
                            } else {
                                Color32::from_rgb(137, 88, 57)
                            }
                        } else {
                            Color32::from_rgba_unmultiplied(129, 197, 230, 104)
                        },
                        (3., Color32::from_rgb(232, 222, 203)),
                    ));
                    if o.is_door && !o.is_open {
                        let handle = o.min + (o.max - o.min) * Vec2::new(0.82, 0.47);
                        art.circle_filled(f(handle.x, handle.y), 3., GOLD);
                    }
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
                label(
                    ui,
                    p - vec2(0., 16.),
                    &format!("{:.2} m", a.distance(q) * METRES_PER_UNIT),
                );
                if r.drag_stopped() && a.distance(q) > 0.01 && room.walls.len() < 128 {
                    self.wall = Some(room.walls.len());
                    room.walls.push(Wall {
                        colours: [[0.68; 3]; 2],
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
        let wall = &mut room.walls[index];
        let side = wall.visible_side();
        for (label, index) in [("Visible face", side), ("Opposite face", 1 - side)] {
            ui.horizontal(|ui| {
                ui.add_sized([100., 22.], egui::Label::new(label));
                crate::material::colour_button(ui, &mut wall.colours[index]);
            });
        }
        ui.separator();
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
                .fixed_decimals(2)
                .suffix(" m")
                .clamp_existing_to_range(false),
        );
        if ui.small_button("+").clicked() {
            *x = (*x + step).min(max);
        }
    });
}
pub fn dimensions(ui: &mut Ui, s: &mut Shape) {
    let old = 2. * s.half_height();
    let mut size = s.size * METRES_PER_UNIT;
    ui.horizontal(|ui| {
        ui.strong(format!("{:?}", s.kind));
        if ui.button("↺").on_hover_text("Reset size & angle").clicked() {
            size = Shape::new(s.kind, 0).size * METRES_PER_UNIT;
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
        &mut size.x,
        0.1,
        0.02 * METRES_PER_UNIT,
        5. * METRES_PER_UNIT,
    );
    if s.kind != Kind::Sphere {
        counter(
            ui,
            "Height",
            &mut size.y,
            0.1,
            0.02 * METRES_PER_UNIT,
            5. * METRES_PER_UNIT,
        );
    }
    if s.kind == Kind::Block {
        counter(
            ui,
            "Depth",
            &mut size.z,
            0.1,
            0.02 * METRES_PER_UNIT,
            5. * METRES_PER_UNIT,
        );
    }
    if size != s.size * METRES_PER_UNIT {
        s.size = size / METRES_PER_UNIT;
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
    let initial_angles = *angles;
    let mut colors = colors;
    if let Some(Drag::Move(_, _, Some(axis)) | Drag::Rotate(axis, _, _)) = *drag {
        for (j, c) in colors.iter_mut().enumerate() {
            if j != axis {
                *c = c.gamma_multiply(0.32);
            }
        }
    }
    for i in 0..3 {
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
                *drag = Some(Drag::Rotate(i, initial_angles, angle(start)));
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
        let dir = vector(i).normalized();
        let tip = origin + dir * 76.;
        art.arrow(origin, dir * 76., (2.5, colors[i]));
        label(ui, tip + dir * 10., ["X", "Y", "Z"][i]);
        if r.drag_started() && segment(start, origin + dir * 12., tip) < 8. {
            *angles = initial_angles;
            *drag = Some(Drag::Move(*position, start, Some(i)));
        }
    }
    if let Some(Drag::Move(initial, start, axis)) = *drag {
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
        for (i, s) in editor
            .shapes()
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_visible)
        {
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
                if (start.x - q.x).abs() < h * 0.23 && (start.y - q.y).abs() < h {
                    hit = Some((None, i));
                }
            }
        }
        if self.tool != Tool::Object {
            return;
        }
        if r.clicked() || r.secondary_clicked() {
            if r.clicked() || hit.is_some() {
                app.choose(
                    hit.map(|(s, i)| {
                        s.map_or(
                            crate::selection::Item::Figure(i),
                            crate::selection::Item::Shape,
                        )
                    }),
                    ui.input(|i| i.modifiers.command),
                );
            }
            if self.menu.is_some() && self.wall.is_some() {
                return;
            }
            if r.secondary_clicked() || (r.clicked() && ui.input(|i| i.any_touches())) {
                self.menu = Some(p);
                self.wall = None;
                self.is_floor_menu = hit.is_none() && inside_floor(&app.s.room.outline, v.world(p));
                self.add_at = hit.is_none().then_some(app.s.room.snap(v.world(p)));
            }
        }
        let editor = &mut app.editors[app.s.is_study as usize];
        if let Some(s) = editor
            .objects
            .selected
            .and_then(|i| editor.objects.items.get_mut(i))
            .filter(|s| s.is_visible)
        {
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
        } else if app.s.is_figure_visible
            && app.s.figures[app.selected].is_visible
            && matches!(
                app.selection.last(),
                Some(crate::selection::Item::Figure(_))
            )
        {
            let f = &mut app.s.figures[app.selected];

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
            f.constrain_ground(app.r.rig_for(&f.model));
        }
        // Resolve handles against the old selection before retargeting a body drag.
        if r.drag_started()
            && self.drag.is_none()
            && let Some((shape, figure)) = hit
        {
            editor.objects.selected = shape;
            app.selection = vec![shape.map_or(
                crate::selection::Item::Figure(figure),
                crate::selection::Item::Shape,
            )];
            let position = if let Some(i) = shape {
                &mut editor.objects.items[i].center
            } else {
                app.selected = figure;
                &mut app.s.figures[figure].position
            };
            self.drag = Some(Drag::Move(*position, start, None));
            let delta = app.s.room.snap(v.world(p) - v.world(start));
            position.x += delta.x;
            position.z += delta.y;
        }
    }
    fn object_menu(&mut self, ui: &mut Ui, app: &mut App) {
        if self.is_floor_menu {
            ui.horizontal(|ui| {
                ui.label("Floor colour");
                crate::material::colour_button(ui, &mut app.s.floor.color);
            });
            if self.add_at.is_none() {
                return;
            }
        }
        if let Some(at) = self.add_at {
            egui::containers::menu::SubMenuButton::new("Add object").ui(ui, |ui| {
                if app.add_object_menu(ui, Some(at)) {
                    self.menu = None;
                }
            });
            return;
        }
        let ed = &mut app.editors[app.s.is_study as usize];
        ui.set_width(196.);
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        if let Some(i) = ed.objects.selected {
            dimensions(ui, &mut ed.objects.items[i]);
        } else if let Some(f) = app.s.figures.get_mut(app.selected) {
            ui.horizontal(|ui| {
                ui.strong(&f.model);
                if ui.button("↺").on_hover_text("Reset size & angle").clicked() {
                    f.resize(1., app.r.rig_for(&f.model));
                    f.pose_mut().angles[0] = Vec3::ZERO;
                }
            });
            let mut height = f.scale * STANDING_METRES;
            counter(ui, "Height", &mut height, 0.05, 0.19, 5.7);
            if height != f.scale * STANDING_METRES {
                f.resize(height / STANDING_METRES, app.r.rig_for(&f.model));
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
                paint_floor(ui, v, outline, 0., preview_colour(app.s.floor.color, 0.48));
                if room.has_ceiling && !room.is_outside {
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
                if room.has_ceiling && !room.is_outside {
                    ui.painter().add(egui::Shape::line(
                        path.iter()
                            .map(|q| *q - vec2(0., k * room.wall_height))
                            .collect(),
                        (2., Color32::from_white_alpha(96)),
                    ));
                }
                ui.painter().add(egui::Shape::line(path, (2., GOLD)));
            }
            if self.tool == Tool::Floor && !room.outline.is_empty() {
                self.floor(ui, v, &r, room, p, start);
            }
            if !room.is_outside {
                self.walls(ui, v, &r, room, p, start);
            }
            if r.secondary_clicked()
                && self.tool == Tool::Floor
                && inside_floor(&room.outline, v.world(p))
                && !room.outline.iter().any(|&a| v.at(a, 0.).distance(p) < 10.)
            {
                self.menu = Some(p);
                self.wall = None;
                self.add_at = None;
                self.is_floor_menu = true;
            }
            if r.clicked() && self.tool != Tool::Object {
                app.choose(None, false);
            }
            self.objects(ui, app, v, &r, p, start);
        }
        if self.tool == Tool::Object
            && !app.selection.is_empty()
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
        self.is_floor_menu = false;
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
    pub fn add_object_menu(&mut self, ui: &mut Ui, at: Option<Vec2>) -> bool {
        let ed = &mut self.editors[self.s.is_study as usize];
        for (label, kind) in [
            ("Box", Kind::Block),
            ("Sphere", Kind::Sphere),
            ("Cylinder", Kind::Cylinder),
            ("2D plane", Kind::Plane),
        ] {
            if ui.button(label).clicked() {
                ed.add(kind, at);
                self.selection = vec![crate::selection::Item::Shape(ed.shapes().len() - 1)];
                ui.close();
                return true;
            }
        }
        ui.separator();
        for (name, _) in crate::models::BUNDLED {
            if ui
                .add_enabled(
                    self.s.figures.len() < self.r.capacity,
                    egui::Button::new(name),
                )
                .clicked()
            {
                let mut f = crate::Mannequin::new(name);
                let point = at.unwrap_or_else(|| {
                    let mut point = Vec2::ZERO;
                    while self
                        .s
                        .figures
                        .iter()
                        .any(|f| f.position.xz().distance(point) < 0.6)
                    {
                        point.x += 0.8;
                    }
                    point
                });
                f.position = glam::vec3(point.x, 0., point.y);
                self.selected = self.s.figures.len();
                self.s.figures.push(f);
                self.selection = vec![crate::selection::Item::Figure(self.selected)];
                self.s.is_figure_visible = true;
                ed.objects.selected = None;
                ui.close();
                return true;
            }
        }
        false
    }
    pub fn building(&self) -> bool {
        self.tab == Tab::Stage && self.builder.is_open
    }
    pub fn build_controls(&mut self, ui: &mut Ui, is_builder: bool) {
        let title = if is_builder {
            "Return to scene"
        } else {
            "Build room"
        };
        let ink = Color32::from_rgb(39, 27, 14);
        let button = ui.add_sized(
            [ui.available_width(), 33.],
            egui::Button::new(egui::RichText::new(title).strong().color(ink)).fill(GOLD),
        );
        let dir = if is_builder { -1. } else { 1. };
        ui.painter().arrow(
            button.rect.center() + vec2(dir * (button.rect.width() * 0.5 - 28.), 0.),
            vec2(dir * 13., 0.),
            (1.6, ink),
        );
        if button.clicked() {
            self.tab = Tab::Stage;
            self.builder.is_open = !is_builder;
            self.builder.menu = None;
            self.windows.reopen();
        }
        if is_builder {
            self.builder
                .toolbar(ui, &mut self.s.room, self.s.floor_size);
        }
    }
}

fn preview_colour([r, g, b]: [f32; 3], alpha: f32) -> Color32 {
    egui::Rgba::from_rgba_unmultiplied(r, g, b, alpha).into()
}
fn inside_floor(points: &[Vec2], p: Vec2) -> bool {
    points.is_empty()
        || points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .fold(false, |inside, (a, b)| {
                inside
                    ^ ((a.y > p.y) != (b.y > p.y)
                        && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y))
            })
}
fn paint_floor(ui: &Ui, v: View, outline: &[Vec2], h: f32, color: Color32) {
    crate::room::floor_tiles(outline, |points| {
        ui.painter().add(egui::Shape::convex_polygon(
            points.map(|p| v.at(p, h)).to_vec(),
            color,
            Stroke::NONE,
        ));
    });
}

#[test]
fn object_drag_keeps_axis_displacement_on_release() {
    use egui::{Event, PointerButton, RawInput};
    for is_snapping in [true, false] {
        let ctx = egui::Context::default();
        let mut room = Room::default();
        room.is_snapping = is_snapping;
        let view = View {
            origin: egui::pos2(200., 200.),
            k: 100.,
        };
        let axis = vec2(0.866, 0.5);
        let from = view.origin + axis * 65.;
        let to = from + axis * 40.;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let mut position = Vec3::ZERO;
        let mut angles = Vec3::ZERO;
        let mut drag = None;
        for event in [
            Event::PointerMoved(from),
            button(from, true),
            Event::PointerMoved(to),
            button(to, false),
        ] {
            let _ = ctx.run_ui(
                RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    let r = ui.interact(
                        ui.max_rect(),
                        ui.id().with("build"),
                        egui::Sense::click_and_drag(),
                    );
                    let p = ui.input(|i| i.pointer.hover_pos()).unwrap();
                    let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    gizmo(
                        ui,
                        view,
                        &r,
                        &room,
                        p,
                        start,
                        &mut drag,
                        position,
                        &mut position,
                        &mut angles,
                    );
                },
            );
        }
        let expected = if is_snapping { room.grid } else { 0.4 };
        assert!(
            position.abs_diff_eq(Vec3::X * expected, 1e-5),
            "{position:?}"
        );
    }
}
