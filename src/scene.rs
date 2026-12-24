pub const STANDING_METRES: f32 = 1.90;
pub const CM_PER_UNIT: f64 = 190. / 2.12_f32 as f64;
pub const METRES_PER_UNIT: f32 = CM_PER_UNIT as f32 / 100.;
use crate::material::Material;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_settings() {
        for depth in [0, 1, 2, 8] {
            let s = Scene {
                depth,
                ..Default::default()
            };
            assert_eq!(s.preview([0, 0], true), ([1, 1], depth.min(1)));
            assert_eq!(s.preview([1920, 1080], true), ([960, 540], depth.min(1)));
            assert_eq!(s.preview([1920, 1080], false), ([1920, 1080], depth));
        }
    }
}
#[derive(PartialEq, Eq, Hash, Clone, Copy)]
pub enum Figure {
    Local(u32),
    Static(u32),
}
pub const MAX_SAMPLE_POWER: u32 = 12;

fn default_samples() -> u32 {
    128
}

pub const CAUSTIC_SIZES: [u32; 7] = [2, 4, 8, 12, 16, 20, 24];

fn default_caustic_size() -> u32 {
    12
}

pub const MAX_FIGURES: usize = 8;

#[derive(PartialEq, Clone, serde::Serialize, serde::Deserialize)]
pub struct Mannequin {
    pub model: String,
    pub position: glam::Vec3,
    pub scale: f32,
    pub is_visible: bool,
    #[serde(default = "legacy_free_placement")]
    pub is_ground_ignored: bool,
    pub poses: std::collections::BTreeMap<String, crate::rig::Pose>,
}
// Existing projects allowed moving figures below the floor without restriction.
fn legacy_free_placement() -> bool {
    true
}

impl Mannequin {
    pub fn new(model: &str) -> Self {
        Self {
            model: model.to_owned(),
            position: glam::Vec3::ZERO,
            scale: 1.,
            is_visible: true,
            is_ground_ignored: false,
            poses: std::collections::BTreeMap::from([(model.to_owned(), Default::default())]),
        }
    }
    pub fn constrain_ground(&mut self, rig: Option<&mut crate::rig::Rig>) {
        if self.is_ground_ignored {
            return;
        }
        let bottom = rig.map_or(0., |r| r.posed_records(self.pose())[0][1]);
        self.position.y = self.position.y.max(-bottom * self.scale);
    }
    pub fn resize(&mut self, scale: f32, rig: Option<&mut crate::rig::Rig>) {
        let scale = scale.clamp(0.1, 3.);
        if self.scale == scale {
            return;
        }
        if !self.is_ground_ignored {
            let bottom = rig.map_or(0., |r| r.posed_records(self.pose())[0][1]);
            self.position.y = (self.position.y + bottom * self.scale).max(0.) - bottom * scale;
        }
        self.scale = scale;
    }
    pub fn center(&self) -> glam::Vec3 {
        self.position + (glam::Vec3::Y + self.pose().translation) * self.scale
    }
    pub fn pose(&self) -> &crate::rig::Pose {
        &self.poses[&self.model]
    }
    pub fn pose_mut(&mut self) -> &mut crate::rig::Pose {
        self.poses.get_mut(&self.model).unwrap()
    }
    pub fn select(&mut self, model: &str) {
        self.model = model.to_owned();
        self.poses.entry(self.model.clone()).or_default();
    }
}
#[derive(PartialEq, Clone, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    #[serde(skip)]
    pub is_builder_view: bool,
    #[serde(default)]
    pub room: crate::room::Room,
    #[serde(default)]
    pub figures: Vec<Mannequin>,
    #[serde(default)]
    pub figure_position: glam::Vec3,
    #[serde(default = "static_materials")]
    pub static_materials: [Material; 2],
    #[serde(default = "Material::original_floor")]
    pub floor: Material,
    #[serde(default)]
    pub is_floor_finite: bool,
    #[serde(default = "default_floor_size")]
    pub floor_size: glam::Vec2,
    #[serde(default)]
    pub display: crate::display::Display,
    pub camera: crate::camera::Camera,
    pub is_greyscale: bool,
    pub lighting: crate::lighting::Lighting,
    pub is_study: bool,
    pub is_figure_visible: bool,
    pub is_optical: bool,
    #[serde(default = "crate::material::glass_index")]
    pub demo_ior: f32,
    #[serde(default = "default_caustic_size")]
    pub caustic_size: u32,
    #[serde(default = "default_samples")]
    pub samples: u32,
    pub depth: u32,
}
pub const FLOOR_RANGE: std::ops::RangeInclusive<f32> = 0.1..=100.;
fn default_floor_size() -> glam::Vec2 {
    glam::Vec2::splat(4.)
}
fn static_materials() -> [Material; 2] {
    [Material::FIGURE; 2]
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            is_builder_view: false,
            room: Default::default(),
            floor: Material::FLOOR,
            is_floor_finite: false,
            floor_size: default_floor_size(),
            static_materials: static_materials(),
            figure_position: glam::Vec3::ZERO,
            display: Default::default(),
            camera: Default::default(),
            is_greyscale: false,
            lighting: Default::default(),
            is_study: false,
            is_figure_visible: true,
            figures: Vec::new(),
            is_optical: false,
            demo_ior: crate::material::glass_index(),
            caustic_size: default_caustic_size(),
            samples: default_samples(),
            depth: 2,
        }
    }
}
impl Scene {
    pub fn visible_scene(&self) -> Self {
        let mut scene = self.clone();
        scene
            .figures
            .retain(|f| self.is_figure_visible && f.is_visible);
        scene
    }
    pub fn new_studio() -> Self {
        let mut scene = Self {
            floor_size: glam::Vec2::splat(4. / METRES_PER_UNIT),
            camera: crate::camera::Camera {
                lens: Some(Default::default()),
                ..Default::default()
            },
            display: crate::display::Display {
                is_auto: true,
                shutter_seconds: crate::display::Display::DAYLIGHT_SECONDS,
                ..Default::default()
            },
            ..Default::default()
        };
        scene.lighting.sun.intensity = 100_000.;
        // The bundled Desert panorama integrates to 3.876 lx on a horizontal plane at unit scale.
        scene.lighting.sky.intensity = 20_000. / 3.876;
        scene.room.toggle_floor(scene.floor_size);
        scene
    }

    pub fn same_render(&self, other: &Self) -> bool {
        if self == other {
            return true;
        }
        let mut previous = self.clone();
        previous.display = other.display;
        previous.is_greyscale = other.is_greyscale;
        previous.camera.orbit_point = other.camera.orbit_point;
        previous.camera.is_orbit_selection = other.camera.is_orbit_selection;
        if let (Some(a), Some(b)) = (&mut previous.camera.lens, other.camera.lens)
            && (other.camera.is_ortho || (!a.is_enabled && !b.is_enabled))
        {
            a.focus_m = b.focus_m;
            a.aperture = b.aperture;
        }
        previous.samples = other.samples;
        for (figure, next) in previous.figures.iter_mut().zip(&other.figures) {
            figure.is_ground_ignored = next.is_ground_ignored;
            for (name, pose) in &mut figure.poses {
                if let Some(next_pose) = next.poses.get(name) {
                    pose.limits = next_pose.limits;
                }
            }
        }
        previous == *other
    }

    pub fn preview(&self, size: [u32; 2], moving: bool) -> ([u32; 2], u32) {
        if moving {
            (size.map(|x| (x / 2).max(1)), self.depth.min(1))
        } else {
            (size.map(|x| x.max(1)), self.depth)
        }
    }
}

#[test]
fn posed_mesh_stays_above_ground_when_placed_and_resized() {
    for mut rig in crate::models::test_rigs() {
        let mut figure = Mannequin::new("model");
        figure.pose_mut().translation.y = -0.45;
        let bounds = |f: &Mannequin, rig: &mut crate::rig::Rig| {
            let mesh = rig.posed_records(f.pose());
            (
                f.position.y + mesh[0][1] * f.scale,
                (mesh[1][1] - mesh[0][1]) * f.scale * METRES_PER_UNIT,
            )
        };
        figure.constrain_ground(Some(&mut rig));
        for scale in [1., 0.75, 1.5] {
            figure.resize(scale, Some(&mut rig));
            let (bottom, height) = bounds(&figure, &mut rig);
            assert!(bottom.abs() < 1e-5);
            assert!((height - 1.90 * scale).abs() < 1e-4, "{height}");
        }
        figure.position.y += 0.25;
        figure.constrain_ground(Some(&mut rig));
        assert!((bounds(&figure, &mut rig).0 - 0.25).abs() < 1e-5);
        figure.is_ground_ignored = true;
        figure.position.y = 0.;
        figure.constrain_ground(Some(&mut rig));
        assert!(bounds(&figure, &mut rig).0 < 0.);
    }
}

#[test]
fn hiding_a_figure_filters_only_the_render_copy() {
    let mut scene = Scene::new_studio();
    scene.figures = vec![Mannequin::new("BodyChan"), Mannequin::new("BodyKun")];
    scene.figures[0].is_visible = false;
    let visible = scene.visible_scene();
    assert_eq!(visible.figures.len(), 1);
    assert_eq!(visible.figures[0].model, "BodyKun");
    assert_eq!(scene.figures.len(), 2);
}

#[test]
fn physical_camera_invalidation() {
    let mut s = Scene::new_studio();
    for is_enabled in [true, false] {
        s.camera.lens.as_mut().unwrap().is_enabled = is_enabled;
        let mut next = s.clone();
        next.display.stops = 1.;
        assert!(s.same_render(&next));
        next.camera.lens.as_mut().unwrap().focus_m = 2.;
        assert_eq!(s.same_render(&next), !is_enabled);
        next.camera.lens.as_mut().unwrap().focal_mm = 85.;
        assert!(!s.same_render(&next));
    }
}
