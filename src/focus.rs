use crate::{App, scene::Figure};
use emath::{Pos2, Rect};
use glam::{Vec3, Vec3Swizzles};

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
    #[cfg(feature = "native")]
    pub fn orbit_target(&mut self, view: Rect) -> Vec3 {
        let camera = self.s.camera;
        if let Some(point) = camera.orbit_point {
            return point;
        }
        if camera.is_orbit_selection {
            return self.orbit_selection();
        }
        let (origin, ray) = camera.ray(view, view.center());
        let distance = self
            .surface_distance(view, view.center())
            .filter(|t| *t > 0.001)
            .unwrap_or_else(|| {
                let depth = (self.orbit_selection() - origin).dot(ray);
                if depth > 0.01 { depth } else { 5. }
            });
        origin + ray * distance
    }

    fn surface_distance(&mut self, view: Rect, p: Pos2) -> Option<f32> {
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
            let origin = (o - figure.position) / figure.scale;
            let hit = match *id {
                Figure::Local(offset) => crate::rig::bvh::hit_mesh(
                    self.r.rigs.get_mut(id)?.posed_records(figure.pose()),
                    offset as usize,
                    origin,
                    d,
                ),
                Figure::Static(offset) => crate::rig::bvh::hit_static(
                    self.r.static_meshes.get(id)?,
                    offset as usize,
                    figure.pose().angles[0],
                    origin,
                    d,
                ),
            };
            if let Some(t) = hit {
                best = best.min(t * figure.scale);
            }
        }
        best.is_finite().then_some(best)
    }
    pub fn focus_at(&mut self, view: Rect, p: Pos2) -> Option<f32> {
        let camera = self.s.camera;
        let (_, d) = camera.ray(view, p);
        let best = self.surface_distance(view, p)?;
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

#[cfg(feature = "native")]
#[test]
fn orbit_follows_the_center_surface_in_both_projections_and_respects_overrides() {
    use crate::shapes::{Kind, Shape};
    let mut a = App::new().unwrap();
    a.s.is_figure_visible = false;
    let view = Rect::from_min_size(Pos2::ZERO, emath::vec2(960., 600.));
    let mut block = Shape::new(Kind::Block, 0);
    block.center = Vec3::new(0., 1., 0.);
    block.size = Vec3::splat(2.);
    a.editor_mut().objects.items = vec![block];
    for is_ortho in [false, true] {
        a.s.camera = crate::camera::Camera {
            is_ortho,
            position: Vec3::new(0., 1., 5.),
            ..Default::default()
        };
        let pivot = a.orbit_target(view);
        assert!(pivot.abs_diff_eq(Vec3::new(0., 1., 1.), 1e-5));
        a.s.camera.orbit(pivot, emath::vec2(40., -20.));
        assert!(
            a.s.camera
                .project(view, pivot)
                .unwrap()
                .0
                .distance(view.center())
                < 0.001
        );
        assert!(a.orbit_target(view).abs_diff_eq(pivot, 1e-5));
        a.s.camera.position = Vec3::new(0., 1., 2.);
        a.s.camera.pitch = -1.25;
        assert!(a.orbit_target(view).y.abs() < 1e-5);
        a.s.camera.is_orbit_selection = true;
        assert_eq!(a.orbit_target(view), a.orbit_selection());
        a.s.camera.orbit_point = Some(Vec3::X);
        assert_eq!(a.orbit_target(view), Vec3::X);
    }
}
