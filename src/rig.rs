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

pub struct Rig {
    pivots: [Vec3; N],
    pub angles: [Vec3; N],
    pub limits: bool,
    pub selected: usize,
    pub axis: usize,
    pub editing: bool,
    original: Vec<Record>,
    posed: Vec<Record>,
    offset: usize,
    applied: [Vec3; N],
}

fn blend(x: f32, center: f32, width: f32) -> f32 {
    let t = ((x - center) / width * 0.5 + 0.5).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Rig {
    pub fn new(mut records: Vec<Record>, offset: usize, female: bool) -> Self {
        let (neck, shoulder, elbow, wrist, hip, knee, ankle) = if female {
            (
                vec3(0., 1.843, -0.033),
                vec3(0.176, 1.717, -0.045),
                vec3(0.218, 1.39, -0.073),
                vec3(0.27, 1.15, -0.01),
                vec3(0.095, 1.175, -0.02),
                vec3(0.092, 0.63, -0.034),
                vec3(0.065, 0.12, -0.052),
            )
        } else {
            (
                vec3(0., 1.825, -0.018),
                vec3(0.23, 1.632, -0.055),
                vec3(0.29, 1.33, -0.09),
                vec3(0.325, 1.1, -0.03),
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
        smooth_shoulders(&mut records, elbow.y);
        Self {
            pivots,
            angles: [Vec3::ZERO; N],
            limits: true,
            selected: 3,
            axis: 2,
            editing: false,
            posed: records.clone(),
            original: records,
            offset,
            applied: [Vec3::ZERO; N],
        }
    }
    pub fn range(&self) -> (f32, f32) {
        if !self.limits {
            return (-180., 180.);
        }
        let [(x1, x2), (y1, y2), (z1, z2)] = match self.selected {
            0 => [(0., 0.), (-180., 180.), (0., 0.)],
            1 => [(-25., 55.), (-50., 50.), (-35., 35.)],
            2 => [(-50., 50.), (-80., 80.), (-40., 40.)],
            3 | 9 => [(-165., 55.), (-80., 80.), (-15., 165.)],
            4 | 10 => [(-145., 0.), (-80., 80.), (0., 0.)],
            5 | 11 => [(-70., 70.), (-25., 25.), (-40., 40.)],
            6 | 12 => [(-110., 30.), (-45., 45.), (-15., 55.)],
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
    pub fn transforms(&self) -> [Affine3A; N] {
        let mut out = [Affine3A::IDENTITY; N];
        for i in 0..N {
            let a = self.angles[i] * std::f32::consts::PI / 180.;
            let q = Quat::from_euler(EulerRot::ZXY, a.z, a.x, a.y);
            let p = self.pivots[i];
            out[i] = out[PARENT[i]] * Affine3A::from_rotation_translation(q, p - q * p);
        }
        out
    }
    pub fn position(&self, i: usize) -> Vec3 {
        self.transforms()[i].transform_point3(self.pivots[i])
    }
    pub fn update(&mut self) -> Option<&[Record]> {
        if self.applied == self.angles {
            return None;
        }
        let transforms = self.transforms();
        refit(0, self.offset, &self.original, &mut self.posed, &transforms);
        self.applied = self.angles;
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
    if y > j[2].y - 0.052 {
        return (2, blend(y, j[2].y, 0.052));
    }
    if y > j[4].y + 0.085 {
        let pit = if female { 1.54 } else { 1.46 };
        let shoulder = blend(y, pit + 0.095, 0.12);
        let seam = split + (j[3].x - 0.018 - split) * shoulder;
        let width = 0.009 + 0.051 * blend(y, pit + 0.05, 0.1);
        return (side + 3, blend(x, seam, width));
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
fn smooth_shoulders(records: &mut [Record], elbow_y: f32) {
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
                if !matches!(records[k][3] as usize, 3 | 9) {
                    return None;
                }
                let key = records[k].map(f32::to_bits);
                let id = *indices.entry(key).or_insert_with(|| {
                    weights.push(records[k + 1][3]);
                    weights.len() - 1
                });
                corners.push((k + 1, id));
                Some(id)
            });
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
    for (k, id) in corners {
        let strength = blend(records[k - 1][1], elbow_y + 0.14, 0.05);
        records[k][3] += (weights[id] - records[k][3]) * strength;
    }
}

fn refit(
    index: usize,
    offset: usize,
    rest: &[Record],
    out: &mut [Record],
    bones: &[Affine3A; N],
) -> (Vec3, Vec3) {
    let count = rest[index + 1][3] as usize;
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    if count == 0 {
        let left = index + 2;
        let right = rest[left][3] as usize - offset;
        for child in [left, right] {
            let (a, b) = refit(child, offset, rest, out, bones);
            lo = lo.min(a);
            hi = hi.max(b);
        }
    } else {
        for i in (index + 2..index + 2 + 6 * count).step_by(2) {
            let j = rest[i][3] as usize;
            let w = rest[i + 1][3];
            let a = bones[PARENT[j]];
            let b = bones[j];
            let p = Vec3::from_slice(&rest[i]);
            let n = Vec3::from_slice(&rest[i + 1]);
            let point = a.transform_point3(p).lerp(b.transform_point3(p), w);
            let normal = a
                .transform_vector3(n)
                .lerp(b.transform_vector3(n), w)
                .normalize_or(n);
            out[i] = point.extend(0.).to_array();
            out[i + 1] = normal.extend(0.).to_array();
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
            let expected =
                shoulder + Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * (bent - shoulder);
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
