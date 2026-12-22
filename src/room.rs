use crate::{
    material::Material,
    shapes::{Kind, Shape},
};
use glam::{Vec2, vec3};
use serde::{Deserialize, Serialize};

pub const MAX_CORNERS: usize = 128;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub outline: Vec<Vec2>,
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
            walls: vec![],
            wall_height: 3.,
            is_outside: false,
            has_ceiling: false,
            grid: 0.5,
            angle: 15.,
            is_snapping: true,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub start: Vec2,
    pub end: Vec2,
    pub openings: Vec<Opening>,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub min: Vec2,
    pub max: Vec2,
    pub is_door: bool,
}
impl Wall {
    pub fn fits(&self, o: Opening, skip: Option<usize>) -> bool {
        o.min.cmpge(Vec2::ZERO).all()
            && o.max.cmple(Vec2::ONE).all()
            && (o.max - o.min).min_element() > 0.
            && (!o.is_door || o.min.y == 0.)
            && self.openings.iter().enumerate().all(|(i, b)| {
                Some(i) == skip || o.max.cmple(b.min).any() || o.min.cmpge(b.max).any()
            })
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
                    let mut s = Shape::new(Kind::Plane, 0);
                    s.center = vec3(p.x, (bottom + top) * height * 0.5, p.y);
                    s.size = vec3(axis.length() * (xs[1] - xs[0]), height * (top - bottom), 0.);
                    s.rotation.y = -axis.to_angle().to_degrees();
                    s.material = Material::new([0.68; 3]);
                    out.push(s);
                }
                bottom = next;
            }
        }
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
impl Room {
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
            && (0.5..=20.).contains(&self.wall_height)
            && (0.05..=2.).contains(&self.grid)
            && (0.0..=90.).contains(&self.angle)
            && self.walls.len() <= 128
            && self.walls.iter().all(|w| {
                w.start.abs().max(w.end.abs()).max_element() <= 100.
                    && w.start.distance(w.end) > 0.01
                    && w.openings.len() <= 32
                    && w.openings
                        .iter()
                        .enumerate()
                        .all(|(i, &o)| w.fits(o, Some(i)))
            })
    }
    pub fn snap(&self, p: Vec2) -> Vec2 {
        if self.is_snapping {
            (p / self.grid).round() * self.grid
        } else {
            p
        }
    }
    pub fn geometry<'a>(&self, objects: &'a [Shape]) -> std::borrow::Cow<'a, [Shape]> {
        if self.is_outside || self.walls.is_empty() {
            return objects.into();
        }
        let mut out = objects.to_vec();
        for w in &self.walls {
            w.panels(self.wall_height, &mut out);
        }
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
    fn opening_height_changes_only_to_fit_a_lower_ceiling() {
        let mut room = Room::default();
        room.walls.push(Wall {
            start: Vec2::ZERO,
            end: Vec2::X,
            openings: vec![Opening {
                min: vec2(0.1, 0.25),
                max: vec2(0.6, 0.75),
                is_door: false,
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
        assert_eq!(room.snap(p), vec2(-0.5, 2.));
        room.grid = 0.25;
        assert_eq!(room.snap(p), vec2(-0.75, 1.75));
        room.is_snapping = false;
        assert_eq!(room.snap(p), p);
    }
    #[test]
    fn door_and_window_cut_real_holes() {
        let mut w = Wall {
            start: Vec2::ZERO,
            end: vec2(4., 0.),
            openings: vec![],
        };
        let door = Opening {
            min: vec2(0.1, 0.),
            max: vec2(0.4, 0.8),
            is_door: true,
        };
        w.openings.push(door);
        assert!(!w.fits(door, None));
        let window = Opening {
            min: vec2(0.5, 0.4),
            max: vec2(0.9, 0.7),
            is_door: false,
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
        assert!(!blocked(1., 1.) && !blocked(3., 1.5));
        assert!(blocked(3., 0.5) && blocked(1., 2.8));
    }
}
