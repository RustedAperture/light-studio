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
#[derive(PartialEq, Eq, Hash, Clone, Copy, Default)]
pub enum Figure {
    #[default]
    BaseMesh,
    Local(u32),
    Static(u32, usize),
}
#[derive(PartialEq, Clone, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub figure_position: glam::Vec3,
    #[serde(default = "static_materials")]
    pub static_materials: [Material; 2],
    #[serde(default = "Material::original_floor")]
    pub floor: Material,
    #[serde(default = "Material::original_figure")]
    pub base_mesh: Material,
    pub camera: crate::camera::Camera,
    pub is_greyscale: bool,
    pub lighting: crate::lighting::Lighting,
    pub is_study: bool,
    pub is_figure_visible: bool,
    #[serde(skip)]
    pub figure: Figure,
    pub is_optical: bool,
    #[serde(default = "crate::material::glass_index")]
    pub demo_ior: f32,
    pub depth: u32,
}
fn static_materials() -> [Material; 2] {
    [Material::FIGURE; 2]
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            floor: Material::FLOOR,
            static_materials: static_materials(),
            figure_position: glam::Vec3::ZERO,
            base_mesh: Material::FIGURE,
            camera: Default::default(),
            is_greyscale: false,
            lighting: Default::default(),
            is_study: false,
            is_figure_visible: true,
            figure: Figure::BaseMesh,
            is_optical: false,
            demo_ior: crate::material::glass_index(),
            depth: 2,
        }
    }
}
impl Scene {
    pub fn preview(&self, size: [u32; 2], moving: bool) -> ([u32; 2], u32) {
        if moving {
            (size.map(|x| (x / 2).max(1)), self.depth.min(1))
        } else {
            (size.map(|x| x.max(1)), self.depth)
        }
    }
}
