pub(crate) mod bvh;
use crate::material::Material;
pub(crate) mod fbx;
mod human;
use glam::{Vec3, vec3};
type Record = [f32; 4];
const N: usize = 15;
pub(crate) const PARENT: [usize; N] = [0, 0, 1, 1, 3, 4, 0, 6, 7, 1, 9, 10, 0, 12, 13];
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

fn rest_angle(i: usize) -> Vec3 {
    match i {
        3 => Vec3::Z * 90.,
        9 => Vec3::Z * -90.,
        _ => Vec3::ZERO,
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedRig {
    pub human: std::sync::Arc<str>,
    #[serde(flatten)]
    pub pose: Pose,
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Pose {
    #[serde(default = "Material::original_figure")]
    pub material: Material,
    pub angles: [Vec3; N],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<Vec3>,
    pub translation: Vec3,
    pub limits: bool,
}
impl Default for Pose {
    fn default() -> Self {
        Self {
            material: Material::FIGURE,
            angles: std::array::from_fn(rest_angle),
            bones: vec![],
            translation: Vec3::ZERO,
            limits: true,
        }
    }
}
impl Pose {
    pub fn angle(&self, i: usize) -> Vec3 {
        if i < N {
            self.angles[i]
        } else {
            self.bones.get(i - N).copied().unwrap_or_default()
        }
    }
    pub fn editable_range(&self, joint: usize, axis: usize) -> [f32; 2] {
        // Re-enabling limits must still let an exaggerated pose move back into range.
        let (lo, hi) = self.range(joint, axis);
        let old = self.angle(joint)[axis];
        [lo.min(old), hi.max(old)]
    }
    fn range(&self, joint: usize, axis: usize) -> (f32, f32) {
        if !self.limits || joint >= N {
            return (-180., 180.);
        }
        if matches!(joint, 5 | 11) && axis != 1 {
            // Limit combined wrist flexion and sideways bend without
            // restricting either motion when the other is neutral.
            let (range, other) = if axis == 0 {
                (25., self.angles[joint].z / 75.)
            } else {
                (75., self.angles[joint].x / 25.)
            };
            let extent = range * (1. - other.powi(4)).max(0.).sqrt().sqrt();
            return (-extent, extent);
        }
        let [(x1, x2), (y1, y2), (z1, z2)] = match joint {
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
        match axis {
            0 => (x1, x2),
            1 => (y1, y2),
            _ if joint >= 9 => (-z2, -z1),
            _ => (z1, z2),
        }
    }
    pub fn is_valid(&self) -> bool {
        self.bones.len() <= 4096
            && self.material.is_valid()
            && self.translation.is_finite()
            && self
                .angles
                .iter()
                .chain(&self.bones)
                .all(|v| v.is_finite() && v.abs().max_element() <= 180.)
    }
}

#[derive(Clone)]
pub struct Rig {
    pub material: Material,
    pivots: [Vec3; N],
    pub angles: [Vec3; N],
    pub limits: bool,
    bones: Vec<Vec3>,
    applied_bones: Vec<Vec3>,
    pub selected: usize,
    pub axis: usize,
    #[cfg(feature = "legacy")]
    pub editing: bool,
    surface: human::Human,
    is_female: bool,
    original: Vec<Record>,
    posed: Vec<Record>,
    offset: usize,
    applied: [Vec3; N],
    translation: Vec3,
    applied_translation: Vec3,
}

impl Rig {
    pub fn snapshot(&self) -> SavedRig {
        SavedRig {
            human: self.surface.asset.clone(),
            pose: self.pose(),
        }
    }
    pub fn pose(&self) -> Pose {
        Pose {
            material: self.material,
            angles: self.angles,
            bones: self.bones.clone(),
            translation: self.translation,
            limits: self.limits,
        }
    }
    pub fn restore(&mut self, state: &Pose) {
        self.material = state.material;
        self.angles = state.angles;
        for (i, a) in self.bones.iter_mut().enumerate() {
            *a = state.angle(N + i);
        }
        self.translation = state.translation;
        self.limits = state.limits;
    }

    fn from_surface(
        records: Vec<Record>,
        offset: usize,
        is_female: bool,
        pivots: [Vec3; N],
        surface: human::Human,
    ) -> Self {
        let angles = std::array::from_fn(rest_angle);
        Self {
            material: Material::FIGURE,
            bones: vec![Vec3::ZERO; surface.imported.as_ref().map_or(0, |s| s.joints.len())],
            applied_bones: vec![],
            surface,
            is_female,
            pivots,
            angles,
            limits: true,
            selected: 3,
            axis: 2,
            #[cfg(feature = "legacy")]
            editing: false,
            posed: records.clone(),
            original: records,
            offset,
            applied: angles,
            translation: Vec3::ZERO,
            applied_translation: Vec3::ZERO,
        }
    }
    pub fn posed_records(&mut self, pose: &Pose) -> &[Record] {
        self.restore(pose);
        self.update();
        &self.posed
    }
    pub fn records(&self) -> &[Record] {
        &self.original
    }
    pub fn reset_joint(&mut self, i: usize) {
        if i < N {
            self.angles[i] = rest_angle(i);
        } else if let Some(a) = self.bones.get_mut(i - N) {
            *a = Vec3::ZERO;
        }
    }
    pub fn reset_pose(&mut self) {
        self.translation = Vec3::ZERO;
        self.bones.fill(Vec3::ZERO);
        for i in 0..N {
            self.reset_joint(i);
        }
    }
    pub fn seated(&mut self) {
        let (hip, angles) = if self.is_female {
            (
                vec3(0.158, 0.7739, -0.3718),
                [
                    vec3(-4.5, -57.0, 0.0),
                    vec3(27.1, 25.9, -26.6),
                    vec3(-25.1, 1.3, 9.4),
                    vec3(-59.0, -79.0, -15.0),
                    vec3(-7.4, 18.4, 0.0),
                    vec3(-3.0, -10.5, 8.6),
                    vec3(-67.9, -15.3, -15.0),
                    vec3(62.6, 0.0, 0.0),
                    vec3(-14.3, 2.6, -2.2),
                    vec3(-110.0, 26.0, -11.5),
                    vec3(-128.8, 29.6, 0.0),
                    vec3(8.7, -3.8, -38.3),
                    vec3(-130.0, -45.0, -19.2),
                    vec3(98.3, 0.0, 0.0),
                    vec3(9.6, -20.0, -20.0),
                ],
            )
        } else {
            (
                vec3(0.189, 0.7761, -0.3721),
                [
                    vec3(0.0, -54.5, 0.0),
                    vec3(29.8, 18.6, -23.7),
                    vec3(-23.9, 1.7, 27.4),
                    vec3(-57.9, -79.0, -11.0),
                    vec3(-15.1, 8.1, 0.0),
                    vec3(4.8, -4.2, 28.4),
                    vec3(-69.2, -3.4, -15.0),
                    vec3(59.4, 0.0, 0.0),
                    vec3(9.8, -20.0, 12.2),
                    vec3(-102.8, 27.5, -13.5),
                    vec3(-131.4, 50.3, 0.0),
                    vec3(11.3, 0.4, -36.7),
                    vec3(-130.0, -45.0, -2.4),
                    vec3(101.9, 0.0, 0.0),
                    vec3(20.6, -20.0, -20.0),
                ],
            )
        };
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
        self.translation.y -= self
            .surface
            .pose(&self.pivots, &self.angles, self.translation);
    }
    pub fn set_angle(&mut self, angle: f32) {
        let [lo, hi] = self.pose().editable_range(self.selected, self.axis);
        let value = angle.clamp(lo, hi);
        if self.selected < N {
            self.angles[self.selected][self.axis] = value;
        } else if let Some(a) = self.bones.get_mut(self.selected - N) {
            a[self.axis] = value;
        }
    }
    pub fn rotation_axes(&self) -> [Vec3; 3] {
        let i = self.selected;
        if let Some(s) = &self.surface.imported {
            let orientation = |angles: &[Vec3]| {
                let t = s.transforms(angles, self.angles[0], self.translation)[i - N];
                glam::Quat::from_mat3a(&t.matrix3)
            };
            let start = orientation(&self.bones);
            return std::array::from_fn(|axis| {
                let mut angles = self.bones.clone();
                angles[i - N][axis] += 1.;
                let change = orientation(&angles) * start.inverse();
                (change.xyz() * change.w.signum()).normalize()
            });
        }
        // The shoulder, elbow and wrist have different bind frames. Derive each
        // axis from the same joint transform that actually moves the mesh.
        let orientation = |angles: &[Vec3; N]| {
            let joint = self
                .surface
                .transforms(&self.pivots, angles, self.translation)[i];
            glam::Quat::from_mat3a(&joint.matrix3)
        };
        let start = orientation(&self.angles);
        std::array::from_fn(|axis| {
            let mut angles = self.angles;
            angles[i][axis] += 1.;
            let change = orientation(&angles) * start.inverse();
            (change.xyz() * change.w.signum()).normalize()
        })
    }

    #[cfg(any(test, feature = "legacy"))]
    pub fn position(&self, i: usize) -> Vec3 {
        if let Some(s) = &self.surface.imported {
            let Some(j) = i.checked_sub(N).and_then(|k| s.joints.get(k)) else {
                return self.translation;
            };
            return s.transforms(&self.bones, self.angles[0], self.translation)[i - N]
                .transform_point3(j.pivot);
        }
        self.surface
            .transforms(&self.pivots, &self.angles, self.translation)[i]
            .transform_point3(self.pivots[i])
    }
    pub fn update(&mut self) -> Option<&[Record]> {
        if self.applied_bones == self.bones
            && self.applied == self.angles
            && self.applied_translation == self.translation
        {
            return None;
        }
        if let Some(s) = &self.surface.imported {
            let transforms = s.transforms(&self.bones, self.angles[0], self.translation);
            refit(0, self.offset, &self.original, &mut self.posed, &|i| {
                s.deform(&transforms, self.original[i], self.original[i + 1])
            });
            self.applied_bones.clone_from(&self.bones);
        } else {
            self.surface
                .pose(&self.pivots, &self.angles, self.translation);
            refit(0, self.offset, &self.original, &mut self.posed, &|i| {
                self.surface.posed[self.original[i][3] as usize]
            });
        }
        self.applied = self.angles;
        self.applied_translation = self.translation;
        Some(&self.posed)
    }
}

pub(crate) fn static_transform(rest: &[Record], offset: usize, angles: Vec3) -> glam::Affine3A {
    if angles == Vec3::ZERO {
        return glam::Affine3A::IDENTITY;
    }
    let a = angles * (std::f32::consts::PI / 180.);
    let rotation = glam::Quat::from_euler(glam::EulerRot::YXZ, a.y, a.x, a.z);
    let center = Vec3::Y * 1.06;
    let mut translation = -(rotation * center);
    // Static figure positions track the lowest vertex after a tilt.
    let up = rotation.inverse() * Vec3::Y;
    let mut bottom = f32::INFINITY;
    let mut i = 0;
    while i < rest.len() {
        let low = Vec3::from_slice(&rest[i]);
        let high = Vec3::from_slice(&rest[i + 1]);
        if up.dot(Vec3::select(up.cmplt(Vec3::ZERO), high, low)) >= bottom {
            i = rest[i][3] as usize - offset;
            continue;
        }
        let end = i + 2 + 6 * rest[i + 1][3] as usize;
        for row in rest[i + 2..end].iter().step_by(2) {
            bottom = bottom.min(up.dot(Vec3::from_slice(row)));
        }
        i = end;
    }
    translation.y = -bottom;
    glam::Affine3A::from_rotation_translation(rotation, translation)
}

pub fn rotate_static(rest: &[Record], offset: usize, angles: Vec3) -> Vec<Record> {
    let transform = static_transform(rest, offset, angles);
    let mut out = vec![[0.; 4]; rest.len()];
    refit(0, offset, rest, &mut out, &|i| {
        (
            transform.transform_point3(Vec3::from_slice(&rest[i])),
            transform.transform_vector3(Vec3::from_slice(&rest[i + 1])),
        )
    });
    out
}

fn refit(
    index: usize,
    offset: usize,
    rest: &[Record],
    out: &mut [Record],
    pose: &impl Fn(usize) -> (Vec3, Vec3),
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
            let (point, normal) = pose(i);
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
    fn forearm_twist_keeps_wrist_in_place() {
        for mut rig in crate::models::test_rigs() {
            rig.balance();
            for elbow in [4, 10] {
                let wrist = rig.position(elbow + 1);
                let palm = rig
                    .surface
                    .transforms(&rig.pivots, &rig.angles, rig.translation)[elbow + 1]
                    .transform_vector3(Vec3::Z);
                rig.angles[elbow].y = 0.;
                assert!(wrist.distance(rig.position(elbow + 1)) < 1e-5);
                assert!(
                    palm.distance(
                        rig.surface
                            .transforms(&rig.pivots, &rig.angles, rig.translation)[elbow + 1]
                            .transform_vector3(Vec3::Z)
                    ) > 0.5
                );
            }
        }
    }

    #[test]
    fn presets_respect_limits_ground_feet_and_reset_placement() {
        for mut rig in crate::models::test_rigs() {
            let start = rig.position(0);
            for pose in [Rig::seated, Rig::balance, Rig::spear] {
                pose(&mut rig);
                for joint in 0..N {
                    for axis in 0..3 {
                        let (min, max) = rig.pose().range(joint, axis);
                        let value = rig.angles[joint][axis];
                        assert!((min..=max).contains(&value), "{joint} axis {axis}: {value}");
                    }
                }
                assert!(rig.update().unwrap()[0][1].abs() < 1e-5);
                rig.reset_pose();
                assert!(rig.position(0).distance(start) < 1e-5);
            }
        }
    }

    #[test]
    fn wrist_limits_reduce_sideways_motion_at_full_flexion() {
        let mut rig = crate::models::test_rigs().next().unwrap();
        for joint in [5, 11] {
            rig.selected = joint;
            rig.axis = 2;
            rig.set_angle(75.);
            rig.axis = 0;
            rig.set_angle(25.);
            assert_eq!(rig.angles[joint].x, 0.);
            rig.axis = 2;
            rig.set_angle(0.);
            rig.axis = 0;
            rig.set_angle(25.);
            assert_eq!(rig.angles[joint].x, 25.);
        }
    }
    #[test]
    fn editable_axes_follow_joint_limits_and_allow_a_locked_axis_to_return_to_neutral() {
        let mut pose = Pose::default();
        assert_eq!(pose.editable_range(7, 0), [0., 145.]);
        assert_eq!(pose.editable_range(7, 1), [0., 0.]);
        pose.limits = false;
        assert_eq!(pose.editable_range(7, 1), [-180., 180.]);
        pose.angles[7].y = -15.;
        pose.limits = true;
        assert_eq!(pose.editable_range(7, 1), [-15., 0.]);
        pose.angles[5].z = 75.;
        assert_eq!(pose.editable_range(5, 0), [0., 0.]);
    }
    #[test]
    fn limits_allow_recovery_from_exaggerated_pose() {
        let mut rig = crate::models::test_rigs().next().unwrap();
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
}
