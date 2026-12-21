use crate::material::Material;
mod human;
use glam::{Affine3A, EulerRot, Quat, Vec3, vec3};
type Record = [f32; 4];
const N: usize = 15;
const PARENT: [usize; N] = [0, 0, 1, 1, 3, 4, 0, 6, 7, 1, 9, 10, 0, 12, 13];
pub const NAMES: [&str; N] = [
    "Pelvis",
    "Spine",
    "Neck",
    "Left shoulder",
    "Left elbow",
    "Left wrist",
    "Left hip",
    "Left knee",
    "Left ankle",
    "Right shoulder",
    "Right elbow",
    "Right wrist",
    "Right hip",
    "Right knee",
    "Right ankle",
];

enum Surface {
    Obj(JointSurface),
    Human(human::Human),
}

impl Surface {
    fn rest_angle(&self, i: usize) -> Vec3 {
        match (self, i) {
            (Self::Human(_), 3) => Vec3::Z * 90.,
            (Self::Human(_), 9) => Vec3::Z * -90.,
            _ => Vec3::ZERO,
        }
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedRig {
    #[serde(default = "Material::original_figure")]
    pub material: Material,
    pub human: Option<std::sync::Arc<str>>,
    pub angles: [Vec3; N],
    pub translation: Vec3,
    pub limits: bool,
}

pub struct Rig {
    pub material: Material,
    pivots: [Vec3; N],
    pub angles: [Vec3; N],
    pub limits: bool,
    pub selected: usize,
    pub axis: usize,
    pub editing: bool,
    surface: Surface,
    is_female: bool,
    original: Vec<Record>,
    posed: Vec<Record>,
    offset: usize,
    applied: [Vec3; N],
    translation: Vec3,
    applied_translation: Vec3,
}

fn blend(x: f32, center: f32, width: f32) -> f32 {
    let t = ((x - center) / width * 0.5 + 0.5).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Rig {
    pub fn snapshot(&self) -> SavedRig {
        SavedRig {
            material: self.material,
            human: match &self.surface {
                Surface::Human(h) => Some(h.asset.clone()),
                Surface::Obj(_) => None,
            },
            angles: self.angles,
            translation: self.translation,
            limits: self.limits,
        }
    }

    pub fn restore(&mut self, state: &SavedRig) {
        self.material = state.material;
        self.angles = state.angles;
        self.translation = state.translation;
        self.limits = state.limits;
    }

    pub fn new(mut records: Vec<Record>, offset: usize, female: bool) -> Self {
        let (neck, shoulder, elbow, wrist, hip, knee, ankle) = if female {
            (
                vec3(0., 1.843, -0.033),
                vec3(0.174, 1.731, -0.045),
                vec3(0.218, 1.39, -0.073),
                vec3(0.275, 1.14, -0.008),
                vec3(0.095, 1.175, -0.02),
                vec3(0.092, 0.63, -0.034),
                vec3(0.065, 0.12, -0.052),
            )
        } else {
            (
                vec3(0., 1.825, -0.018),
                vec3(0.235, 1.675, -0.055),
                vec3(0.29, 1.33, -0.09),
                vec3(0.328, 1.08, -0.025),
                vec3(0.111, 1.095, -0.02),
                vec3(0.132, 0.59, -0.035),
                vec3(0.164, 0.12, -0.075),
            )
        };
        let mut pivots = [Vec3::ZERO; N];
        pivots[0] = hip.with_x(0.);
        pivots[1] = pivots[0] + Vec3::Y * 0.16;
        pivots[2] = neck;
        for (i, p) in [shoulder, elbow, wrist, hip, knee, ankle]
            .into_iter()
            .enumerate()
        {
            pivots[3 + i] = p;
            pivots[9 + i] = p.with_x(-p.x);
        }
        // The two unused vertex lanes hold the child index and its share of the parent/child blend.
        let mut i = 0;
        while i < records.len() {
            let count = records[i + 1][3] as usize;
            i += 2;
            for _ in 0..count * 3 {
                let (joint, weight) = skin(Vec3::from_slice(&records[i]), &pivots, female);
                records[i][3] = joint as f32;
                records[i + 1][3] = weight;
                i += 2;
            }
        }
        let surface = JointSurface::new(&mut records, elbow.y, female);
        Self::from_surface(records, offset, female, pivots, Surface::Obj(surface))
    }
    fn from_surface(
        records: Vec<Record>,
        offset: usize,
        is_female: bool,
        pivots: [Vec3; N],
        surface: Surface,
    ) -> Self {
        let angles = std::array::from_fn(|i| surface.rest_angle(i));
        Self {
            material: Material::FIGURE,
            surface,
            is_female,
            pivots,
            angles,
            limits: true,
            selected: 3,
            axis: 2,
            editing: false,
            posed: records.clone(),
            original: records,
            offset,
            applied: angles,
            translation: Vec3::ZERO,
            applied_translation: Vec3::ZERO,
        }
    }
    pub fn records(&self) -> &[Record] {
        &self.original
    }
    pub fn reset_joint(&mut self, i: usize) {
        self.angles[i] = self.surface.rest_angle(i);
    }
    pub fn raised_arms(&mut self) {
        self.reset_pose();
        if matches!(self.surface, Surface::Obj(_)) {
            self.angles[3].z = 80.;
            self.angles[9].z = -80.;
        }
    }
    pub fn reset_pose(&mut self) {
        self.translation = Vec3::ZERO;
        for i in 0..N {
            self.reset_joint(i);
        }
    }
    pub fn seated(&mut self) {
        let (hip, mut angles) = if self.is_female {
            (
                vec3(0.158, 0.7739, -0.3718),
                [
                    vec3(-4.5, -57.0, 0.0),
                    vec3(19.1, 34.4, -27.6),
                    vec3(-25.1, 1.3, 9.4),
                    vec3(-51.0, -80.0, -15.0),
                    vec3(-8.4, 18.4, 0.0),
                    vec3(-5.5, -10.5, 20.6),
                    vec3(-67.9, -15.3, -15.0),
                    vec3(62.6, 0.0, 0.0),
                    vec3(-14.3, 2.6, -2.2),
                    vec3(-76.0, 80.0, 5.0),
                    vec3(-129.8, 47.1, 0.0),
                    vec3(-14.8, -3.8, -47.3),
                    vec3(-128.0, -41.4, -15.7),
                    vec3(111.8, 0.0, 0.0),
                    vec3(9.6, -20.0, -20.0),
                ],
            )
        } else {
            (
                vec3(0.189, 0.7761, -0.3721),
                [
                    vec3(0.0, -54.5, 0.0),
                    vec3(21.8, 22.6, -28.2),
                    vec3(-23.9, 1.7, 27.4),
                    vec3(-53.4, -80.0, -15.0),
                    vec3(-14.1, 9.1, 0.0),
                    vec3(5.8, -4.2, 28.4),
                    vec3(-69.2, -3.4, -15.0),
                    vec3(59.4, 0.0, 0.0),
                    vec3(9.8, -20.0, 12.2),
                    vec3(-65.3, 80.0, 15.0),
                    vec3(-125.9, 57.3, 0.0),
                    vec3(-6.2, 0.4, -20.7),
                    vec3(-128.0, -45.0, -1.9),
                    vec3(102.4, 0.0, 0.0),
                    vec3(20.6, -20.0, -20.0),
                ],
            )
        };
        if matches!(self.surface, Surface::Human(_)) {
            if self.is_female {
                angles[1] = vec3(27.1, 25.9, -26.6);
                angles[3] = vec3(-59.0, -79.0, -15.0);
                angles[4] = vec3(-7.4, 18.4, 0.0);
                angles[5] = vec3(-3.0, -10.5, 8.6);
                angles[9] = vec3(-110.0, 26.0, -11.5);
                angles[10] = vec3(-128.8, 29.6, 0.0);
                angles[11] = vec3(8.7, -3.8, -38.3);
                angles[12] = vec3(-130.0, -45.0, -19.2);
                angles[13] = vec3(98.3, 0.0, 0.0);
            } else {
                angles[1] = vec3(29.8, 18.6, -23.7);
                angles[3] = vec3(-57.9, -79.0, -11.0);
                angles[4] = vec3(-15.1, 8.1, 0.0);
                angles[5] = vec3(4.8, -4.2, 28.4);
                angles[9] = vec3(-102.8, 27.5, -13.5);
                angles[10] = vec3(-131.4, 50.3, 0.0);
                angles[11] = vec3(11.3, 0.4, -36.7);
                angles[12] = vec3(-130.0, -45.0, -2.4);
                angles[13] = vec3(101.9, 0.0, 0.0);
            }
        }
        self.place_pose(hip, angles);
    }
    pub fn balance(&mut self) {
        let (hip, angles) = if self.is_female {
            (
                vec3(-0.3055, 1.0918, 0.0791),
                [
                    vec3(0.0, 34.1, 0.0),
                    vec3(-25.0, -39.9, -35.0),
                    vec3(50.0, 45.3, 3.5),
                    vec3(-3.7, 14.7, 72.5),
                    vec3(-12.3, 87.8, 0.0),
                    vec3(-9.5, 1.5, -69.8),
                    vec3(-95.1, 38.5, 47.0),
                    vec3(142.7, 0.0, 0.0),
                    vec3(29.6, -20.0, -9.8),
                    vec3(-34.6, -19.6, -149.1),
                    vec3(-39.1, -80.8, 0.0),
                    vec3(-0.4, -0.4, 58.4),
                    vec3(4.3, -41.9, 12.8),
                    vec3(0.0, 0.0, 0.0),
                    vec3(-30.0, -20.0, -14.4),
                ],
            )
        } else {
            (
                vec3(-0.2766, 1.0211, 0.0662),
                [
                    vec3(0.0, 36.8, 0.0),
                    vec3(-25.0, -42.6, -34.6),
                    vec3(50.0, 38.6, 8.5),
                    vec3(-21.0, 18.0, 52.0),
                    vec3(-12.0, 88.0, 0.0),
                    vec3(-13.0, 4.0, -67.0),
                    vec3(-106.7, 43.3, 31.6),
                    vec3(143.1, 0.0, 0.0),
                    vec3(25.3, -20.0, -20.0),
                    vec3(-47.3, -51.1, -159.9),
                    vec3(-16.7, -82.0, 0.0),
                    vec3(-16.4, 10.1, 46.6),
                    vec3(3.2, -45.0, 15.0),
                    vec3(9.1, 0.0, 0.0),
                    vec3(-21.7, -20.0, -8.9),
                ],
            )
        };
        self.place_pose(hip, angles);
    }
    pub fn spear(&mut self) {
        let (hip, angles) = if self.is_female {
            (
                vec3(-0.0967, 0.8137, -0.4726),
                [
                    vec3(0.0, 43.2, 0.0),
                    vec3(11.2, -8.7, -0.7),
                    vec3(-7.2, -25.3, 7.7),
                    vec3(-14.0, 43.1, 165.0),
                    vec3(-35.3, 34.6, 0.0),
                    vec3(-12.8, -0.4, 6.9),
                    vec3(-72.6, 19.0, 16.8),
                    vec3(83.7, 0.0, 0.0),
                    vec3(-30.0, 20.0, 9.2),
                    vec3(-65.1, -40.1, -37.0),
                    vec3(-74.8, -41.9, 0.0),
                    vec3(-13.2, 0.4, -13.1),
                    vec3(-43.5, -41.8, -49.5),
                    vec3(21.3, 0.0, 0.0),
                    vec3(17.1, -19.6, 10.8),
                ],
            )
        } else {
            (
                vec3(-0.0846, 0.7918, -0.2823),
                [
                    vec3(0.0, 47.1, 0.0),
                    vec3(11.5, -6.9, -2.2),
                    vec3(-12.0, -32.0, 12.0),
                    vec3(14.6, 51.3, 152.5),
                    vec3(-62.5, 30.1, 0.0),
                    vec3(-8.7, 0.3, -2.2),
                    vec3(-44.5, 42.3, 47.7),
                    vec3(90.2, 0.0, 0.0),
                    vec3(-29.2, 20.0, -14.8),
                    vec3(-63.0, -37.7, -28.2),
                    vec3(-89.5, -42.4, 0.0),
                    vec3(-22.9, 1.7, 34.4),
                    vec3(-47.5, -45.0, -52.2),
                    vec3(33.8, 0.0, 0.0),
                    vec3(30.0, -20.0, 16.2),
                ],
            )
        };
        self.place_pose(hip, angles);
    }
    fn place_pose(&mut self, hip: Vec3, angles: [Vec3; N]) {
        self.translation = hip - self.pivots[0];
        self.angles = angles;
        if let Surface::Human(human) = &mut self.surface {
            self.translation.y -= human.pose(&self.pivots, &self.angles, self.translation);
            return;
        }
        // Each OBJ has a different heel height. Ground the preset once, then allow free edits.
        let bones = self.transforms();
        let mut bottom = f32::INFINITY;
        let mut k = 0;
        while k < self.original.len() {
            let count = self.original[k + 1][3] as usize;
            k += 2;
            for _ in 0..count * 3 {
                let joint = self.original[k][3] as usize;
                if matches!(joint, 8 | 14) {
                    let p = Vec3::from_slice(&self.original[k]);
                    let (point, _) = bones[joint].deform(p, Vec3::ZERO, self.original[k + 1][3]);
                    bottom = bottom.min(point.y);
                }
                k += 2;
            }
        }
        if bottom.is_finite() {
            self.translation.y -= bottom;
        }
    }
    pub fn range(&self) -> (f32, f32) {
        if !self.limits {
            return (-180., 180.);
        }
        let [(x1, x2), (y1, y2), (z1, z2)] = match self.selected {
            0 => [(-25., 25.), (-180., 180.), (0., 0.)],
            1 => [(-25., 55.), (-50., 50.), (-35., 35.)],
            2 => [(-50., 50.), (-80., 80.), (-40., 40.)],
            3 | 9 => [(-165., 55.), (-80., 80.), (-15., 165.)],
            4 | 10 => [(-145., 0.), (-90., 90.), (0., 0.)],
            5 | 11 => [(-25., 25.), (-20., 20.), (-75., 75.)],
            6 | 12 => [(-130., 30.), (-45., 45.), (-15., 55.)],
            7 | 13 => [(0., 145.), (0., 0.), (0., 0.)],
            _ => [(-30., 45.), (-20., 20.), (-20., 20.)],
        };
        match self.axis {
            0 => (x1, x2),
            1 => (y1, y2),
            _ if self.selected >= 9 => (-z2, -z1),
            _ => (z1, z2),
        }
    }
    pub fn set_angle(&mut self, angle: f32) {
        let (lo, hi) = self.range();
        let old = self.angles[self.selected][self.axis];
        self.angles[self.selected][self.axis] = angle.clamp(lo.min(old), hi.max(old));
    }
    fn transforms(&self) -> [Bone; N] {
        let mut out = [Bone::default(); N];
        for i in 0..N {
            let a = self.angles[i] * std::f32::consts::PI / 180.;
            let mut q = Quat::from_euler(EulerRot::ZXY, a.z, a.x, a.y);
            let pivot = self.pivots[i];
            let parent = if i == 0 {
                Affine3A::from_translation(self.translation)
            } else {
                out[PARENT[i]].world
            };
            let mut bone = Bone {
                pivot,
                rotation: q,
                parent,
                ..Default::default()
            };
            if matches!(i, 3 | 9) {
                let side = pivot.x.signum();
                let elevation = Vec3::NEG_Y.angle_between(q * Vec3::NEG_Y);
                let lift = side * (elevation - 0.35).max(0.) * 0.21;
                bone.clavicle = Quat::from_rotation_z(lift);
                bone.root = vec3(side * 0.035, pivot.y + 0.015, 0.);
                // The control specifies the total arm rotation, including collarbone lift.
                bone.twist = Quat::from_rotation_y(a.y);
                bone.rotation = bone.clavicle.inverse() * q * bone.twist.inverse();
            }
            if matches!(i, 4 | 10) {
                // Twist down the forearm axis so the wrist stays fixed when turning the palm.
                let axis = pivot - self.pivots[i + 1];
                bone.forearm_span = axis.y - 0.05;
                bone.twist = Quat::from_axis_angle(axis.normalize(), a.y);
                bone.rotation = Quat::from_rotation_z(a.z) * Quat::from_rotation_x(a.x);
                q = bone.rotation * bone.twist;
            }
            let moved = bone.root + bone.clavicle * (pivot - bone.root);
            bone.world = parent * Affine3A::from_rotation_translation(q, moved - q * pivot);
            out[i] = bone;
        }
        out
    }
    pub fn position(&self, i: usize) -> Vec3 {
        match &self.surface {
            Surface::Obj(_) => self.transforms()[i].world,
            Surface::Human(human) => {
                human.transforms(&self.pivots, &self.angles, self.translation)[i]
            }
        }
        .transform_point3(self.pivots[i])
    }
    pub fn update(&mut self) -> Option<&[Record]> {
        if self.applied == self.angles && self.applied_translation == self.translation {
            return None;
        }
        let bones;
        let pose = if let Surface::Human(human) = &mut self.surface {
            human.pose(&self.pivots, &self.angles, self.translation);
            Pose::Weighted(&human.posed)
        } else {
            bones = self.transforms();
            if let Surface::Obj(surface) = &self.surface {
                surface.pose(&self.original, &mut self.posed, &bones);
            }
            Pose::Fitted(&bones)
        };
        refit(0, self.offset, &self.original, &mut self.posed, &pose);
        self.applied = self.angles;
        self.applied_translation = self.translation;
        Some(&self.posed)
    }
}

// Coordinates are measured on the two upright CGTrader meshes after OBJ normalisation.
fn skin(p: Vec3, j: &[Vec3; N], female: bool) -> (usize, f32) {
    let x = p.x.abs();
    let y = p.y;
    let side = if p.x > 0. { 0 } else { 6 };
    let split = if female {
        0.14 + 0.076 * blend(-y, -1.28, 0.15)
    } else {
        0.2 + 0.05 * blend(-y, -1.18, 0.15)
    };
    if y > 0.81 && x > split && y < 1.82 {
        if y < j[5].y + 0.05 {
            return (side + 5, blend(-y, -j[5].y, 0.05));
        }
        if y < j[4].y + 0.085 {
            return (side + 4, blend(-y, -j[4].y, 0.085));
        }
    }
    if y > j[2].y - 0.052 && (x < 0.085 || y > j[2].y) {
        return (2, blend(y, j[2].y, 0.052));
    }
    if y > j[4].y + 0.085 {
        let shoulder = j[3];
        let height = y - shoulder.y;
        let width = blend(height, -0.115, 0.065);
        let seam = split + (shoulder.x - 0.005 - split) * width;
        let cap = blend(-height, 0.015, 0.09);
        let chest = blend(p.z, shoulder.z + 0.093, 0.045);
        return (
            side + 3,
            blend(x, seam, 0.01 + 0.059 * width) * cap * (1. - chest),
        );
    }
    if y > j[1].y - 0.075 {
        return (1, blend(y, j[1].y, 0.075));
    }
    if y < j[8].y + 0.057 {
        return (side + 8, blend(-y, -j[8].y, 0.057));
    }
    if y < j[7].y + 0.095 {
        return (side + 7, blend(-y, -j[7].y, 0.095));
    }
    (
        side + 6,
        blend(-y, -(j[6].y - 0.03), 0.11)
            * blend(x, 0.027, 0.027).max(blend(-y, -(j[6].y - 0.14), 0.09)),
    )
}

// Diffuse along connected faces so a narrow armpit gap cannot pull the ribs into the arm.
struct JointSurface {
    is_female: bool,
    vertices: Vec<usize>,
    corners: Vec<(usize, usize)>,
    edges: Vec<(usize, usize)>,
    faces: Vec<[usize; 3]>,
}
impl JointSurface {
    fn includes(joint: usize) -> bool {
        matches!(joint, 3 | 5 | 6 | 7 | 9 | 11 | 12 | 13)
    }
    fn new(records: &mut [Record], elbow_y: f32, is_female: bool) -> Self {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        let mut indices = std::collections::HashMap::new();
        let mut weights = Vec::new();
        let mut corners = Vec::new();
        let mut edges = Vec::new();
        let mut i = 0;
        while i < records.len() {
            let count = records[i + 1][3] as usize;
            i += 2;
            for _ in 0..count {
                let ids = [i, i + 2, i + 4].map(|k| {
                    if !Self::includes(records[k][3] as usize) {
                        return None;
                    }
                    let key = records[k].map(f32::to_bits);
                    let id = *indices.entry(key).or_insert_with(|| {
                        vertices.push(k);
                        weights.push(records[k + 1][3]);
                        weights.len() - 1
                    });
                    corners.push((k + 1, id));
                    Some(id)
                });
                if let [Some(a), Some(b), Some(c)] = ids {
                    faces.push([a, b, c]);
                }
                for j in 0..3 {
                    if let (Some(a), Some(b)) = (ids[j], ids[(j + 1) % 3]) {
                        edges.push((a, b));
                    }
                }
                i += 6;
            }
        }
        let mut sums = vec![(0., 0.); weights.len()];
        for _ in 0..14 {
            sums.fill((0., 0.));
            for &(a, b) in &edges {
                sums[a].0 += weights[b];
                sums[a].1 += 1.;
                sums[b].0 += weights[a];
                sums[b].1 += 1.;
            }
            for (w, &(sum, count)) in weights.iter_mut().zip(&sums) {
                *w = (*w + sum) / (1. + count);
            }
        }
        for &(k, id) in &corners {
            let strength = blend(records[k - 1][1], elbow_y + 0.14, 0.05);
            records[k][3] += (weights[id] - records[k][3]) * strength;
        }
        Self {
            is_female,
            vertices,
            corners,
            edges,
            faces,
        }
    }
    fn pose(&self, rest: &[Record], out: &mut [Record], bones: &[Bone; N]) {
        let mut points = Vec::new();
        let mut normals = Vec::new();
        let mut strengths = Vec::new();
        for &k in &self.vertices {
            let bone = bones[rest[k][3] as usize];
            let p = Vec3::from_slice(&rest[k]);
            let (mut point, n) = bone.deform(p, Vec3::from_slice(&rest[k + 1]), rest[k + 1][3]);
            let joint = rest[k][3] as usize;
            if matches!(joint, 5 | 11) {
                let strength = blend(-(p.y - bone.pivot.y).abs(), -0.044, 0.03)
                    * blend(bone.rotation.angle_between(Quat::IDENTITY), 0.82, 0.4);
                strengths.push(strength * 0.67);
                points.push(point);
                normals.push(n);
                continue;
            }
            if matches!(joint, 6 | 7 | 12 | 13) {
                let radius = if matches!(joint, 6 | 12) { 0.13 } else { 0.074 };
                let strength = blend(-(p.y - bone.pivot.y).abs(), -radius, 0.043)
                    * blend(bone.rotation.angle_between(Quat::IDENTITY), 1.65, 0.53);
                strengths.push(strength);
                points.push(point);
                normals.push(n);
                continue;
            }
            let lift = bone.clavicle.angle_between(Quat::IDENTITY);
            let delta = p - bone.pivot;
            let side = bone.pivot.x.signum();
            let cap = blend(delta.x * side, 0.018, 0.063)
                * blend(delta.y, -0.123, 0.09)
                * blend(-delta.y, -0.062, 0.04);
            let w = rest[k + 1][3];
            let pit = blend(-delta.y, 0.115, 0.07) * 4. * w * (1. - w);
            let inset = if self.is_female { 0.11 } else { 0.235 };
            let top = if self.is_female {
                blend(p.x.abs(), 0.143, 0.058) * blend(delta.y, -0.006, 0.07)
            } else {
                0.
            };
            let offset = vec3(
                -side * inset * pit,
                0.14 * cap + 0.255 * pit - 0.10 * top,
                0.,
            );
            point += bone.parent.transform_vector3(offset) * lift.min(0.25);
            points.push(point);
            normals.push(n);
            let strength = blend(p.x.abs() / bone.pivot.x.abs(), 0.72, 0.27)
                * blend(p.y, bone.pivot.y - 0.236, 0.027)
                * blend(-p.y, -bone.pivot.y - 0.065, 0.035)
                * blend(bone.rotation.angle_between(Quat::IDENTITY), 0.55, 0.55);
            strengths.push(strength);
        }
        // Relax the bent surface along mesh edges, keeping the neck and ribs anchored.
        let mut sums = vec![Vec3::ZERO; points.len()];
        let mut counts = vec![0.; points.len()];
        for &(a, b) in &self.edges {
            counts[a] += 1.;
            counts[b] += 1.;
        }
        for _ in 0..14 {
            sums.fill(Vec3::ZERO);
            for &(a, b) in &self.edges {
                sums[a] += points[b];
                sums[b] += points[a];
            }
            for (i, p) in points.iter_mut().enumerate() {
                *p = p.lerp((sums[i] + *p) / (counts[i] + 1.), strengths[i] * 0.7);
            }
        }
        sums.fill(Vec3::ZERO);
        for &[a, b, c] in &self.faces {
            let n = (points[b] - points[a]).cross(points[c] - points[a]);
            for i in [a, b, c] {
                sums[i] += n;
            }
        }
        for (i, n) in normals.iter_mut().enumerate() {
            let face = sums[i].normalize_or(*n);
            *n = n.lerp(face, strengths[i]).normalize_or(*n);
        }
        for &(k, i) in &self.corners {
            out[k - 1] = points[i].extend(0.).to_array();
            out[k] = normals[i].extend(0.).to_array();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Bone {
    world: Affine3A,
    parent: Affine3A,
    pivot: Vec3,
    rotation: Quat,
    root: Vec3,
    clavicle: Quat,
    twist: Quat,
    forearm_span: f32,
}
impl Bone {
    fn deform(&self, p: Vec3, n: Vec3, w: f32) -> (Vec3, Vec3) {
        if (w == 1. && self.forearm_span == 0.)
            || (self.rotation == Quat::IDENTITY
                && self.twist == Quat::IDENTITY
                && self.clavicle == Quat::IDENTITY)
        {
            return (
                self.world.transform_point3(p),
                self.world.transform_vector3(n),
            );
        }
        if w == 0. && self.clavicle == Quat::IDENTITY {
            return (
                self.parent.transform_point3(p),
                self.parent.transform_vector3(n),
            );
        }
        // Interpolate around the pivot so partially weighted rings retain their radius.
        let mut q = Quat::IDENTITY.slerp(self.rotation, w);
        // Keep upper-arm twist away from the chest and the inside of the armpit.
        if self.twist != Quat::IDENTITY {
            let amount = if self.forearm_span > 0. {
                blend((self.pivot.y - p.y) / self.forearm_span, 0.5, 0.5)
            } else {
                w * w * w
            };
            q *= Quat::IDENTITY.slerp(self.twist, amount);
        }
        let mut point = self.pivot + q * (p - self.pivot);
        let mut normal = q * n;
        if self.clavicle != Quat::IDENTITY {
            let influence = blend(p.x.abs() / self.pivot.x.abs(), 0.69, 0.31)
                * blend(p.y, self.pivot.y - 0.09, 0.1);
            let c = Quat::IDENTITY.slerp(self.clavicle, influence.max(w));
            point = self.root + c * (point - self.root);
            normal = c * normal;
        }
        (
            self.parent.transform_point3(point),
            self.parent.transform_vector3(normal),
        )
    }
}

enum Pose<'a> {
    Fitted(&'a [Bone; N]),
    Weighted(&'a [(Vec3, Vec3)]),
}

fn refit(
    index: usize,
    offset: usize,
    rest: &[Record],
    out: &mut [Record],
    pose: &Pose<'_>,
) -> (Vec3, Vec3) {
    let count = rest[index + 1][3] as usize;
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    if count == 0 {
        let left = index + 2;
        let right = rest[left][3] as usize - offset;
        for child in [left, right] {
            let (a, b) = refit(child, offset, rest, out, pose);
            lo = lo.min(a);
            hi = hi.max(b);
        }
    } else {
        for i in (index + 2..index + 2 + 6 * count).step_by(2) {
            let j = rest[i][3] as usize;
            let transformed = match pose {
                Pose::Weighted(vertices) => Some(vertices[j]),
                Pose::Fitted(_) if JointSurface::includes(j) => None,
                Pose::Fitted(bones) => Some(bones[j].deform(
                    Vec3::from_slice(&rest[i]),
                    Vec3::from_slice(&rest[i + 1]),
                    rest[i + 1][3],
                )),
            };
            if let Some((point, normal)) = transformed {
                out[i] = point.extend(0.).to_array();
                out[i + 1] = normal.extend(0.).to_array();
            }
            let point = Vec3::from_slice(&out[i]);
            lo = lo.min(point);
            hi = hi.max(point);
        }
    }
    out[index] = lo.extend(rest[index][3]).to_array();
    out[index + 1] = hi.extend(rest[index + 1][3]).to_array();
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shoulder_carries_bent_arm_and_reset_restores_rest_mesh() {
        for female in [false, true] {
            let mut rig = Rig::new(vec![], 0, female);
            let wrist = rig.position(5);
            let mut records = vec![[0., 0., 0., 42.], [0., 0., 0., 1.]];
            for p in [wrist, wrist + Vec3::X * 0.01, wrist + Vec3::Y * 0.01] {
                records.push(p.extend(0.).to_array());
                records.push(Vec3::Z.extend(0.).to_array());
            }
            rig = Rig::new(records, 34, female);
            rig.angles[4].x = -75.;
            let bent = rig.position(5);
            let shoulder = rig.position(3);
            rig.angles[3].z = 90.;
            assert!(rig.position(3).y > shoulder.y + 0.02);
            let expected = rig.position(3)
                + Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * (bent - shoulder);
            assert!(expected.distance(rig.position(5)) < 1e-5);
            let posed = rig.update().unwrap();
            assert!(expected.distance(Vec3::from_slice(&posed[2])) < 1e-5);
            assert_eq!(posed[0][3], 42.);
            assert!(posed[0][0] <= posed[2][0] && posed[1][0] >= posed[2][0]);
            rig.angles.fill(Vec3::ZERO);
            assert!(wrist.distance(Vec3::from_slice(&rig.update().unwrap()[2])) < 1e-5);
        }
    }
    #[test]
    fn partially_weighted_elbow_keeps_its_radius() {
        for is_female in [true, false] {
            let elbow = Rig::new(vec![], 0, is_female).position(4);
            let mut records = vec![[0., 0., 0., 8.], [0., 0., 0., 1.]];
            for offset in [Vec3::Z * 0.04, Vec3::NEG_Z * 0.04, Vec3::X * 0.04] {
                records.extend([
                    (elbow + offset).extend(0.).to_array(),
                    offset.normalize().extend(0.).to_array(),
                ]);
            }
            let mut rig = Rig::new(records, 0, is_female);
            rig.angles[4].x = -110.;
            let mesh = rig.update().unwrap();
            let diameter = Vec3::from_slice(&mesh[2]).distance(Vec3::from_slice(&mesh[4]));
            assert!((diameter - 0.08).abs() < 1e-5);
        }
    }

    #[test]
    fn forearm_twist_keeps_wrist_in_place() {
        for is_female in [false, true] {
            let mut rig = Rig::new(vec![], 0, is_female);
            rig.balance();
            for elbow in [4, 10] {
                let wrist = rig.position(elbow + 1);
                let palm = rig.transforms()[elbow + 1].world.transform_vector3(Vec3::Z);
                rig.angles[elbow].y = 0.;
                assert!(wrist.distance(rig.position(elbow + 1)) < 1e-5);
                assert!(
                    palm.distance(rig.transforms()[elbow + 1].world.transform_vector3(Vec3::Z))
                        > 0.5
                );
            }
        }
    }

    #[test]
    fn presets_respect_limits_ground_feet_and_reset_placement() {
        for is_female in [false, true] {
            let mut records = vec![[0., 0., 0., 8.], [0., 0., 0., 1.]];
            for x in [-0.14, 0.14, 0.15] {
                records.extend([[x, 0., 0., 0.], [0., -1., 0., 0.]]);
            }
            let mut rig = Rig::new(records, 0, is_female);
            let start = rig.position(0);
            for pose in [Rig::seated, Rig::balance, Rig::spear] {
                pose(&mut rig);
                for joint in 0..N {
                    for axis in 0..3 {
                        rig.selected = joint;
                        rig.axis = axis;
                        let (min, max) = rig.range();
                        let value = rig.angles[joint][axis];
                        assert!((min..=max).contains(&value), "{joint} axis {axis}: {value}");
                    }
                }
                assert!(rig.update().unwrap()[0][1].abs() < 1e-5);
                rig.raised_arms();
                assert!(rig.position(0).distance(start) < 1e-5);
            }
        }
    }

    #[test]
    fn limits_allow_recovery_from_exaggerated_pose() {
        let mut rig = Rig::new(vec![], 0, false);
        rig.selected = 7;
        rig.axis = 0;
        rig.set_angle(-30.);
        assert_eq!(rig.angles[7].x, 0.);
        rig.limits = false;
        rig.set_angle(-30.);
        rig.limits = true;
        rig.set_angle(-50.);
        assert_eq!(rig.angles[7].x, -30.);
        rig.set_angle(-12.);
        assert_eq!(rig.angles[7].x, -12.);
        rig.set_angle(160.);
        assert_eq!(rig.angles[7].x, 145.);
    }

    #[test]
    fn inside_of_thigh_follows_hip_through_knee_blend() {
        let src = [
            [0.021, 0.711, -0.041, 0.],
            [0.021, 0.726, -0.037, 0.],
            [0.026, 0.711, -0.041, 0.],
        ];
        let mut records = vec![[0., 0., 0., 8.], [0., 0., 0., 1.]];
        for p in src {
            records.extend([p, [0., 0., 1., 0.]]);
        }
        let mut rig = Rig::new(records, 0, true);
        rig.angles[6].x = -70.;
        let out = rig.update().unwrap();
        let edge = Vec3::from_slice(&out[2]).distance(Vec3::from_slice(&out[4]));
        assert!((edge - 0.01552).abs() < 0.0001);
    }
}
