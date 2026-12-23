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

// Match study.wgsl slab intersections, including rays starting between the caps.
fn slab_hit(outline: &[glam::Vec2], bottom: f32, o: Vec3, d: Vec3, mut best: f32) -> f32 {
    let top = bottom + crate::room::THICKNESS;
    let edges = outline.iter().zip(outline.iter().cycle().skip(1));
    if d.y.abs() > 1e-7 {
        let between = o.y > bottom && o.y < top;
        let y = if (d.y < 0.) != between { top } else { bottom };
        let t = (y - o.y) / d.y;
        if t > 0.0001 && t < best {
            let p = (o + t * d).xz();
            let mut inside = outline.is_empty();
            for (a, b) in edges.clone() {
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    inside = !inside;
                }
            }
            if inside {
                best = t;
            }
        }
    }
    for (a, b) in edges {
        let edge = *b - *a;
        let normal = edge.perp();
        let den = d.xz().dot(normal);
        if den.abs() <= 1e-7 {
            continue;
        }
        let t = (*a - o.xz()).dot(normal) / den;
        let hit = o + t * d;
        if t > 0.0001
            && t < best
            && (bottom..=top).contains(&hit.y)
            && (0.0..=edge.length_squared()).contains(&(hit.xz() - *a).dot(edge))
        {
            best = t;
        }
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
        let corners = crate::room::floor_corners(self.s.floor_size);
        let outline = if room.outline.is_empty() && self.s.is_floor_finite {
            &corners[..]
        } else {
            &room.outline
        };
        best = slab_hit(outline, -crate::room::THICKNESS, o, d, best);
        if room.has_ceiling && !room.is_outside {
            best = slab_hit(outline, room.wall_height, o, d, best);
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

#[cfg(feature = "native")]
#[test]
fn physical_camera_focus_slab_faces() {
    let mut app = App::new().unwrap();
    app.s.is_figure_visible = false;
    app.s.room.has_ceiling = true;
    let view = Rect::from_min_size(Pos2::ZERO, emath::vec2(900., 600.));
    let h = app.s.room.wall_height;
    let thickness = crate::room::THICKNESS;
    for finite in [false, true] {
        if finite {
            app.s.room.outline.clear();
            app.s.is_floor_finite = true;
            app.s.floor_size = glam::Vec2::splat(4.);
        }
        let edge = if finite {
            2.
        } else {
            2. / crate::scene::METRES_PER_UNIT
        };
        for (y, z, pitch, t) in [
            (-1. - thickness, 0., 1., 1. / 1_f32.sin()),
            (h + thickness + 1., 0., -1., 1. / 1_f32.sin()),
            (-thickness / 2., edge + 1., 0., 1.),
            (h + thickness / 2., edge + 1., 0., 1.),
        ] {
            app.s.camera.position = Vec3::new(0., y, z);
            app.s.camera.pitch = pitch;
            let hit = app.focus_at(view, view.center()).unwrap();
            assert!(
                (hit - t * crate::scene::METRES_PER_UNIT).abs() < 1e-4,
                "{y} {hit}"
            );
        }
    }
}
