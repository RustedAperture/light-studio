use super::*;
use emath::{Pos2, Rect, Vec2};
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Constraint {
    Axis(usize),
    Plane(usize),
    View,
}

pub struct Movement {
    pub constraint: Constraint,
    pivot: Vec3,
    start: Pos2,
    cursor: Pos2,
    last: Pos2,
    is_plane_shift: bool,
}

impl Movement {
    pub fn new(mut constraint: Constraint, pivot: Vec3, p: Pos2, is_shift: bool) -> Self {
        if is_shift && let Constraint::Axis(i) = constraint {
            constraint = Constraint::Plane(i);
        }
        Self {
            constraint,
            pivot,
            start: p,
            cursor: p,
            last: p,
            is_plane_shift: is_shift,
        }
    }

    pub fn lock(&mut self, key: &str, is_shift: bool) -> bool {
        let Some(i) = handles::AXES
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case(key))
        else {
            return false;
        };
        let next = if is_shift {
            Constraint::Plane(i)
        } else {
            Constraint::Axis(i)
        };
        self.constraint = if self.constraint == next {
            Constraint::View
        } else {
            next
        };
        self.is_plane_shift = is_shift;
        true
    }

    pub fn modifiers(&mut self, app: &mut App, view: Rect, keys: gpui::Modifiers) {
        self.change(app, view, self.last, keys.shift, keys.control);
    }

    fn displacement(&self, camera: camera::Camera, view: Rect) -> Vec3 {
        let (origin, ray) = camera.ray(view, self.start);
        // The axis drag plane contains the axis and faces the initial pointer ray.
        let normal = match self.constraint {
            Constraint::View => camera.forward(),
            Constraint::Plane(i) => Vec3::AXES[i],
            Constraint::Axis(i) => ray
                .reject_from_normalized(Vec3::AXES[i])
                .normalize_or_zero(),
        };
        let intersect = |o: Vec3, d: Vec3| {
            let denom = d.dot(normal);
            let t = (self.pivot - o).dot(normal) / denom;
            (denom.abs() > 0.025 && t > 0. && t.is_finite()).then(|| o + d * t)
        };
        let (end, dir) = camera.ray(view, self.cursor);
        let delta = if let (Some(a), Some(b)) = (intersect(origin, ray), intersect(end, dir)) {
            b - a
        } else {
            // Edge-on constraints have no unique ray intersection.
            let Some((_, scale)) = camera.project(view, self.pivot) else {
                return Vec3::ZERO;
            };
            camera.drag(self.cursor - self.start, scale)
        };
        self.constraint.project(delta, camera)
    }

    pub fn change(&mut self, app: &mut App, view: Rect, p: Pos2, is_shift: bool, is_ctrl: bool) {
        self.is_plane_shift &= is_shift;
        let precision = if is_shift && !self.is_plane_shift {
            0.1
        } else {
            1.
        };
        self.cursor += (p - self.last) * precision;
        self.last = p;
        let mut delta = self.displacement(app.s.camera, view);
        if (app.tab == Tab::Builder && app.s.room.is_snapping) != is_ctrl {
            let grid = app.s.room.grid * precision;
            delta = self
                .constraint
                .project((delta / grid).round() * grid, app.s.camera);
        }
        if let Some(now) = app.handle_pivot() {
            let motion = self.pivot + delta - now;
            if motion.is_finite() && motion.length_squared() > 1e-14 {
                app.begin_edit();
                app.translate(motion);
            }
        }
    }
}

impl Constraint {
    fn project(self, delta: Vec3, camera: camera::Camera) -> Vec3 {
        match self {
            Self::Axis(i) => Vec3::AXES[i] * delta[i],
            Self::Plane(i) => delta.reject_from_normalized(Vec3::AXES[i]),
            Self::View => delta.reject_from_normalized(camera.forward()),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Plane {
    pub center: Pos2,
    pub u: Vec2,
    pub v: Vec2,
}

impl Plane {
    pub fn new(center: Pos2, projected: [Vec2; 3], i: usize) -> Option<Self> {
        let a = projected[(i + 1) % 3];
        let b = projected[(i + 2) % 3];
        if (a.x * b.y - a.y * b.x).abs() < 0.19 {
            return None;
        }
        let offset = (a + b) * 32.;
        // Foreshortening can otherwise put a selectable plane inside the view circle.
        Some(Self {
            center: center + offset.normalized() * offset.length().max(26.),
            u: a * 8.,
            v: b * 8.,
        })
    }
    pub fn contains(self, p: Pos2) -> bool {
        let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
        let d = p - self.center;
        let area = cross(self.u, self.v).abs() * 1.15;
        cross(d, self.v).abs() <= area && cross(self.u, d).abs() <= area
    }
    pub fn draw(self, color: u32, is_active: bool) -> impl IntoElement {
        gpui::canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let point = |p: Pos2| gpui::point(px(p.x), px(p.y));
                let Self { center: c, u, v } = self;
                let mut fill = gpui::PathBuilder::fill();
                let mut edge = gpui::PathBuilder::stroke(px(1.3));
                for path in [&mut fill, &mut edge] {
                    path.move_to(point(c - u - v));
                    for p in [c + u - v, c + u + v, c - u + v, c - u - v] {
                        path.line_to(point(p));
                    }
                }
                if let Ok(path) = fill.build() {
                    w.paint_path(path, rgba((color << 8) | if is_active { 225 } else { 120 }));
                }
                if let Ok(path) = edge.build() {
                    w.paint_path(path, rgb(if is_active { 0xffffff } else { color }));
                }
            },
        )
        .absolute()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::vec2;

    #[test]
    fn drag_tracks_pointer_on_world_axes_planes_and_view() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.));
        let pivot = Vec3::new(0.6, 1., 0.25);
        for is_ortho in [false, true] {
            let mut camera = camera::Camera {
                yaw: 0.7,
                pitch: -0.5,
                is_ortho,
                ..Default::default()
            };
            camera.position = Vec3::Y - camera.forward() * 5.;
            let screen = |p| camera.project(view, p).unwrap().0;
            for c in (0..3)
                .flat_map(|i| [Constraint::Axis(i), Constraint::Plane(i)])
                .chain([Constraint::View])
            {
                let grab = pivot + c.project(Vec3::new(0.18, 0.09, -0.22), camera);
                let motion = c.project(Vec3::new(-0.25, 0.18, 0.3), camera);
                let mut drag = Movement::new(c, pivot, screen(grab), false);
                drag.cursor = screen(grab + motion);
                assert!(
                    drag.displacement(camera, view).abs_diff_eq(motion, 1e-4),
                    "{c:?} {is_ortho}"
                );
            }
        }
    }

    #[test]
    fn precision_snap_constraint_and_cancel_share_one_drag() {
        let mut app = App::new().unwrap();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.));
        let pivot = app.handle_pivot().unwrap();
        let camera = camera::Camera {
            position: pivot + Vec3::Z * 5.,
            pitch: 0.,
            yaw: 0.,
            is_ortho: true,
            ..Default::default()
        };
        app.s.camera = camera;
        app.s.room.grid = 0.5;
        let (p, k) = camera.project(view, pivot).unwrap();
        let mut m = Movement::new(Constraint::View, pivot, p, false);
        m.change(&mut app, view, p + vec2(0.34, -0.1) * k, false, true);
        assert!(
            app.handle_pivot()
                .unwrap()
                .abs_diff_eq(pivot + Vec3::X * 0.5, 1e-5)
        );
        m.change(&mut app, view, p + vec2(0.94, -0.1) * k, true, false);
        assert!(
            app.handle_pivot()
                .unwrap()
                .abs_diff_eq(pivot + Vec3::new(0.4, 0.1, 0.), 1e-5)
        );
        assert!(m.lock("z", false));
        m.change(&mut app, view, m.last, false, false);
        assert!(
            app.handle_pivot()
                .unwrap()
                .abs_diff_eq(pivot + Vec3::Y * 0.1, 1e-5)
        );
        app.cancel_edit();
        assert_eq!(app.handle_pivot().unwrap(), pivot);
        assert!(!app.history.can_undo());
    }
}
