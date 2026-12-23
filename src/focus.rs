use crate::{App, scene::Figure};
use emath::{Pos2, Rect};
use glam::{Vec3, Vec3Swizzles};

fn mesh_hit(records: &[[f32; 4]], o: Vec3, d: Vec3, mut best: f32) -> f32 {
    let mut cursor = 0;
    while cursor < records.len() {
        let count = records[cursor + 1][3] as usize;
        cursor += 2;
        for tri in records[cursor..cursor + count * 6].chunks_exact(6) {
            let [a, b, c] = [0, 2, 4].map(|i| Vec3::from_slice(&tri[i]));
            let (e, f) = (b - a, c - a);
            let p = d.cross(f);
            let det = e.dot(p);
            if det.abs() < 1e-12 {
                continue;
            }
            let q = (o - a).cross(e);
            let u = (o - a).dot(p) / det;
            let v = d.dot(q) / det;
            let t = f.dot(q) / det;
            if u >= 0. && v >= 0. && u + v <= 1. && t > 0. {
                best = best.min(t);
            }
        }
        cursor += count * 6;
    }
    best
}

impl App {
    pub fn focus_at(&mut self, view: Rect, p: Pos2) -> Option<f32> {
        let camera = self.s.camera;
        let (o, d) = camera.ray(view, p);
        let room = &self.s.room;
        let mut best = room
            .geometry(self.editors[self.s.is_study as usize].shapes())
            .iter()
            .filter_map(|s| s.hit(o, d))
            .fold(f32::INFINITY, f32::min);
        for y in [0., room.wall_height] {
            if y > 0. && (!room.has_ceiling || room.is_outside) {
                continue;
            }
            let t = (y - o.y) / d.y;
            if !(t > 0. && t < best) {
                continue;
            }
            let point = (o + t * d).xz();
            let mut inside = room.outline.is_empty()
                && (!self.s.is_floor_finite || point.abs().cmple(self.s.floor_size * 0.5).all());
            for (a, b) in room.outline.iter().zip(room.outline.iter().cycle().skip(1)) {
                if (a.y > point.y) != (b.y > point.y)
                    && point.x < a.x + (point.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    inside = !inside;
                }
            }
            if inside {
                best = t;
            }
        }
        for figure in self
            .s
            .figures
            .iter()
            .filter(|f| self.s.is_figure_visible && f.is_visible)
        {
            let (_, id) = self
                .r
                .models
                .iter()
                .find(|(name, _)| name == &figure.model)?;
            let records = match id {
                Figure::Local(_) => self.r.rigs.get_mut(id)?.posed_records(figure.pose()),
                Figure::Static(_) => self.r.static_meshes.get(id)?.as_ref(),
            };
            best = mesh_hit(
                records,
                (o - figure.position) / figure.scale,
                d,
                best / figure.scale,
            ) * figure.scale;
        }
        let depth = camera.focus_depth(d, best);
        (0.001..=10000.).contains(&depth).then_some(depth)
    }
}

#[cfg(feature = "native")]
#[test]
fn physical_camera_focus_surface_and_miss() {
    let mut a = App::new().unwrap();
    let view = Rect::from_min_size(Pos2::ZERO, emath::vec2(900., 600.));
    let depth = a.focus_at(view, view.center()).unwrap();
    assert!((3.5..4.5).contains(&depth), "{depth}");
    assert_eq!(a.focus_at(view, view.left_top()), None);
}
