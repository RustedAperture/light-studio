#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_drag() {
        let mut s = Scene::default();
        let x = s.x;
        s.drag_spot(0.1, -0.1);
        assert_eq!(s.x, x + 0.1);
        assert!(s.y < Scene::default().y);
    }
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
    BaseMesh,
    Local(u32),
}
#[derive(PartialEq, Clone, Copy)]
pub struct Scene {
    pub camera: crate::camera::Camera,
    pub is_greyscale: bool,
    pub x: f32,
    pub y: f32,
    pub is_study: bool,
    pub is_figure_visible: bool,
    pub figure: Figure,
    pub is_optical: bool,
    pub depth: u32,
    pub sun: f32,
    pub sky: f32,
    pub spot: f32,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            camera: Default::default(),
            is_greyscale: false,
            x: 0.31,
            y: 0.14,
            is_study: false,
            is_figure_visible: true,
            figure: Figure::BaseMesh,
            is_optical: false,
            depth: 2,
            sun: 0.55,
            sky: 0.16,
            spot: 1.0,
        }
    }
}
impl Scene {
    pub fn drag_spot(&mut self, dx: f32, dy: f32) {
        self.x = (self.x + dx).clamp(-0.65, 0.65);
        self.y = (self.y + dy).clamp(0.04, 0.92);
    }
    pub fn preview(self, size: [u32; 2], moving: bool) -> ([u32; 2], u32) {
        if moving {
            (size.map(|x| (x / 2).max(1)), self.depth.min(1))
        } else {
            (size.map(|x| x.max(1)), self.depth)
        }
    }
}
