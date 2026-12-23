use super::{App, Kind, Shape, View};
use eframe::egui::{self, Color32, Pos2, Rect, Ui, vec2};
use glam::{Mat3, Vec3, vec3};

type Hit = (Option<usize>, usize);

struct Canvas {
    image: egui::ColorImage,
    depth: Vec<f32>,
    pointer: Option<usize>,
    hit: Option<Hit>,
}

impl Canvas {
    fn new(size: [usize; 2], pos: Pos2) -> Self {
        let pointer = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32))
            .contains(pos)
            .then(|| pos.y as usize * size[0] + pos.x as usize);
        Self {
            image: egui::ColorImage::filled(size, Color32::TRANSPARENT),
            depth: vec![f32::NEG_INFINITY; size[0] * size[1]],
            pointer,
            hit: None,
        }
    }
    fn draw(
        &mut self,
        bounds: Rect,
        id: Hit,
        base: [f32; 3],
        eye: Vec3,
        mut sample: impl FnMut(Pos2) -> Option<(f32, Vec3)>,
    ) {
        let [w, h] = self.image.size;
        let light = vec3(-0.45, 0.8, 0.4).normalize();
        for y in bounds.top() as usize..(bounds.bottom().ceil() as usize).min(h) {
            for x in bounds.left() as usize..(bounds.right().ceil() as usize).min(w) {
                let i = y * w + x;
                let Some((z, mut n)) = sample(egui::pos2(x as f32 + 0.5, y as f32 + 0.5)) else {
                    continue;
                };
                if z <= self.depth[i] {
                    continue;
                }
                if eye.dot(n) < 0. {
                    n = -n
                }
                let shade = 0.33 + 0.59 * n.dot(light).max(0.) + 0.17 * n.dot(eye);
                let [r, g, b] = base.map(|v| v * shade);
                self.image.pixels[i] = egui::Rgba::from_rgb(r, g, b).into();
                self.depth[i] = z;
                if self.pointer == Some(i) {
                    self.hit = Some(id);
                }
            }
        }
    }
    fn mesh(&mut self, v: View, records: &[[f32; 4]], f: &crate::scene::Mannequin, id: usize) {
        // Each BVH node has two bounds records. Leaves then store three position/normal pairs per triangle.
        let mut cursor = 0;
        while cursor < records.len() {
            let count = records[cursor + 1][3] as usize;
            cursor += 2;
            for tri in records[cursor..cursor + 6 * count].chunks_exact(6) {
                let xyz = |i: usize| Vec3::from_slice(&tri[i]);
                let points = [0, 2, 4].map(|i| f.position + xyz(i) * f.scale);
                let [a, b, c] = points.map(|p| v.project(p));
                let det = (b - a).rot90().dot(c - a);
                if det.abs() < 1e-6 {
                    continue;
                }
                let depths = Vec3::from_array(points.map(|p| p.dot(v.eye)));
                self.draw(
                    Rect::from_points(&[a, b, c]),
                    (None, id),
                    f.pose().material.color,
                    v.eye,
                    |p| {
                        let t = (b - a).rot90().dot(p - a) / det;
                        let s = (p - a).rot90().dot(c - a) / det;
                        let u = 1. - t - s;
                        if s.min(t).min(u) < 0. {
                            return None;
                        }
                        let normal = (xyz(1) * u + xyz(3) * s + xyz(5) * t).normalize_or_zero();
                        Some((depths.dot(vec3(u, s, t)), normal))
                    },
                );
            }
            cursor += 6 * count;
        }
    }
    fn shape(&mut self, v: View, s: &Shape, id: usize) {
        let half = s.size * 0.5;
        let (x, y) = s.plane_axes();
        let basis = Mat3::from_cols(x, y, x.cross(y));
        let radius = half.length();
        let bounds =
            Rect::from_center_size(v.project(s.center), egui::Vec2::splat(2. * v.k * radius));
        let front = s.center.dot(v.eye) + radius + 0.01;
        self.draw(bounds, (Some(id), 0), s.material.color, v.eye, |p| {
            let q = (p - v.origin) / v.k;
            let origin = v.right * q.x - v.up * q.y + v.eye * front;
            let t = s.hit(origin, -v.eye)?;
            let local = basis.transpose() * (origin - v.eye * t - s.center);
            let n = match s.kind {
                Kind::Sphere => local.normalize_or_zero(),
                Kind::Cylinder if (local.y.abs() - half.y).abs() < 0.0001 => Vec3::Y,
                Kind::Cylinder => local.with_y(0.).normalize_or_zero(),
                Kind::Plane => Vec3::Z,
                Kind::Block => {
                    let d = local.abs() / half;
                    if d.x > d.y.max(d.z) {
                        Vec3::X
                    } else if d.y > d.z {
                        Vec3::Y
                    } else {
                        Vec3::Z
                    }
                }
            };
            Some((front - t, basis * n))
        });
    }
}
fn mesh_records<'a>(
    viewport: &'a mut crate::viewport::Viewport,
    f: &crate::scene::Mannequin,
) -> Option<&'a [[f32; 4]]> {
    let (_, key) = viewport.models.iter().find(|(name, _)| name == &f.model)?;
    if let Some(rig) = viewport.rigs.get_mut(key) {
        Some(rig.posed_records(f.pose()))
    } else {
        viewport
            .static_meshes
            .get(key)
            .map(|records| records.as_ref())
    }
}

pub(super) fn paint(
    ui: &Ui,
    app: &mut App,
    mut view: View,
    p: Pos2,
    texture: &mut Option<egui::TextureHandle>,
) -> Option<Hit> {
    let rect = ui.max_rect().intersect(ui.clip_rect());
    if !rect.is_positive() || ui.is_sizing_pass() {
        return None;
    }
    let shapes = app.editors[app.s.is_study as usize]
        .shapes()
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_visible);
    let figures = app
        .s
        .figures
        .iter()
        .enumerate()
        .filter(|(_, f)| app.s.is_figure_visible && f.is_visible);
    // Limit the depth buffer and texture upload to projected object bounds.
    let mut bounds = Rect::NOTHING;
    let mut include = |center: Vec3, size: Vec3| {
        let extent = vec2(view.right.abs().dot(size), view.up.abs().dot(size)) * view.k;
        bounds = bounds.union(Rect::from_center_size(view.project(center), extent));
    };
    for (_, s) in shapes.clone() {
        include(s.center, Vec3::splat(s.size.length()));
    }
    for (_, f) in figures.clone() {
        if let Some(records) = mesh_records(&mut app.r, f) {
            let lo = Vec3::from_slice(&records[0]);
            let hi = Vec3::from_slice(&records[1]);
            include(
                f.position + (lo + hi) * (0.5 * f.scale),
                (hi - lo) * f.scale,
            );
        }
    }
    let mut rect = rect.intersect(bounds.expand(1.));
    if !rect.is_positive() {
        return None;
    }
    let scale = ui
        .ctx()
        .pixels_per_point()
        .min(1.5)
        .min(4096. / rect.width().max(rect.height()));
    let size = [rect.width(), rect.height()].map(|x| (x * scale).ceil().max(1.) as usize);
    rect.max = rect.min + vec2(size[0] as f32, size[1] as f32) / scale;
    view.origin = ((view.origin - rect.min) * scale).to_pos2();
    view.k *= scale;
    let mut canvas = Canvas::new(size, ((p - rect.min) * scale).to_pos2());
    for (i, s) in shapes {
        canvas.shape(view, s, i);
    }
    for (i, f) in figures {
        if let Some(records) = mesh_records(&mut app.r, f) {
            canvas.mesh(view, records, f, i);
        }
    }
    let options = egui::TextureOptions::LINEAR;
    let id = if let Some(t) = texture {
        t.set(canvas.image, options);
        t.id()
    } else {
        texture
            .insert(
                ui.ctx()
                    .load_texture("Builder geometry", canvas.image, options),
            )
            .id()
    };
    ui.painter().image(
        id,
        rect,
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
    canvas.hit
}

#[test]
fn picking_uses_visible_surfaces_and_depth() {
    let v = View::new(
        egui::pos2(50., 50.),
        50.,
        glam::Vec2::ZERO,
        glam::Vec2::ZERO,
    );
    for kind in [Kind::Sphere, Kind::Block, Kind::Plane, Kind::Cylinder] {
        let mut s = Shape::new(kind, 0);
        s.center = Vec3::ZERO;
        s.rotation = vec3(14., 20., 7.);
        let mut canvas = Canvas::new([100, 100], egui::pos2(50., 50.));
        canvas.shape(v, &s, 1);
        s.center -= v.eye * 2.;
        canvas.shape(v, &s, 2);
        assert_eq!(canvas.hit, Some((Some(1), 0)), "{kind:?}");
    }
    let mut sphere = Shape::new(Kind::Sphere, 0);
    sphere.center = Vec3::ZERO;
    let mut canvas = Canvas::new([100, 100], egui::pos2(62., 62.));
    canvas.shape(v, &sphere, 3);
    assert_eq!(canvas.hit, None);
}
