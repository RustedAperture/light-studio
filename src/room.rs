use crate::{
    material::Material,
    scene::METRES_PER_UNIT,
    shapes::{Kind, Shape},
};
use glam::{Vec2, Vec3, vec3};
use serde::{Deserialize, Serialize};

const INCH: f32 = 0.0254 / METRES_PER_UNIT;
pub const THICKNESS: f32 = 0.15 / METRES_PER_UNIT;
const TRIM: f32 = 0.055;
pub const DOOR_PANEL: Vec2 = Vec2::new(32. * INCH, 80. * INCH);
pub fn rotate_object(initial: Vec3, normal: Vec3, degrees: f32) -> Vec3 {
    if degrees == 0. {
        return initial;
    }
    let a = initial * std::f32::consts::PI / 180.;
    let rot = glam::Quat::from_axis_angle(normal, degrees.to_radians())
        * glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
    let (y, x, z) = rot.to_euler(glam::EulerRot::YXZ);
    vec3(x, y, z) * (180. / std::f32::consts::PI)
}

pub const MAX_CORNERS: usize = 128;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub outline: Vec<Vec2>,
    saved_outline: Vec<Vec2>,
    pub walls: Vec<Wall>,
    pub wall_height: f32,
    pub is_outside: bool,
    pub has_ceiling: bool,
    pub grid: f32,
    pub angle: f32,
    pub is_snapping: bool,
}
impl Default for Room {
    fn default() -> Self {
        Self {
            outline: vec![],
            saved_outline: vec![],
            walls: vec![],
            wall_height: 96. * INCH,
            is_outside: false,
            has_ceiling: false,
            grid: 0.5 / METRES_PER_UNIT,
            angle: 15.,
            is_snapping: true,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    #[serde(default = "wall_colours")]
    pub colours: [[f32; 3]; 2],
    pub start: Vec2,
    pub end: Vec2,
    pub openings: Vec<Opening>,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub min: Vec2,
    pub max: Vec2,
    pub is_door: bool,
    #[serde(default = "glass", skip_serializing_if = "is_glass")]
    pub pane: Material,
    #[serde(default)]
    pub is_open: bool,
}
pub const fn glass() -> Material {
    Material {
        roughness: 0.01,
        translucency: 1.,
        scatter_intensity: 0.,
        ..Material::new([1.; 3])
    }
}
fn is_glass(m: &Material) -> bool {
    *m == glass()
}

pub type PaneId = (usize, usize);

fn frame_width(size: Vec2) -> f32 {
    TRIM.min(size.min_element() * 0.12)
}

impl Opening {
    pub fn door_panel_size(&self, wall_size: Vec2) -> Vec2 {
        let size = (self.max - self.min) * wall_size;
        size - Vec2::new(2., 1.) * frame_width(size)
    }
}
fn wall_colours() -> [[f32; 3]; 2] {
    [[0.68; 3]; 2]
}
impl Wall {
    pub fn visible_side(&self, eye: Vec2) -> usize {
        usize::from((self.end - self.start).perp().dot(eye) < 0.)
    }
    pub fn standard_door(&self, height: f32, center: f32) -> Option<Opening> {
        let size = (DOOR_PANEL + Vec2::new(2., 1.) * TRIM)
            / Vec2::new(self.start.distance(self.end), height);
        if size.max_element() > 1. || self.openings.len() >= 32 {
            return None;
        }
        let left = (center / self.start.distance(self.end) - size.x * 0.5).clamp(0., 1. - size.x);
        let min = Vec2::new(left, 0.);
        let door = Opening {
            min,
            max: min + size,
            is_door: true,
            pane: glass(),
            is_open: false,
        };
        self.fits(door, None).then_some(door)
    }

    fn model(&self, o: &Opening, height: f32, out: &mut Vec<Shape>) -> Option<Shape> {
        let axis = self.end - self.start;
        let (w, h) = (
            (o.max.x - o.min.x) * axis.length(),
            (o.max.y - o.min.y) * height,
        );
        let trim = frame_width(Vec2::new(w, h));
        let origin = self.start.lerp(self.end, (o.min.x + o.max.x) * 0.5);
        let tangent = axis.normalize();
        let block = |x: f32, y: f32, z: f32, size, material| {
            let p = origin + tangent * x + tangent.perp() * z;
            let mut shape = Shape::new(Kind::Block, 0);
            shape.center = vec3(p.x, o.min.y * height + y, p.y);
            shape.size = size;
            shape.rotation.y = -axis.to_angle().to_degrees();
            shape.material = material;
            shape
        };
        let frame = Material::new([0.77, 0.73, 0.65]);
        let span = w - 2. * trim;
        for sign in [-1., 1.] {
            out.push(block(
                sign * (w - trim) * 0.5,
                h * 0.5,
                0.,
                vec3(trim, h, 0.105),
                frame,
            ));
        }
        out.push(block(
            0.,
            h - trim * 0.5,
            0.,
            vec3(span, trim, 0.105),
            frame,
        ));
        if !o.is_door {
            out.push(block(0., trim * 0.5, 0., vec3(span, trim, 0.18), frame));
            return Some(block(
                0.,
                h * 0.5,
                0.,
                vec3(span, h - 2. * trim, 0.006),
                o.pane,
            ));
        }
        if !o.is_open {
            let leaf = h - trim;
            out.push(block(
                0.,
                leaf * 0.5,
                0.,
                vec3(span, leaf, 0.042),
                Material::new([0.38, 0.19, 0.085]),
            ));
            let brass = Material {
                reflectivity: 0.8,
                roughness: 0.28,
                ..Material::new([0.85, 0.54, 0.2])
            };
            for sign in [-1., 1.] {
                out.push(block(
                    span * 0.35,
                    leaf * 0.48,
                    sign * 0.041,
                    vec3(0.13_f32.min(span * 0.24), trim * 0.5, 0.04),
                    brass,
                ));
            }
        }
        None
    }

    pub fn fits(&self, o: Opening, skip: Option<usize>) -> bool {
        o.min.cmpge(Vec2::ZERO).all()
            && o.max.cmple(Vec2::ONE).all()
            && (o.max - o.min).min_element() > 0.
            && (!o.is_door || o.min.y == 0.)
            && self.openings.iter().enumerate().all(|(i, b)| {
                Some(i) == skip || o.max.cmple(b.min).any() || o.min.cmpge(b.max).any()
            })
    }
    pub fn parts(&self, height: f32, out: &mut Vec<Shape>, panes: &mut Vec<Shape>) {
        self.panels(height, out);
        for o in &self.openings {
            if let Some(pane) = self.model(o, height, out) {
                panes.push(pane);
            }
        }
    }
    fn panels(&self, height: f32, out: &mut Vec<Shape>) {
        let axis = self.end - self.start;
        let mut cuts = vec![0., 1.];
        for o in &self.openings {
            cuts.extend([o.min.x, o.max.x]);
        }
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        for xs in cuts.windows(2) {
            let mut holes: Vec<_> = self
                .openings
                .iter()
                .filter(|o| o.min.x < xs[1] && o.max.x > xs[0])
                .map(|o| (o.min.y, o.max.y))
                .collect();
            holes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut bottom = 0.;
            for (top, next) in holes.into_iter().chain([(1., 1.)]) {
                if top > bottom {
                    let p = self.start + axis * ((xs[0] + xs[1]) * 0.5);
                    let mut s = Shape::new(Kind::Block, 0);
                    s.center = vec3(p.x, (bottom + top) * height * 0.5, p.y);
                    s.size = vec3(
                        axis.length() * (xs[1] - xs[0]),
                        height * (top - bottom),
                        THICKNESS,
                    );
                    s.rotation.y = -axis.to_angle().to_degrees();
                    s.is_wall = true;
                    s.material = Material::new(self.colours[0]);
                    s.material.under_colour = Some(self.colours[1]);
                    out.push(s);
                }
                bottom = next;
            }
        }
    }
}
pub(crate) fn centroid(points: &[Vec2]) -> Vec2 {
    let mut area = 0.;
    let mut sum = Vec2::ZERO;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let cross = a.perp_dot(b);
        area += cross;
        sum += (a + b) * cross;
    }
    if area.abs() < 1e-6 {
        Vec2::ZERO
    } else {
        sum / (3. * area)
    }
}

pub fn simple(points: &[Vec2]) -> bool {
    let n = points.len();
    if !(3..=MAX_CORNERS).contains(&n)
        || points
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > 100.)
    {
        return false;
    }
    let side = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
    let mut area = 0.;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        let prev = points[(i + n - 1) % n];
        if a.distance(b) < 0.001 || (side(prev, a, b).abs() < 1e-6 && (prev - a).dot(b - a) > 0.) {
            return false;
        }
        area += a.perp_dot(b);
        for j in i + 2..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let c = points[j];
            let d = points[(j + 1) % n];
            if a.min(b).cmple(c.max(d)).all()
                && c.min(d).cmple(a.max(b)).all()
                && side(a, b, c) * side(a, b, d) <= 0.
                && side(c, d, a) * side(c, d, b) <= 0.
            {
                return false;
            }
        }
    }
    area.abs() > 0.001
}
// Between vertex heights, every pair of boundary intersections encloses a trapezoid.
pub fn floor_tiles(outline: &[Vec2], mut visit: impl FnMut([Vec2; 4])) {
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
            visit(points.map(|(x, y)| Vec2::new(x, y)));
        }
    }
}
pub fn floor_corners(size: Vec2) -> [Vec2; 4] {
    let half = size * 0.5;
    [
        -half,
        Vec2::new(half.x, -half.y),
        half,
        Vec2::new(-half.x, half.y),
    ]
}
impl Room {
    pub fn toggle_floor(&mut self, size: Vec2) {
        std::mem::swap(&mut self.outline, &mut self.saved_outline);
        if self.outline.is_empty() && self.saved_outline.is_empty() {
            self.outline = floor_corners(size).to_vec();
        }
    }

    pub fn resize_height(&mut self, height: f32) {
        for wall in &mut self.walls {
            let top = wall.openings.iter().map(|o| o.max.y).fold(0., f32::max);
            let scale = (self.wall_height / height).min(1. / top);
            for o in &mut wall.openings {
                o.min.y *= scale;
                o.max.y = (o.max.y * scale).min(1.);
            }
        }
        self.wall_height = height;
    }

    pub fn valid(&self) -> bool {
        (self.outline.is_empty() || simple(&self.outline))
            && (self.saved_outline.is_empty()
                || (self.outline.is_empty() && simple(&self.saved_outline)))
            && (0.5..=20.).contains(&self.wall_height)
            && (0.05..=2. / METRES_PER_UNIT).contains(&self.grid)
            && (0.0..=90.).contains(&self.angle)
            && self.walls.len() <= 128
            && self.walls.iter().all(|w| {
                w.colours.iter().flatten().all(|x| (0.0..=1.).contains(x))
                    && w.start.abs().max(w.end.abs()).max_element() <= 100.
                    && w.start.distance(w.end) > 0.01
                    && w.openings.len() <= 32
                    && w.openings
                        .iter()
                        .enumerate()
                        .all(|(i, &o)| w.fits(o, Some(i)) && o.pane.is_valid())
            })
    }
    // Coordinates are in wall-local scene units. Stored openings are fractions of the wall.
    pub fn opening_candidate(
        &self,
        index: usize,
        id: Option<usize>,
        a: Vec2,
        corner: Option<Vec2>,
        pointer: Vec2,
        is_door: bool,
    ) -> (Opening, bool) {
        let wall = &self.walls[index];
        let size = Vec2::new(wall.start.distance(wall.end), self.wall_height);
        let b = self.snap(pointer).clamp(Vec2::ZERO, size);
        let old = id.and_then(|j| wall.openings.get(j)).copied();
        let door = old.map_or(is_door, |o| o.is_door);
        let mut o = if let Some(old) = old.filter(|_| corner.is_none()) {
            let wh = old.max - old.min;
            let offset = if old.is_door {
                Vec2::new(wh.x * size.x * 0.5, 0.)
            } else {
                Vec2::ZERO
            };
            let min = ((self.snap(pointer - a + offset) - offset) / size)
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
        (o, valid)
    }

    pub fn snap_angle(&self, degrees: f32) -> f32 {
        if self.is_snapping && self.angle > 0. {
            (degrees / self.angle).round() * self.angle
        } else {
            degrees
        }
    }

    pub fn snap(&self, p: Vec2) -> Vec2 {
        if self.is_snapping {
            (p / self.grid).round() * self.grid
        } else {
            p
        }
    }
    pub fn pick_pane(
        &self,
        geometry: &[Shape],
        (origin, dir): (glam::Vec3, glam::Vec3),
    ) -> Option<PaneId> {
        let first = geometry.len().checked_sub(self.panes().count())?;
        let (index, _) = geometry
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.hit(origin, dir).map(|t| (i, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        self.panes()
            .nth(index.checked_sub(first)?)
            .map(|(id, _)| id)
    }
    pub fn panes(&self) -> impl Iterator<Item = (PaneId, &Opening)> {
        self.walls
            .iter()
            .enumerate()
            .filter(|_| !self.is_outside)
            .flat_map(|(i, w)| {
                w.openings
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| !o.is_door)
                    .map(move |(j, o)| ((i, j), o))
            })
    }
    pub fn geometry<'a>(&self, objects: &'a [Shape]) -> std::borrow::Cow<'a, [Shape]> {
        let is_empty = self.is_outside || self.walls.is_empty();
        if is_empty && objects.iter().all(|s| s.is_visible) {
            return objects.into();
        }
        let mut out: Vec<_> = objects.iter().filter(|s| s.is_visible).cloned().collect();
        if is_empty {
            return out.into();
        }
        let mut panes = vec![];
        for w in &self.walls {
            w.parts(self.wall_height, &mut out, &mut panes);
        }
        // Keep the pane suffix in panes() order for viewport picking.
        out.extend(panes);
        std::borrow::Cow::Owned(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;
    #[test]
    fn concave_outline_and_crossings() {
        let mut p = [Vec2::ZERO, Vec2::X, Vec2::ONE, vec2(0.5, 0.4), Vec2::Y];
        assert!(simple(&p));
        p.swap(1, 2);
        assert!(!simple(&p));
    }
    #[test]
    fn standard_door_keeps_panel_size_at_wall_edges_and_rejects_obstructions() {
        let height = Room::default().wall_height;
        assert!((height * METRES_PER_UNIT - 2.4384).abs() < 1e-6);
        let mut wall = Wall {
            colours: [[0.68; 3]; 2],
            start: Vec2::ZERO,
            end: Vec2::X * 4.,
            openings: vec![],
        };
        for x in [0., 4.] {
            let door = wall.standard_door(height, x).unwrap();
            let mut parts = vec![];
            wall.model(&door, height, &mut parts);
            assert!(parts.iter().any(|part| {
                (part.size.truncate() * METRES_PER_UNIT).abs_diff_eq(vec2(0.8128, 2.032), 1e-6)
            }));
            assert_eq!(door.min.y, 0.);
            wall.openings.push(door);
            assert!(wall.standard_door(height, x).is_none());
        }
        assert!(wall.standard_door(2., 2.).is_none());
    }
    #[test]
    fn opening_height_changes_only_to_fit_a_lower_ceiling() {
        let mut room = Room {
            wall_height: 3.,
            ..Room::default()
        };
        room.walls.push(Wall {
            colours: [[0.68; 3]; 2],
            start: Vec2::ZERO,
            end: Vec2::X,
            openings: vec![Opening {
                min: vec2(0.1, 0.25),
                max: vec2(0.6, 0.75),
                is_door: false,
                pane: glass(),
                is_open: false,
            }],
        });
        for (height, bottom, top) in [(4., 0.75, 2.25), (2.5, 0.75, 2.25), (1.5, 0.5, 1.5)] {
            room.resize_height(height);
            let o = room.walls[0].openings[0];
            assert!(
                (o.min.y * height - bottom).abs() < 1e-5 && (o.max.y * height - top).abs() < 1e-5
            );
            assert!(room.valid());
        }
    }
    #[test]
    fn snapping_preserves_free_placement_when_disabled() {
        let mut room = Room::default();
        let p = vec2(-0.74, 1.76);
        assert!(
            (room.snap(p / METRES_PER_UNIT) * METRES_PER_UNIT).abs_diff_eq(vec2(-0.5, 2.), 1e-6)
        );
        room.grid = 0.5;
        assert_eq!(room.snap(p), vec2(-0.5, 2.));
        room.grid = 0.25;
        assert_eq!(room.snap(p), vec2(-0.75, 1.75));
        room.is_snapping = false;
        assert_eq!(room.snap(p), p);
    }
    #[test]
    fn door_and_window_cut_real_holes() {
        let mut w = Wall {
            colours: [[0.68; 3]; 2],
            start: Vec2::ZERO,
            end: vec2(4., 0.),
            openings: vec![],
        };
        let door = Opening {
            min: vec2(0.1, 0.),
            max: vec2(0.4, 0.8),
            is_door: true,
            pane: glass(),
            is_open: false,
        };
        w.openings.push(door);
        assert!(!w.fits(door, None));
        let window = Opening {
            min: vec2(0.5, 0.4),
            max: vec2(0.9, 0.7),
            is_door: false,
            pane: glass(),
            is_open: false,
        };
        assert!(w.fits(window, None));
        w.openings.push(window);
        let mut panels = vec![];
        w.panels(3., &mut panels);
        let blocked = |x, y| {
            panels
                .iter()
                .any(|p| p.hit(vec3(x, y, 1.), -glam::Vec3::Z).is_some())
        };
        for panel in &panels {
            assert_eq!(panel.kind, Kind::Block);
            assert!((panel.size.z * METRES_PER_UNIT - 0.15).abs() < 1e-6);
            assert_eq!(panel.center.z, 0.);
        }
        let mut fittings = vec![];
        let pane = w.model(&window, 3., &mut fittings).unwrap();
        assert_eq!(pane.center.z, 0.);
        assert!(fittings.iter().all(|frame| frame.center.z == 0.));
        w.model(&door, 3., &mut fittings);
        let leaf = fittings
            .iter()
            .find(|part| part.size.y > 2. && part.size.x > 0.5)
            .unwrap();
        assert_eq!(leaf.center.z, 0.);
        assert!(!blocked(1., 1.) && !blocked(3., 1.5));
        assert!(blocked(3., 0.5) && blocked(1., 2.8));
    }
    #[test]
    fn pane_picking_respects_rotated_frames_and_nearer_objects() {
        let mut room = Room::default();
        let mut wall = Wall {
            colours: [[0.68; 3]; 2],
            start: Vec2::ZERO,
            end: vec2(0., 4.),
            openings: vec![],
        };
        for (x, roughness) in [(0., 0.01), (0.5, 0.7)] {
            wall.openings.push(Opening {
                min: vec2(x, 0.2),
                max: vec2(x + 0.5, 0.8),
                is_door: false,
                is_open: false,
                pane: Material {
                    roughness,
                    ..glass()
                },
            });
        }
        room.walls.push(wall);
        let mut block = Shape::new(Kind::Block, 0);
        block.center = vec3(1., 1.5, 1.);
        let objects = [block];
        let shapes = room.geometry(&objects);
        for (z, id) in [
            (0.01, None),
            (1., None),
            (1.5, Some((0, 0))),
            (3., Some((0, 1))),
        ] {
            assert_eq!(
                room.pick_pane(&shapes, (vec3(2., 1.5, z), -glam::Vec3::X)),
                id
            );
        }
        assert_eq!(shapes.last().unwrap().material.roughness, 0.7);
    }
    #[test]
    fn door_opens_inside_its_frame() {
        let mut room = Room::default();
        let door: Opening =
            serde_json::from_str(r#"{"min":[0,0],"max":[1,0.8],"is_door":true}"#).unwrap();
        room.walls.push(Wall {
            colours: [[0.68; 3]; 2],
            start: Vec2::ZERO,
            end: Vec2::X,
            openings: vec![door],
        });
        for is_open in [false, true] {
            room.walls[0].openings[0].is_open = is_open;
            let shapes = room.geometry(&[]);
            let blocked = |x| {
                shapes
                    .iter()
                    .any(|s| s.hit(vec3(x, 1., 1.), -glam::Vec3::Z).is_some())
            };
            assert_eq!(blocked(0.5), !is_open);
            assert!(blocked(0.02));
        }
    }
}

#[test]
fn render_geometry_keeps_visible_objects_and_distinct_wall_faces() {
    let mut room = Room::default();
    let colours = [[0.25, 0.5, 0.75], [0.8, 0.4, 0.2]];
    room.walls.push(Wall {
        start: Vec2::ZERO,
        end: Vec2::X,
        colours,
        openings: vec![],
    });
    let mut objects = crate::shapes::STUDY;
    objects[0].is_visible = false;
    let geometry = room.geometry(&objects);
    assert_eq!(geometry.len(), 2);
    assert_eq!(geometry[0].center, objects[1].center);
    let wall = geometry[1].record();
    assert!(wall[4][3] < 0.);
    assert!((wall[1][2] * METRES_PER_UNIT - 0.075).abs() < 1e-6);
    assert_eq!(&wall[2][..3], &colours[0]);
    assert_eq!(&wall[5][..3], &colours[1]);
}
