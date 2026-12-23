use emath::{Pos2, Rect, Vec2, vec2};
use glam::{Vec3, vec3};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    pub(crate) position: Vec3,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) fov: f32,
    pub(crate) height: f32,
    pub(crate) is_ortho: bool,
    #[serde(default)]
    pub orbit_point: Option<Vec3>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: vec3(0., 1.14, 5.),
            yaw: 0.,
            pitch: 0.,
            fov: 2. * 0.325_f32.atan().to_degrees(),
            height: 3.25,
            is_ortho: false,
            orbit_point: None,
        }
    }
}

impl Camera {
    pub fn is_valid(self) -> bool {
        self.position.is_finite()
            && self.orbit_point.is_none_or(|p| p.is_finite())
            && self.yaw.is_finite()
            && (-1.56..=1.56).contains(&self.pitch)
            && (10.0..=110.0).contains(&self.fov)
            && (0.25..=16.).contains(&self.height)
    }

    pub(crate) fn right(self) -> Vec3 {
        vec3(self.yaw.cos(), 0., self.yaw.sin())
    }
    pub(crate) fn forward(self) -> Vec3 {
        self.right().cross(Vec3::NEG_Y) * self.pitch.cos() + Vec3::Y * self.pitch.sin()
    }
    pub(crate) fn up(self) -> Vec3 {
        self.right().cross(self.forward())
    }
    pub(crate) fn span(self) -> f32 {
        if self.is_ortho {
            self.height
        } else {
            2. * (self.fov.to_radians() * 0.5).tan()
        }
    }
    pub fn uniforms(self, is_greyscale: bool, ao: f32, backdrop_scale: f32) -> [f32; 16] {
        // Orthographic rays are parallel. Project the backdrop with the saved
        // perspective field of view so it stays independent of world zoom.
        let backdrop_scale = if self.is_ortho {
            backdrop_scale * self.height / (2. * (self.fov.to_radians() * 0.5).tan())
        } else {
            backdrop_scale
        };
        let mut result = [0.; 16];
        for (dst, src) in result.as_chunks_mut::<4>().0.iter_mut().zip([
            self.position.extend(self.is_ortho as u8 as f32),
            self.forward().extend(is_greyscale as u8 as f32),
            (self.right() * self.span()).extend(ao),
            (self.up() * self.span()).extend(backdrop_scale),
        ]) {
            dst.copy_from_slice(&src.to_array());
        }
        result
    }
    pub fn zoom(&mut self, scroll: f32) {
        if self.is_ortho {
            self.height = (self.height * (-scroll * 0.002).exp()).clamp(0.25, 16.);
        } else {
            self.fov = (self.fov - scroll * 0.06).clamp(10., 110.);
        }
    }
    fn plane(self, v: Vec2) -> Vec3 {
        self.right() * v.x - self.up() * v.y
    }
    pub fn ray(self, view: Rect, pos: Pos2) -> (Vec3, Vec3) {
        let offset = self.plane(pos - view.center()) * (self.span() / view.height());
        if self.is_ortho {
            (self.position + offset, self.forward())
        } else {
            (self.position, (self.forward() + offset).normalize())
        }
    }
    pub fn project(self, view: Rect, p: Vec3) -> Option<(Pos2, f32)> {
        let v = p - self.position;
        let depth = v.dot(self.forward());
        if depth <= 0.001 {
            return None;
        }
        let scale = view.height() / self.span() / if self.is_ortho { 1. } else { depth };
        let pos = view.center() + vec2(v.dot(self.right()), -v.dot(self.up())) * scale;
        Some((pos, scale))
    }
    pub fn relative_to(mut self, origin: Vec3, scale: f32) -> Self {
        self.position = (self.position - origin) / scale;
        self.height /= scale;
        self
    }
    pub fn drag(self, delta: Vec2, scale: f32) -> Vec3 {
        self.plane(delta) / scale
    }
    pub fn axis(self, i: usize) -> Vec2 {
        let v = vec2(self.right()[i], -self.up()[i]);
        if v.length() < 0.15
            || (i == 2
                && v.normalized()
                    .dot(vec2(self.right().x, -self.up().x).normalized())
                    > 0.85)
        {
            vec2(-1., 1.).normalized()
        } else {
            v.normalized()
        }
    }
    pub(crate) fn orbit(&mut self, pivot: Vec3, drag: Vec2) {
        // Keep the pivot fixed in view space, even for off-centre compositions.
        let offset = self.position - pivot;
        let local = vec3(
            offset.dot(self.right()),
            offset.dot(self.up()),
            offset.dot(self.forward()),
        );
        self.yaw -= drag.x * 0.005;
        self.pitch = (self.pitch + drag.y * 0.005).clamp(-1.56, 1.56);
        self.position =
            pivot + self.right() * local.x + self.up() * local.y + self.forward() * local.z;
    }

    pub(crate) fn fly(&mut self, look: Vec2, keys: Vec3, dt: f32, speed: f32) {
        self.yaw += look.x * 0.003;
        self.pitch = (self.pitch - look.y * 0.003).clamp(-1.56, 1.56);
        let right = self.right();
        let movement = right * keys.x + Vec3::Y * keys.y + right.cross(Vec3::NEG_Y) * keys.z;
        self.position += movement.normalize_or_zero() * dt.min(0.05) * speed;
    }
}

pub const fn default_speed() -> f32 {
    2.
}
pub struct Navigation {
    pub speed: f32,
    #[cfg(feature = "legacy")]
    pub is_looking: bool,
    pub is_clean: bool,
    pub is_locked: bool,
    #[cfg(feature = "legacy")]
    pub(crate) name: String,
    pub views: Vec<(String, Camera)>,
}
impl Default for Navigation {
    fn default() -> Self {
        Self {
            speed: default_speed(),
            #[cfg(feature = "legacy")]
            is_looking: false,
            is_clean: false,
            is_locked: false,
            #[cfg(feature = "legacy")]
            name: String::new(),
            views: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Ring {
    pub pivot: Vec3,
    pub normal: Vec3,
    pub radius: f32,
}

impl Ring {
    #[cfg(feature = "legacy")]
    pub fn project(self, camera: Camera, view: Rect) -> Vec<Pos2> {
        let (u, v) = self.normal.any_orthonormal_pair();
        (0..=96)
            .filter_map(|i| {
                let (s, c) = (std::f32::consts::TAU * i as f32 / 96.).sin_cos();
                camera
                    .project(view, self.pivot + self.radius * (u * c + v * s))
                    .map(|p| p.0)
            })
            .collect()
    }

    pub fn distance(points: &[Pos2], p: Pos2) -> f32 {
        points
            .windows(2)
            .map(|line| crate::selection::segment(p, line[0], line[1]))
            .fold(f32::INFINITY, f32::min)
    }

    pub fn delta(self, camera: Camera, view: Rect, prev: Pos2, now: Pos2) -> f32 {
        let Some((center, scale)) = camera.project(view, self.pivot) else {
            return 0.;
        };
        let (_, dir) = camera.ray(view, center);
        let n = self.normal;
        // An edge-on ring has no stable ray-plane intersection. Drag along
        // the projected tangent of the near side in that view.
        if dir.dot(n).abs() * self.radius * scale < 3. {
            let tangent = n.cross(-dir).normalize();
            return camera.drag(now - prev, scale).dot(tangent) / self.radius;
        }
        let radial = |p| {
            let (o, d) = camera.ray(view, p);
            let t = (self.pivot - o).dot(n) / d.dot(n);
            if t <= 0. || !t.is_finite() {
                return Vec3::ZERO;
            }
            (o + d * t - self.pivot).normalize_or_zero()
        };
        let (a, b) = (radial(prev), radial(now));
        if a == Vec3::ZERO || b == Vec3::ZERO {
            return 0.;
        }
        n.dot(a.cross(b)).atan2(a.dot(b))
    }
}
