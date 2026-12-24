use super::{
    N, Rig,
    bvh::{self, Vertex},
};
use glam::{Affine3A, Quat, Vec3};

#[derive(Clone)]
pub(super) struct Human {
    pub imported: Option<std::sync::Arc<super::fbx::Skeleton>>,
    pub asset: std::sync::Arc<str>,
    collarbones: [Vec3; 2],
    vertices: Vec<WeightedVertex>,
    pub posed: Vec<(Vec3, Vec3)>,
}

#[derive(Clone)]
struct WeightedVertex {
    vertex: Vertex,
    joints: [u8; 8],
    weights: [f32; 8],
}

impl Rig {
    pub fn human(bytes: &[u8], offset: usize, is_female: bool) -> Result<Self, &'static str> {
        let mut data = bytes.strip_prefix(b"LSH1").ok_or("Unknown skin format")?;
        fn take<const LEN: usize>(data: &mut &[u8]) -> Result<[u8; LEN], &'static str> {
            let (bytes, rest) = data.split_first_chunk().ok_or("Incomplete skin")?;
            *data = rest;
            Ok(*bytes)
        }
        let count = u32::from_le_bytes(take(&mut data)?) as usize;
        let faces = u32::from_le_bytes(take(&mut data)?) as usize;
        if !(1..=500_000).contains(&faces)
            || !(1..=faces * 3).contains(&count)
            || data.len() != (N + 2) * 12 + count * 64 + faces * 12
        {
            return Err("Invalid skin size");
        }
        let mut joints = [Vec3::ZERO; N + 2];
        let point = |bytes: [u8; 12]| {
            Vec3::from_array(bytemuck::cast::<_, [[u8; 4]; 3]>(bytes).map(f32::from_le_bytes))
        };
        for p in &mut joints {
            *p = point(take(&mut data)?);
            if !p.is_finite() {
                return Err("Invalid joint");
            }
        }
        let mut vertices = Vec::with_capacity(count);
        for index in 0..count {
            let pos = point(take(&mut data)?);
            let normal = point(take(&mut data)?);
            let ids = take::<8>(&mut data)?;
            let weights =
                bytemuck::cast::<_, [[u8; 4]; 8]>(take::<32>(&mut data)?).map(f32::from_le_bytes);
            if !pos.is_finite()
                || !normal.is_finite()
                || ids.iter().any(|&i| i as usize >= joints.len())
                || weights.iter().any(|w| !(0.0..=1.0).contains(w))
                || (weights.iter().sum::<f32>() - 1.).abs() > 0.001
            {
                return Err("Invalid skin vertex");
            }
            vertices.push(WeightedVertex {
                vertex: Vertex { pos, normal, index },
                joints: ids,
                weights,
            });
        }
        let mut triangles = Vec::with_capacity(faces);
        for _ in 0..faces {
            let mut next = || {
                let index = u32::from_le_bytes(take(&mut data)?) as usize;
                vertices
                    .get(index)
                    .map(|v| v.vertex)
                    .ok_or("Invalid skin index")
            };
            triangles.push([next()?, next()?, next()?]);
        }
        let mut records = Vec::new();
        bvh::build(&mut triangles, offset, &mut records);
        use base64::Engine;
        let skin = Human {
            imported: None,
            asset: base64::prelude::BASE64_STANDARD.encode(bytes).into(),
            collarbones: [joints[N], joints[N + 1]],
            vertices,
            posed: Vec::with_capacity(count),
        };
        let pivots = std::array::from_fn(|i| joints[i]);
        Ok(Self::from_surface(records, offset, is_female, pivots, skin))
    }
}

fn rotate_at(p: Vec3, q: Quat) -> Affine3A {
    Affine3A::from_rotation_translation(q, p - q * p)
}

impl Human {
    pub(super) fn imported(asset: std::sync::Arc<str>, skeleton: super::fbx::Skeleton) -> Self {
        Self {
            asset,
            imported: Some(skeleton.into()),
            collarbones: [Vec3::ZERO; 2],
            vertices: vec![],
            posed: vec![],
        }
    }
    pub fn transforms(
        &self,
        pivots: &[Vec3; N],
        angles: &[Vec3; N],
        translation: Vec3,
    ) -> [Affine3A; N + 2] {
        let mut world = [Affine3A::IDENTITY; N + 2];
        for i in 0..N {
            let p = pivots[i];
            let a = angles[i] * (std::f32::consts::PI / 180.);
            let mut q = Quat::from_euler(glam::EulerRot::ZXY, a.z, a.x, a.y);
            let mut parent = if i == 0 {
                Affine3A::from_translation(translation)
            } else {
                world[super::PARENT[i]]
            };
            let side = p.x.signum();
            // The controls measure elevation from arms down. These meshes bind in a T-pose.
            let down = Quat::from_rotation_z(-side * std::f32::consts::FRAC_PI_2);
            match i {
                3 | 9 => {
                    let clav = if i == 3 { 0 } else { 1 };
                    let elevation = Vec3::NEG_Y.angle_between(q * Vec3::NEG_Y);
                    let lift = side * (elevation - std::f32::consts::FRAC_PI_2) * 0.18;
                    let rotation = Quat::from_rotation_z(lift);
                    world[N + clav] = parent * rotate_at(self.collarbones[clav], rotation);
                    parent = world[N + clav];
                    q = rotation.inverse() * q * down;
                }
                4 | 10 => {
                    let axis = (p - pivots[i + 1])
                        .try_normalize()
                        .unwrap_or(-side * Vec3::X);
                    q = down.inverse()
                        * Quat::from_rotation_z(a.z)
                        * Quat::from_rotation_x(a.x)
                        * down
                        * Quat::from_axis_angle(axis, a.y);
                }
                5 | 11 => q = down.inverse() * q * down,
                _ => {}
            }
            world[i] = parent * rotate_at(p, q);
        }
        world
    }

    pub fn pose(&mut self, pivots: &[Vec3; N], angles: &[Vec3; N], translation: Vec3) -> f32 {
        let transforms = self.transforms(pivots, angles, translation);
        // Linear blends collapse the cross section at a bent joint. Blend
        // rigid motions as dual quaternions and keep single-bone parts rigid.
        let bones = transforms.map(|t| {
            let q = Quat::from_mat3a(&t.matrix3).normalize();
            let delta = Quat::from_xyzw(t.translation.x, t.translation.y, t.translation.z, 0.);
            (q, delta * q * 0.5)
        });
        self.posed.clear();
        let mut bottom = f32::INFINITY;
        for v in &self.vertices {
            let mut rotation = Quat::IDENTITY * 0.;
            let mut dual = rotation;
            for (joint, w) in v.joints.into_iter().zip(v.weights) {
                if w > 0. {
                    let (q, d) = bones[joint as usize];
                    let signed = if rotation.dot(q) < 0. { -w } else { w };
                    rotation += q * signed;
                    dual += d * signed;
                }
            }
            let norm = rotation.length_recip();
            let q = rotation * norm;
            let offset = (dual * q.conjugate()).xyz() * (2. * norm);
            let p = q * v.vertex.pos + offset;
            let n = q * v.vertex.normal;
            bottom = bottom.min(p.y);
            self.posed.push((p, n.normalize_or_zero()));
        }
        bottom
    }
}

#[test]
fn skin_blends_bind_weights_and_resets_to_t_pose() {
    let mut data = b"LSH1".to_vec();
    data.extend(3u32.to_le_bytes());
    data.extend(1u32.to_le_bytes());
    let mut pivots = [Vec3::ZERO; N + 2];
    pivots[3] = Vec3::X;
    pivots[4] = Vec3::X * 2.;
    pivots[5] = Vec3::X * 3.;
    for p in pivots {
        data.extend(p.to_array().map(f32::to_le_bytes).concat());
    }
    for p in [pivots[5], pivots[4], pivots[4] + Vec3::Y] {
        for v in [p, Vec3::Y] {
            data.extend(v.to_array().map(f32::to_le_bytes).concat());
        }
        data.extend([3, 4, 0, 0, 0, 0, 0, 0]);
        data.extend(
            [0.25f32, 0.75, 0., 0., 0., 0., 0., 0.]
                .map(f32::to_le_bytes)
                .concat(),
        );
    }
    data.extend([0u32, 1, 2].map(u32::to_le_bytes).concat());
    let mut rig = Rig::human(&data, 16, true).unwrap();
    rig.angles[4].x = -90.;
    let wrist = rig.position(5);
    assert!(wrist.distance(pivots[4] + Vec3::Z) < 1e-5);
    let records = rig.update().unwrap();
    assert_eq!(records[0][3], 24.);
    let blended = Vec3::from_slice(&records[2]);
    assert!((blended.distance(pivots[4]) - 1.).abs() < 1e-5);
    assert!(blended.distance(wrist) < blended.distance(pivots[5]));
    rig.reset_pose();
    assert!(Vec3::from_slice(&rig.update().unwrap()[2]).distance(pivots[5]) < 1e-5);
    data.pop();
    assert!(Rig::human(&data, 16, true).is_err());
}
