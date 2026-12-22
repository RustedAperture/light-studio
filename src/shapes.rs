use crate::material::Material;
use glam::{Vec3, vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Block,
    Sphere,
    Cylinder,
    Plane,
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shape {
    #[serde(default = "visible")]
    pub is_visible: bool,
    #[serde(skip)]
    pub is_wall: bool,
    pub kind: Kind,
    #[serde(default)]
    pub is_ground_ignored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::picture::Picture>,
    pub center: Vec3,
    pub size: Vec3,
    #[serde(default)]
    pub rotation: Vec3,
    #[serde(flatten)]
    pub material: Material,
}

fn visible() -> bool {
    true
}
pub const STUDY: [Shape; 2] = [
    Shape {
        kind: Kind::Block,
        center: vec3(-1.24, 0.43, 0.41),
        size: vec3(0.7, 0.86, 0.74),
        image: None,
        is_visible: true,
        is_wall: false,
        is_ground_ignored: false,
        rotation: Vec3::ZERO,
        material: Material::new([0.86, 0.055, 0.023]),
    },
    Shape {
        kind: Kind::Sphere,
        center: vec3(-0.63, 0.246, 0.61),
        size: Vec3::splat(0.492),
        image: None,
        is_visible: true,
        is_wall: false,
        is_ground_ignored: false,
        rotation: Vec3::ZERO,
        material: Material::new([0.9; 3]),
    },
];

pub fn same_geometry(a: &[Shape], b: &[Shape]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(old, new)| {
            if old.is_ground_ignored == new.is_ground_ignored {
                return old == new;
            }
            let mut previous = old.clone();
            previous.is_ground_ignored = new.is_ground_ignored;
            previous == *new
        })
}

impl Shape {
    pub fn new(kind: Kind, index: usize) -> Self {
        let x = [0.91, -0.91, 0.36, -0.36, 1.5, -1.5][index % 6];
        let z = 0.28 + 0.56 * ((index / 2) % 3) as f32;
        if kind == Kind::Plane {
            return Self {
                kind,
                center: vec3(x, 0.651, z),
                size: vec3(1., 1.3, 0.),
                image: None,
                is_visible: true,
                is_wall: false,
                is_ground_ignored: false,
                rotation: Vec3::ZERO,
                material: Material::OBJECT,
            };
        }
        let height = if kind == Kind::Cylinder { 0.88 } else { 0.56 };
        Self {
            kind,
            center: vec3(x, height * 0.5, z),
            size: vec3(0.56, height, 0.56),
            image: None,
            is_visible: true,
            is_wall: false,
            is_ground_ignored: false,
            rotation: Vec3::ZERO,
            material: Material::OBJECT,
        }
    }
    pub(crate) fn plane_axes(&self) -> (Vec3, Vec3) {
        let a = self.rotation * (std::f32::consts::PI / 180.);
        let q = glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
        (q * Vec3::X, q * Vec3::Y)
    }
    pub fn half_height(&self) -> f32 {
        if self.kind == Kind::Sphere || self.rotation == Vec3::ZERO {
            return self.size.y * 0.5;
        }
        let (u, v) = self.plane_axes();
        let w = u.cross(v);
        if self.kind == Kind::Cylinder {
            return (v.y.abs() * self.size.y + u.y.hypot(w.y) * self.size.x) * 0.5;
        }
        (u.y.abs() * self.size.x + v.y.abs() * self.size.y + w.y.abs() * self.size.z) * 0.5
    }
    pub fn record(&self) -> [[f32; 4]; 11] {
        let kind = match self.kind {
            Kind::Block => 0.,
            Kind::Sphere => 1.,
            Kind::Cylinder => 2.,
            Kind::Plane => 3.,
        };
        let (u, v) = self.plane_axes();
        let [layer, weights, details, emission, coat, diffuse] = self.material.layers();
        [
            self.center.extend(kind).to_array(),
            (self.size * 0.5).extend(self.material.kind()).to_array(),
            self.material.record(),
            u.extend(self.material.ior).to_array(),
            // Wall planes use the negative image slot to select the reverse face colour.
            v.extend(if self.is_wall { -1. } else { 0. }).to_array(),
            layer,
            weights,
            details,
            emission,
            coat,
            diffuse,
        ]
    }
    pub fn resize_from_base(&mut self, previous_height: f32) {
        match self.kind {
            Kind::Cylinder => self.size.z = self.size.x,
            Kind::Sphere => self.size = Vec3::splat(self.size.x),
            _ => {}
        }
        let height = 2. * self.half_height();
        self.center.y += (height - previous_height) * 0.5;
        self.constrain();
    }
    pub fn floor_height(&self) -> f32 {
        self.half_height() + if self.kind == Kind::Plane { 0.001 } else { 0. }
    }
    pub fn constrain(&mut self) {
        match self.kind {
            Kind::Sphere => self.size = Vec3::splat(self.size.x),
            Kind::Cylinder => self.size.z = self.size.x,
            Kind::Plane => {
                self.size.z = 0.;

                if !self.is_ground_ignored {
                    self.center.y = self.center.y.max(self.floor_height());
                }

                return;
            }
            Kind::Block => {}
        }
        if !self.is_ground_ignored {
            self.center.y = self.center.y.max(self.half_height());
        }
    }
    pub fn hit(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        let p = origin - self.center;
        let half = self.size * 0.5;
        if self.kind == Kind::Plane {
            let (u, v) = self.plane_axes();
            let n = u.cross(v);
            let den = dir.dot(n);
            if den.abs() < 1e-7 {
                return None;
            }
            let t = -p.dot(n) / den;
            let q = p + t * dir;
            return (t > 0.0001 && q.dot(u).abs() <= half.x && q.dot(v).abs() <= half.y)
                .then_some(t);
        }
        let (u, v) = self.plane_axes();
        let local = glam::Mat3::from_cols(u, v, u.cross(v)).transpose();
        let (p, dir) = (local * p, local * dir);
        let mut near = f32::NEG_INFINITY;
        let mut far = f32::INFINITY;
        for i in 0..3 {
            if self.kind != Kind::Block && !(self.kind == Kind::Cylinder && i == 1) {
                continue;
            }
            if dir[i].abs() < 1e-7 {
                if p[i].abs() > half[i] {
                    return None;
                }
            } else {
                let a = (-half[i] - p[i]) / dir[i];
                let b = (half[i] - p[i]) / dir[i];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        if self.kind != Kind::Block {
            let (q, v) = if self.kind == Kind::Cylinder {
                (p.with_y(0.), dir.with_y(0.))
            } else {
                (p, dir)
            };
            let a = v.length_squared();
            let b = q.dot(v);
            let c = q.length_squared() - half.x * half.x;
            let det = b * b - a * c;
            if det < 0. || (a == 0. && c > 0.) {
                return None;
            }
            if a > 0. {
                near = near.max((-b - det.sqrt()) / a);
                far = far.min((-b + det.sqrt()) / a);
            }
        }
        (near <= far && far > 0.).then_some(if near > 0. { near } else { far })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layered_material_preserves_base_and_underlayer() {
        let mut shape = STUDY[0].clone();
        shape.material.reflectivity = 0.6;
        shape.material.translucency = 0.25;
        assert_eq!(shape.record()[1][3], 2.);
        assert_eq!(shape.record()[5], [0.86, 0.055, 0.023, 0.]);
        shape.material.under_colour = Some([0.2, 0.3, 0.4]);
        shape.material.light_absorption = 0.9;
        assert_eq!(shape.record()[5], [0.2, 0.3, 0.4, 0.9]);
        assert_eq!(shape.record()[6], [0.6, 0.25, 1., 0.65]);
    }

    #[test]
    fn ground_override_preserves_negative_height_until_collision_returns() {
        for kind in [Kind::Plane, Kind::Sphere, Kind::Block, Kind::Cylinder] {
            let mut s = Shape::new(kind, 0);
            s.is_ground_ignored = true;
            s.center.y = -1.;
            s.constrain();
            assert_eq!(s.center.y, -1.);
            s.is_ground_ignored = false;
            s.constrain();
            assert_eq!(s.center.y, s.floor_height());
        }
    }
    #[test]
    fn resizing_keeps_base_and_round_cross_sections() {
        for kind in [Kind::Block, Kind::Cylinder, Kind::Sphere] {
            let mut s = Shape::new(kind, 0);
            let height = s.size.y;
            s.size = vec3(1.2, 0.7, 0.8);
            s.resize_from_base(height);
            assert!((s.center.y - s.size.y / 2.).abs() < 1e-6);
            assert_eq!(
                s.size,
                match kind {
                    Kind::Block => vec3(1.2, 0.7, 0.8),
                    Kind::Cylinder => vec3(1.2, 0.7, 1.2),
                    Kind::Plane => vec3(1.2, 0.7, 0.),
                    Kind::Sphere => Vec3::splat(1.2),
                }
            );
        }
    }
    #[test]
    fn rotated_plane_picks_both_faces_and_keeps_the_base_on_the_floor() {
        let mut plane = Shape::new(Kind::Plane, 0);
        let h = plane.size.y;
        plane.rotation.x = 90.;
        plane.resize_from_base(h);
        assert!((plane.center.y - 0.001).abs() < 1e-5);
        for dir in [Vec3::Y, Vec3::NEG_Y] {
            assert_eq!(plane.hit(plane.center - dir, dir), Some(1.));
            assert!(plane.hit(plane.center - dir + Vec3::X * 0.6, dir).is_none());
        }
        let [_, size, _, u, v, ..] = plane.record();
        assert_eq!(size[2], 0.);
        assert!(
            Vec3::from_slice(&u)
                .cross(Vec3::from_slice(&v))
                .distance(Vec3::NEG_Y)
                < 1e-5
        );
    }

    #[test]
    fn picking_matches_caps_sides_and_empty_corners() {
        for kind in [Kind::Block, Kind::Sphere, Kind::Cylinder] {
            let shape = Shape {
                kind,
                center: Vec3::ZERO,
                size: Vec3::splat(2.),
                image: None,
                is_visible: true,
                is_wall: false,
                is_ground_ignored: false,
                rotation: Vec3::ZERO,
                material: Material::new([1.; 3]),
            };
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert_eq!(shape.hit(axis * 3., -axis), Some(2.));
            }
            assert_eq!(
                shape.hit(vec3(0.9, 3., 0.9), Vec3::NEG_Y).is_some(),
                kind == Kind::Block
            );
        }
    }
}
