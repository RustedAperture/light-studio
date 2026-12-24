use super::*;
use emath::{Pos2, Rect, vec2};
use glam::{Vec2, Vec3, Vec3Swizzles};
use gpui::MouseButton;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Idle,
    Floor,
    Wall,
    #[default]
    Object,
}
#[derive(Default)]
pub struct Building {
    pub detail: Option<wall::Detail>,
    pub tool: Tool,
    pub draft: Option<Vec<Vec2>>,
    pub cursor: Option<Vec2>,
    pub corner: Option<usize>,
    pub wall: Option<usize>,
    pub start: Option<Vec2>,
    pub paint: Option<Paint>,
    pub placement: Option<Vec2>,
    pub object_menu: Option<Pos2>,
}
#[derive(Clone, Copy)]
pub enum Paint {
    Floor,
    Wall(usize, usize),
}
pub enum Handle {
    Place,
    Corner(usize, Vec2),
    Insert(usize),
    Wall {
        index: usize,
        end: usize,
        a: Vec2,
        b: Vec2,
    },
}
fn drag_position(origin: Pos2, p: Pos2) -> Pos2 {
    if origin.distance(p) < 4. { origin } else { p }
}
fn ground(scene: &Scene, view: Rect, p: Pos2) -> Vec2 {
    let (o, d) = scene.camera.ray(view, p);
    (o - d * (o.y / d.y)).xz()
}
fn world(scene: &Scene, view: Rect, p: Pos2) -> Vec2 {
    scene
        .room
        .snap(ground(scene, view, p))
        .clamp(Vec2::splat(-100.), Vec2::splat(100.))
}
fn project(camera: camera::Camera, view: Rect, p: Vec2, y: f32) -> Pos2 {
    camera
        .project(view, Vec3::new(p.x, y, p.y))
        .map(|v| v.0)
        .unwrap_or(Pos2::ZERO)
}
pub(super) fn line(a: Pos2, b: Pos2, color: u32, dashed: bool) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            let mut path = gpui::PathBuilder::stroke(px(1.6));
            let n = if dashed {
                (a.distance(b) / 10.).ceil().clamp(1., 512.) as usize
            } else {
                1
            };
            let point = |t| {
                let p = a.lerp(b, t);
                gpui::point(px(p.x), px(p.y))
            };
            for i in 0..n {
                path.move_to(point(i as f32 / n as f32));
                path.line_to(point(
                    (i as f32 + if dashed { 0.58 } else { 1. }) / n as f32,
                ));
            }
            if let Ok(path) = path.build() {
                w.paint_path(path, rgba(color));
            }
        },
    )
    .absolute()
    .size_full()
}
fn marker(p: Pos2, active: bool) -> Div {
    div()
        .absolute()
        .left(px(p.x - 6.))
        .top(px(p.y - 6.))
        .size(px(12.))
        .rounded_full()
        .bg(rgb(if active { 0xffffff } else { accent() }))
        .border_1()
        .border_color(rgb(0x212124))
}
fn label(p: Pos2, text: String) -> Div {
    let width = if text == "+" { 18. } else { 64. };
    div()
        .absolute()
        .left(px(p.x - width / 2.))
        .top(px(p.y - 10.))
        .w(px(width))
        .text_center()
        .rounded(px(4.))
        .text_size(px(12.))
        .bg(rgba(0x212124ec))
        .text_color(rgb(accent()))
        .child(text)
}
fn hit_wall(scene: &Scene, view: Rect, p: Pos2) -> Option<(usize, f32)> {
    if scene.room.is_outside {
        return None;
    }
    let (o, d) = scene.camera.ray(view, p);
    let mut best = None;
    let mut nearest = f32::INFINITY;
    for (i, wall) in scene.room.walls.iter().enumerate() {
        let (mut parts, mut panes) = (Vec::new(), Vec::new());
        wall.parts(scene.room.wall_height, &mut parts, &mut panes);
        for part in parts.iter().chain(&panes) {
            if let Some(t) = part.hit(o, d)
                && t < nearest
            {
                best = Some((i, t));
                nearest = t;
            }
        }
    }
    best
}
fn on_floor(points: &[Vec2], p: Vec2) -> bool {
    if points.is_empty() {
        return true;
    }
    let mut is_inside = false;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let edge = b - a;
        let q = a + edge * ((p - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
        if p.distance_squared(q) < 1e-8 {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * edge.x / edge.y {
            is_inside = !is_inside;
        }
    }
    is_inside
}
impl Building {
    fn begin_wall(&mut self, scene: &Scene, view: Rect, p: Pos2) -> Option<Handle> {
        let at = world(scene, view, p);
        if self.start.is_none() {
            if let Some(handle) = self.wall_handle(scene, view, p) {
                self.cursor = None;
                return Some(handle);
            }
            if !on_floor(&scene.room.outline, at) {
                return None;
            }
            self.wall = None;
            self.start = Some(at);
        }
        self.cursor = Some(at);
        Some(Handle::Place)
    }
    fn finish_wall(&mut self, end: Vec2, count: usize) -> Option<room::Wall> {
        let start = self.start?;
        if start.distance(end) <= 0.01 || count >= 128 {
            return None;
        }
        self.start = None;
        self.wall = Some(count);
        self.cursor = None;
        Some(room::Wall {
            start,
            end,
            openings: vec![],
            colours: [[0.68; 3]; 2],
        })
    }
    fn wall_handle(&mut self, scene: &Scene, view: Rect, p: Pos2) -> Option<Handle> {
        let walls = &scene.room.walls;
        let handle = self.wall.and_then(|i| {
            let w = walls.get(i)?;
            [w.start, w.end, (w.start + w.end) * 0.5]
                .into_iter()
                .position(|q| project(scene.camera, view, q, 0.).distance(p) < 11.)
                .map(|end| (i, end))
        });
        let (index, end) = handle.or_else(|| hit_wall(scene, view, p).map(|(i, _)| (i, 2)))?;
        let w = &walls[index];
        self.wall = Some(index);
        Some(Handle::Wall {
            index,
            end,
            a: w.start,
            b: w.end,
        })
    }

    pub fn is_idle(&self) -> bool {
        self.tool == Tool::Idle && self.wall.is_none() && self.detail.is_none()
    }
    pub fn idle() -> Self {
        Self {
            tool: Tool::Idle,
            ..Default::default()
        }
    }
}
impl Studio {
    pub fn building_cursor(
        &mut self,
        e: &gpui::MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = &self.desk.build;
        if self.app.tab != Tab::Builder
            || (b.tool != Tool::Wall && b.draft.is_none())
            || !matches!(self.drag, None | Some(Drag::Build(_, Handle::Place)))
        {
            return;
        }
        let p = world(&self.app.s, input::rect(w), input::position(e.position));
        if self.desk.build.cursor != Some(p) {
            self.desk.build.cursor = Some(p);
            cx.notify();
        }
    }
    pub fn close_outline(&mut self, cx: &mut Context<Self>) {
        let Some(points) = self.desk.build.draft.as_ref() else {
            return;
        };
        if !room::simple(points) {
            self.notice = Some(Notice::Error(
                "Use at least three corners and keep edges from crossing.".into(),
            ));
            cx.notify();
            return;
        }
        let points = self.desk.build.draft.take().unwrap();
        self.desk.build.corner = None;
        self.notice = Some(Notice::Dismiss);
        self.edit(cx, |a| {
            if a.s.room.outline.is_empty() {
                a.s.room.toggle_floor(a.s.floor_size);
            }
            a.s.room.outline = points;
        });
    }
    pub fn delete_part(&mut self, cx: &mut Context<Self>) {
        let b = &mut self.desk.build;
        if let Some(i) = b.corner.take() {
            if let Some(points) = &mut b.draft {
                if i < points.len() {
                    points.remove(i);
                }
                cx.notify();
            } else {
                let mut points = self.app.s.room.outline.clone();
                if i < points.len() {
                    points.remove(i);
                }
                if room::simple(&points) {
                    self.edit(cx, |a| a.s.room.outline = points);
                }
            }
        } else if let Some(i) = b.wall.take()
            && i < self.app.s.room.walls.len()
        {
            b.paint = None;
            self.edit(cx, |a| {
                a.s.room.walls.remove(i);
            });
        }
    }
    pub fn build_press(
        &mut self,
        e: &gpui::MouseDownEvent,
        view: Rect,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = input::position(e.position);
        let scene = &self.app.s;
        let at = world(scene, view, p);
        let project = |q| project(scene.camera, view, q, 0.);
        let b = &mut self.desk.build;
        b.paint = None;
        b.placement = None;
        b.object_menu = None;
        if b.tool == Tool::Floor {
            let points = &scene.room.outline;
            let hit = b
                .draft
                .as_ref()
                .unwrap_or(points)
                .iter()
                .position(|q| project(*q).distance(p) < 10.);
            if e.button == MouseButton::Right && hit.is_some() {
                b.corner = hit;
                self.delete_part(cx);
                return true;
            }
            if e.button == MouseButton::Left && b.draft.is_some() {
                self.drag = Some(Drag::Build(p, Handle::Place));
                return true;
            }
            if e.button == MouseButton::Left {
                if let Some(i) = hit {
                    b.corner = hit;
                    self.drag = Some(Drag::Build(p, Handle::Corner(i, points[i])));
                    cx.notify();
                    return true;
                }
                if points.len() < room::MAX_CORNERS
                    && let Some(i) = (0..points.len()).find(|&i| {
                        project((points[i] + points[(i + 1) % points.len()]) * 0.5).distance(p)
                            < 11.
                    })
                {
                    self.drag = Some(Drag::Build(p, Handle::Insert(i + 1)));
                    return true;
                }
            }
        }
        if e.button == MouseButton::Right {
            let wall = hit_wall(scene, view, p);
            if matches!(b.tool, Tool::Object | Tool::Idle)
                && let Some(item) =
                    self.app
                        .pick_object_before(view, p, wall.map_or(f32::INFINITY, |(_, t)| t))
            {
                self.open_object_menu(item, p, cx);
                return true;
            }
            b.wall = wall.map(|(i, _)| i);
            if let Some(i) = b.wall {
                let scene = &self.app.s;
                let side = scene.room.walls[i].visible_side(-scene.camera.forward().xz());
                b.paint = Some(Paint::Wall(i, side));
            } else {
                let scene = &self.app.s;
                let (o, d) = scene.camera.ray(view, p);
                if on_floor(&scene.room.outline, (o - d * (o.y / d.y)).xz()) {
                    b.paint = Some(Paint::Floor);
                }
                if matches!(b.tool, Tool::Object | Tool::Idle) {
                    b.placement = Some(at);
                }
            }
            cx.notify();
            return true;
        }
        if b.tool != Tool::Wall {
            return false;
        }
        let Some(handle) = b.begin_wall(scene, view, p) else {
            return false;
        };
        self.drag = Some(Drag::Build(p, handle));
        cx.notify();
        true
    }

    pub fn build_pointer(&mut self, view: Rect, p: Pos2, is_release: bool, cx: &mut Context<Self>) {
        let Some(Drag::Build(origin, handle)) = &mut self.drag else {
            return;
        };
        let p = drag_position(*origin, p);
        if matches!(handle, Handle::Place) {
            if is_release {
                self.drag = None;
                self.build_click(view, p, cx);
                cx.notify();
            }
        } else if handle.change(&mut self.app, view, *origin, p) {
            self.submit(true);
            cx.notify();
        }
    }
    fn build_click(&mut self, view: Rect, p: Pos2, cx: &mut Context<Self>) {
        let scene = &self.app.s;
        let at = world(scene, view, p);
        let b = &mut self.desk.build;
        if let Some(points) = &mut b.draft {
            let hit = points
                .iter()
                .position(|q| project(scene.camera, view, *q, 0.).distance(p) < 10.);
            if points.len() >= 3 && (hit == Some(0) || points[0] == at) {
                self.close_outline(cx);
            } else if hit.is_none() && !points.contains(&at) && points.len() < room::MAX_CORNERS {
                points.push(at);
            }

            return;
        }
        if let Some(wall) = b.finish_wall(at, scene.room.walls.len()) {
            self.edit(cx, |a| a.s.room.walls.push(wall));
        }
    }
    pub fn build_bar(&self, mut root: Div, view: Rect, cx: &mut Context<Self>) -> Div {
        let b = &self.desk.build;
        let scene = &self.app.s;
        let r = &scene.room;
        let camera = scene.camera;
        let at = |q| project(camera, view, q, 0.);
        if r.has_ceiling && !r.is_outside && !r.outline.is_empty() {
            let points: Vec<_> = r
                .outline
                .iter()
                .map(|&p| project(camera, view, p, r.wall_height))
                .collect();
            root = root.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, w, _| {
                        let mut face = gpui::PathBuilder::fill();
                        let mut border = gpui::PathBuilder::stroke(px(1.));
                        for (i, p) in points.iter().enumerate() {
                            let pt = gpui::point(px(p.x), px(p.y));
                            for path in [&mut face, &mut border] {
                                if i == 0 {
                                    path.move_to(pt)
                                } else {
                                    path.line_to(pt)
                                }
                            }
                        }
                        face.close();
                        border.close();
                        if let Ok(path) = face.build() {
                            w.paint_path(path, rgba(0xd8e7fb23));
                        }
                        if let Ok(path) = border.build() {
                            w.paint_path(path, rgba(0xd8e7fb88));
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        if b.tool == Tool::Floor {
            let pts = b.draft.as_ref().unwrap_or(&r.outline);
            for (i, &q) in pts.iter().enumerate() {
                let p = at(q);
                if i + 1 < pts.len() || b.draft.is_none() {
                    let next = pts[(i + 1) % pts.len()];
                    let mid = p.lerp(at(next), 0.5);
                    root = root
                        .child(line(p, at(next), accent() << 8 | 0xff, false))
                        .child(label(
                            mid - vec2(0., 18.),
                            format!("{:.2} m", q.distance(next) * M),
                        ));
                    if b.draft.is_none() {
                        root = root.child(label(mid, "+".into()));
                    }
                }
                root = root.child(marker(p, b.corner == Some(i)));
            }
            if b.draft.is_some()
                && let Some(cursor) = b.cursor
            {
                let node = at(cursor);
                if let Some(pts) = &b.draft
                    && let Some(&last) = pts.last()
                {
                    root = root
                        .child(line(at(last), node, accent() << 8 | 0xff, true))
                        .child(label(
                            at(last).lerp(node, 0.5) - vec2(0., 16.),
                            format!("{:.2} m", last.distance(cursor) * M),
                        ));
                    if pts.len() > 1 && cursor != pts[0] && cursor != last {
                        let first = at(pts[0]);
                        root = root.child(line(node, first, 0xffffffaa, true)).child(label(
                            node.lerp(first, 0.5) - vec2(0., 16.),
                            format!("{:.2} m", pts[0].distance(cursor) * M),
                        ));
                    }
                }
                root = root.child(marker(node, true));
            }
        }
        if b.tool == Tool::Wall {
            if let Some(i) = b.wall
                && let Some(wall) = r.walls.get(i)
            {
                let (a, z) = (at(wall.start), at(wall.end));
                root = root
                    .child(line(a, z, accent() << 8 | 0xff, false))
                    .child(marker(a, false))
                    .child(marker(z, false))
                    .child(marker(a.lerp(z, 0.5), true))
                    .child(label(
                        a.lerp(z, 0.5) - vec2(0., 20.),
                        format!("{:.2} m", wall.start.distance(wall.end) * M),
                    ));
            }
            if let Some(p) = b.cursor {
                root = root.child(marker(at(p), true));
                if let Some(q) = b.start {
                    root = root
                        .child(line(at(q), at(p), accent() << 8 | 0xff, true))
                        .child(label(
                            at(q).lerp(at(p), 0.5),
                            format!("{:.2} m", q.distance(p) * M),
                        ));
                }
            }
        }
        let choices: &[(Tool, &str)] = if r.is_outside {
            &[(Tool::Floor, "Floor"), (Tool::Object, "Object")]
        } else {
            &[
                (Tool::Floor, "Floor"),
                (Tool::Wall, "Wall"),
                (Tool::Object, "Object"),
            ]
        };
        let width = 68. * choices.len() as f32 + 12.;
        let labels = choices
            .iter()
            .map(|&(tool, name)| (name, tool == b.tool))
            .collect::<Vec<_>>();
        let bar = controls::segments("builder-tools", labels, cx, move |s, i, cx| {
            let tool = choices[i].0;
            if tool == s.desk.build.tool {
                return;
            }
            s.desk.build = Building {
                tool,
                ..Default::default()
            };
            if tool != Tool::Object {
                s.app.choose(None, false);
            }
            cx.notify();
        });
        root.child(
            panel()
                .bottom(px(13.))
                .p(px(5.))
                .w(px(width))
                .left(px(view.center().x - width / 2.))
                .child(bar),
        )
    }
    pub fn building_controls(
        &mut self,
        mut body: Div,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let b = &self.desk.build;
        if b.tool == Tool::Floor {
            if b.draft.is_some() {
                body = body
                    .child(
                        action("Close outline")
                            .on_click(cx.listener(|s, _, _, cx| s.close_outline(cx))),
                    )
                    .child(action("Cancel").on_click(cx.listener(|s, _, _, cx| {
                        s.desk.build.draft = None;
                        s.desk.build.corner = None;
                        cx.notify();
                    })));
            } else {
                body = body.child(action("New outline").on_click(cx.listener(|s, _, _, cx| {
                    s.desk.build.draft = Some(vec![]);
                    s.desk.build.corner = None;
                    cx.notify();
                })));
                if b.corner.is_some() {
                    body = body.child(
                        action("Delete corner")
                            .on_click(cx.listener(|s, _, _, cx| s.delete_part(cx))),
                    );
                }
            }
        }
        if let Some(paint) = b.paint {
            let (label, colour) = match paint {
                Paint::Wall(i, side) => ("Wall colour", self.app.s.room.walls[i].colours[side]),
                Paint::Floor => ("Floor colour", self.app.s.floor.color),
            };
            let palette = [
                [0.68; 3],
                [0.3; 3],
                [0.075; 3],
                [0.61, 0.32, 0.23],
                [0.57, 0.46, 0.31],
                [0.27, 0.45, 0.36],
                [0.21, 0.32, 0.51],
            ]
            .into_iter()
            .map(|c| swatch(c).into())
            .collect();
            body = body.child(heading(label)).child(
                self.colour_select(controls::ColourTarget::Paint, colour, label, w, cx)
                    .featured_colors(palette),
            );
        }
        if let Some(index) = self.desk.build.wall {
            body = body.child(self.wall_selector(index, cx));
            if self.desk.build.tool == Tool::Wall {
                body = body.child(action("Done").on_click(cx.listener(|s, _, _, cx| {
                    s.desk.build.wall = None;
                    s.desk.build.paint = None;
                    s.desk.build.start = None;
                    cx.notify();
                })));
            }
        }
        body
    }
}
impl Handle {
    fn change(&mut self, app: &mut App, view: Rect, origin: Pos2, p: Pos2) -> bool {
        let scene = &app.s;
        let room = &scene.room;
        let delta = ground(scene, view, p) - ground(scene, view, origin);
        match *self {
            Self::Place => false,
            Self::Corner(i, _) | Self::Insert(i) => {
                let anchor = match *self {
                    Self::Corner(_, initial) => initial,
                    _ => ground(scene, view, origin),
                };
                let q = if origin == p {
                    anchor
                } else {
                    room.snap(anchor + delta)
                        .clamp(Vec2::splat(-100.), Vec2::splat(100.))
                };
                let mut points = room.outline.clone();
                if matches!(self, Self::Insert(_)) {
                    if origin == p || i > points.len() {
                        return false;
                    }
                    points.insert(i, q);
                } else if i < points.len() && points[i] != q {
                    points[i] = q;
                } else {
                    return false;
                }
                if !room::simple(&points) {
                    return false;
                }
                app.begin_edit();
                app.s.room.outline = points;
                *self = Self::Corner(i, anchor);
                true
            }
            Self::Wall { index, end, a, b } => {
                let shift = room.snap(delta);
                let (from, to) = match end {
                    0 if origin != p => (room.snap(a + delta), b),
                    1 if origin != p => (a, room.snap(b + delta)),
                    _ => (a + shift, b + shift),
                };
                let Some(wall) = room.walls.get(index) else {
                    return false;
                };
                if (wall.start, wall.end) == (from, to)
                    || from.distance(to) <= 0.01
                    || from.abs().max(to.abs()).max_element() > 100.
                {
                    return false;
                }
                app.begin_edit();
                let wall = &mut app.s.room.walls[index];
                wall.start = from;
                wall.end = to;
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_and_two_click_wall_placement_survive_jitter_and_keep_the_tool_ready() {
        let mut scene = Scene::new_studio();
        scene.camera = scene_panel::builder_camera(&scene);
        let view = Rect::from_min_size(Pos2::ZERO, vec2(960., 540.));
        let grid = scene.room.grid;
        let at = |p| project(scene.camera, view, p, 0.);
        for two_clicks in [false, true] {
            let mut b = Building {
                tool: Tool::Wall,
                ..Default::default()
            };
            let start = at(-Vec2::X * grid);
            let end = at(Vec2::X * grid);
            assert!(matches!(
                b.begin_wall(&scene, view, start),
                Some(Handle::Place)
            ));
            if two_clicks {
                let p = drag_position(start, start + vec2(3., 0.));
                assert_eq!(p, start);
                assert!(b.finish_wall(world(&scene, view, p), 0).is_none());
                assert!(matches!(
                    b.begin_wall(&scene, view, end),
                    Some(Handle::Place)
                ));
            }
            let wall = b.finish_wall(world(&scene, view, end), 0).unwrap();
            assert_eq!((wall.start, wall.end), (-Vec2::X * grid, Vec2::X * grid));
            scene.room.walls.push(wall);
            let next = at(Vec2::Y * grid * 2.);
            assert!(matches!(
                b.begin_wall(&scene, view, next),
                Some(Handle::Place)
            ));
            assert_eq!(b.start, Some(Vec2::Y * grid * 2.));
            scene.room.walls.clear();
        }
    }

    #[test]
    fn face_drag_preserves_length_skips_identical_frames_and_undoes_once() {
        let mut app = App::new().unwrap();
        app.s.camera = scene_panel::builder_camera(&app.s);
        let view = Rect::from_min_size(Pos2::ZERO, vec2(960., 540.));
        let grid = app.s.room.grid;
        let wall = room::Wall {
            start: -Vec2::X,
            end: Vec2::X,
            openings: vec![],
            colours: [[0.68; 3]; 2],
        };
        app.s.room.walls.push(wall.clone());
        let origin = project(app.s.camera, view, Vec2::ZERO, 1.);
        let mut b = Building {
            tool: Tool::Wall,
            ..Default::default()
        };
        let mut handle = b.begin_wall(&app.s, view, origin).unwrap();
        let target = project(app.s.camera, view, Vec2::Y * grid, 1.);
        assert!(handle.change(&mut app, view, origin, target));
        assert!(!handle.change(&mut app, view, origin, target + vec2(1., 0.)));
        let moved = &app.s.room.walls[0];
        assert_eq!(moved.start, wall.start + Vec2::Y * grid);
        assert_eq!(moved.end, wall.end + Vec2::Y * grid);
        app.finish_edit();
        app.undo();
        assert!(app.s.room.walls[0] == wall);
    }
    #[test]
    fn object_menu_picks_only_objects_in_front_of_the_wall() {
        let mut app = App::new().unwrap();
        app.s.is_study = true;
        app.editors[1] = Editor::study();
        app.s.is_figure_visible = false;
        let view = Rect::from_min_size(Pos2::ZERO, vec2(760., 520.));
        let center = app.editor().shapes()[0].center;
        app.s.camera.yaw = 0.;
        app.s.camera.pitch = 0.;
        app.s.camera.position = center + Vec3::Z * 5.;
        let p = view.center();
        for (offset, expected) in [(1., Some(Item::Shape(0))), (-1., None)] {
            let wall = (center - Vec3::Z * offset).xz();
            app.s.room.walls = vec![room::Wall {
                start: wall - Vec2::X,
                end: wall + Vec2::X,
                openings: vec![],
                colours: [[0.68; 3]; 2],
            }];
            let (_, t) = hit_wall(&app.s, view, p).unwrap();
            assert_eq!(
                app.pick_object_before(view, p, t),
                expected,
                "wall offset {offset}"
            );
        }
    }
    #[test]
    fn new_floor_corners_and_wall_starts_share_the_build_grid() {
        let scene = Scene::new_studio();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(960., 540.));
        let scene = Scene {
            camera: scene_panel::builder_camera(&scene),
            ..scene
        };
        for &corner in &scene.room.outline {
            let hit = world(&scene, view, project(scene.camera, view, corner, 0.));
            assert!(corner.distance(hit) < 1e-5);
            assert!(on_floor(&scene.room.outline, hit));
            assert!(!on_floor(&scene.room.outline, hit * 1.5));
        }
    }
    #[test]
    fn floor_drag_snaps_in_world_space_and_keeps_the_ceiling_in_the_project() {
        let mut app = App::new().unwrap();
        app.tab = Tab::Builder;
        app.s.room.has_ceiling = true;
        app.s.room.grid = 0.5;
        app.s.room.is_snapping = true;
        app.s.room.outline = vec![
            Vec2::splat(-2.),
            Vec2::new(2., -2.),
            Vec2::splat(2.),
            Vec2::new(-2., 2.),
        ];
        app.s.camera = scene_panel::builder_camera(&app.s);
        let view = Rect::from_min_size(Pos2::ZERO, vec2(960., 540.));
        let point = |q| project(app.s.camera, view, q, 0.);
        let inserted = point(Vec2::new(0.16, -2.45));
        let crossing = point(Vec2::new(0., 3.));
        let mut handle = Handle::Insert(1);
        app.begin_edit();
        handle.change(&mut app, view, Pos2::ZERO, inserted);
        handle.change(&mut app, view, Pos2::ZERO, crossing);
        app.finish_edit();
        assert_eq!(app.s.room.outline[1], Vec2::new(0., -2.5));
        assert_eq!(app.s.room.outline.len(), 5);
        let preview = app.frame([640, 360], false, 1).scene;
        assert!(preview.is_builder_view && !preview.room.has_ceiling);
        assert!(Project::capture(&app).scene.room.has_ceiling);
        app.undo();
        assert_eq!(app.s.room.outline.len(), 4);
        app.tab = Tab::Scene;
        let scene = app.frame([640, 360], false, 2).scene;
        assert!(!scene.is_builder_view && scene.room.has_ceiling);
    }
}
