use crate::material::Material;
use glam::{Vec3, vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Block,
    Sphere,
    Cylinder,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shape {
    pub kind: Kind,
    pub center: Vec3,
    pub size: Vec3,
    #[serde(flatten)]
    pub material: Material,
}

pub const STUDY: [Shape; 2] = [
    Shape {
        kind: Kind::Block,
        center: vec3(-1.24, 0.43, 0.41),
        size: vec3(0.7, 0.86, 0.74),
        material: Material::new([0.86, 0.055, 0.023]),
    },
    Shape {
        kind: Kind::Sphere,
        center: vec3(-0.63, 0.246, 0.61),
        size: Vec3::splat(0.492),
        material: Material::new([0.9; 3]),
    },
];

impl Shape {
    pub fn new(kind: Kind, index: usize) -> Self {
        let x = [0.91, -0.91, 0.36, -0.36, 1.5, -1.5][index % 6];
        let z = 0.28 + 0.56 * ((index / 2) % 3) as f32;
        let height = if kind == Kind::Cylinder { 0.88 } else { 0.56 };
        Self {
            kind,
            center: vec3(x, height * 0.5, z),
            size: vec3(0.56, height, 0.56),
            material: Material::OBJECT,
        }
    }
    pub fn record(&self) -> [[f32; 4]; 3] {
        let kind = match self.kind {
            Kind::Block => 0.,
            Kind::Sphere => 1.,
            Kind::Cylinder => 2.,
        };
        [
            self.center.extend(kind).to_array(),
            (self.size * 0.5).extend(self.material.kind()).to_array(),
            self.material.record(),
        ]
    }
    pub fn resize_from_base(&mut self, previous_height: f32) {
        let height = if self.kind == Kind::Sphere {
            self.size.x
        } else {
            self.size.y
        };
        self.center.y += (height - previous_height) * 0.5;
        self.constrain();
    }
    pub fn constrain(&mut self) {
        match self.kind {
            Kind::Sphere => self.size = Vec3::splat(self.size.x),
            Kind::Cylinder => self.size.z = self.size.x,
            Kind::Block => {}
        }
        let half = self.size * 0.5;
        self.center.y = self.center.y.max(half.y);
        self.center.z = self.center.z.clamp(-1.7 + half.z, 4.8 - half.z);
    }
    pub fn hit(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        let p = origin - self.center;
        let half = self.size * 0.5;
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
    fn switching_finishes_preserves_the_painted_surface() {
        use crate::material::Finish;
        let mut shape = STUDY[0];
        shape.material.roughness = 0.35;
        for (finish, kind) in [(Finish::Glass, 2.), (Finish::Mirror, 1.)] {
            shape.material.finish = finish;
            let record = shape.record();
            assert_eq!(record[1][3], kind);
            assert_eq!(record[2], [1., 1., 1., 0.]);
        }
        shape.material.tint = [0.5, 1., 0.2];
        shape.material.optical_roughness = 0.2;
        assert_eq!(shape.record()[2], [0.5, 1., 0.2, 0.2]);
        shape.material.finish = Finish::Standard;
        assert_eq!(shape.record()[2], [0.86, 0.055, 0.023, 0.35]);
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
                    Kind::Sphere => Vec3::splat(1.2),
                }
            );
        }
    }
    #[test]
    fn picking_matches_caps_sides_and_empty_corners() {
        for kind in [Kind::Block, Kind::Sphere, Kind::Cylinder] {
            let shape = Shape {
                kind,
                center: Vec3::ZERO,
                size: Vec3::splat(2.),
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
