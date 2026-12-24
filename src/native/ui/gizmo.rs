use super::*;
use camera::Ring;
use emath::{Pos2, Rect, Vec2, pos2, vec2};
use glam::Vec3;
use handles::{AXES, Handles};
use movement::{Constraint, Movement, Plane};
use rotation::{Kind as RotationKind, RADIUS, Rotation};

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Mode {
    All,
    #[default]
    Move,
    Rotate,
    Scale,
}
#[derive(Default)]
pub struct Toolbar {
    pub hovered: Option<Constraint>,
    pub is_trackball_hovered: bool,
    pub mode: Mode,
    pub position: Option<Pos2>,
}
#[derive(Clone, Copy)]
struct Size {
    field: Field,
    value: f32,
    range: [f32; 2],
}
pub struct Sizing {
    size: Size,
    start: Pos2,
    direction: Vec2,
    scale: f32,
    axis: usize,
}
impl Sizing {
    pub fn apply(&self, a: &mut App, p: Pos2) {
        let value = self.size.value + (p - self.start).dot(self.direction) / self.scale;
        let [lo, hi] = self.size.range;
        a.adjust(self.size.field, value.clamp(lo, hi));
    }
}
fn move_dirs(camera: camera::Camera) -> [Vec2; 3] {
    let x = camera.axis(0);
    let up = camera.axis(1);
    let depth = vec2(-camera.right().z, camera.up().z);
    let mut y = depth.normalized();
    // A head-on or overlapping depth arrow needs a separate hit target.
    if depth.length() < 0.15 || y.dot(x) > 0.85 || y.dot(up) > 0.85 {
        y = vec2(-x.x.signum(), -1.).normalized();
        if y.dot(up) > 0.85 || y.dot(x) > 0.85 {
            y.y = -y.y;
        }
    }
    [x, up, y]
}

pub struct Gizmo {
    pivot: Vec3,
    planes: [Option<Plane>; 3],
    center: Pos2,
    scale: f32,
    dirs: [Vec2; 3],
    scale_dirs: [Vec2; 3],
    is_rotate: bool,
    rings: Handles,
    initial: Vec3,
    sizes: [Option<Size>; 3],
    is_moving: bool,
}
pub fn arc(ring: Ring, camera: camera::Camera, view: Rect) -> Vec<Pos2> {
    let Some((center, _)) = camera.project(view, ring.pivot) else {
        return Vec::new();
    };
    let eye = -camera.ray(view, center).1;
    let n = ring.normal;
    let near = (eye - n * eye.dot(n))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    let tangent = n.cross(near);
    (0..=48)
        .filter_map(|i| {
            let (s, c) = (std::f32::consts::PI * (i as f32 / 48. - 0.5)).sin_cos();
            camera
                .project(view, ring.pivot + ring.radius * (near * c + tangent * s))
                .map(|p| p.0)
        })
        .collect()
}
impl App {
    fn transform_rotation(&self) -> Option<Vec3> {
        if self.tab == Tab::Lights {
            let Inspect::Lamp(i) = self.lights.selected else {
                return None;
            };
            let l = &self.s.lighting.lamps[i];
            return (l.is_manual && !matches!(l.emitter, Emitter::Point))
                .then(|| lights::angles(l));
        }
        Some(match *self.selection.last()? {
            Item::Shape(i) => self.editor().shapes()[i].rotation,
            Item::Figure(i) => self.s.figures[i].pose().angles[0],
        })
    }
    fn transform_size(&self, i: usize) -> Option<Size> {
        if self.tab == Tab::Lights {
            let Inspect::Lamp(index) = self.lights.selected else {
                return None;
            };
            let l = &self.s.lighting.lamps[index];
            if self.lights.is_aiming && !l.is_manual {
                return None;
            }
            return match l.emitter {
                Emitter::Area { size, is_ring, .. } if i < 2 => {
                    let d = if is_ring { 0 } else { i };
                    Some(Size {
                        field: Field::Dimension(d),
                        value: size[d],
                        range: [0.05, 5.],
                    })
                }
                Emitter::Area { .. } => None,
                _ => Some(Size {
                    field: Field::Radius,
                    value: l.radius,
                    range: [0., 1.],
                }),
            };
        }
        match *self.selection.last()? {
            Item::Shape(idx) => {
                let shape = &self.editor().shapes()[idx];
                let d = match shape.kind {
                    Kind::Sphere => 0,
                    Kind::Cylinder if i == 2 => 0,
                    Kind::Plane if i == 2 => return None,
                    _ => i,
                };
                Some(Size {
                    field: Field::Size(d),
                    value: shape.size[d],
                    range: [0.02, 5.],
                })
            }
            Item::Figure(idx) => Some(Size {
                field: Field::Scale,
                value: self.s.figures[idx].scale,
                range: [0.1, 3.],
            }),
        }
    }
    fn supported(&self, mode: Mode) -> bool {
        match mode {
            Mode::Rotate => self.transform_rotation().is_some(),
            Mode::Scale => self.transform_size(0).is_some(),
            _ => true,
        }
    }
    pub fn gizmo(&self, view: Rect, mode: Mode) -> Option<Gizmo> {
        let pivot = self.handle_pivot()?;
        let camera = self.s.camera;
        let (center, scale) = camera.project(view, pivot)?;
        if !view.contains(center) {
            return None;
        }
        let mode = if self.supported(mode) {
            mode
        } else {
            Mode::All
        };
        let rotation = self.transform_rotation();
        let rings = if rotation.is_some() && matches!(mode, Mode::All | Mode::Rotate) {
            Vec3::AXES
                .into_iter()
                .map(|normal| {
                    let ring = Ring {
                        pivot,
                        normal,
                        radius: 66. / scale,
                    };
                    (ring, arc(ring, camera, view))
                })
                .collect()
        } else {
            vec![]
        };
        let sizes = std::array::from_fn(|i| {
            if matches!(mode, Mode::All | Mode::Scale) {
                self.transform_size(i)
            } else {
                None
            }
        });
        let fallback = move_dirs(camera);
        let (_, ray) = camera.ray(view, center);
        let project_axis = |axis: Vec3| {
            let v = if camera.is_ortho {
                axis
            } else {
                axis - ray * (axis.dot(camera.forward()) / ray.dot(camera.forward()))
            };
            vec2(v.dot(camera.right()), -v.dot(camera.up()))
        };
        let projected = std::array::from_fn(|i| project_axis(Vec3::AXES[i] * handles::SIGN[i]));
        let planes = std::array::from_fn(|i| {
            if mode == Mode::Move {
                Plane::new(center, projected, i)
            } else {
                None
            }
        });
        let dirs = if mode == Mode::Move {
            projected.map(|v| {
                if v.length() < 0.26 {
                    Vec2::ZERO
                } else {
                    v.normalized() * v.length().min(1.)
                }
            })
        } else {
            fallback
        };
        let local = if self.tab == Tab::Lights {
            if let Inspect::Lamp(i) = self.lights.selected
                && matches!(self.s.lighting.lamps[i].emitter, Emitter::Area { .. })
            {
                Some(self.s.lighting.lamps[i].panel_axes())
            } else {
                None
            }
        } else if let Some(&Item::Shape(i)) = self.selection.last() {
            Some(self.editor().shapes()[i].plane_axes())
        } else {
            None
        };
        let scale_dirs = if let Some((x, y)) = local {
            [x, y, -x.cross(y)].map(|axis| project_axis(axis).normalized())
        } else {
            fallback
        };
        let scale_dirs = std::array::from_fn(|i| {
            if scale_dirs[i].length_sq() > 0. {
                scale_dirs[i]
            } else {
                fallback[i]
            }
        });
        Some(Gizmo {
            pivot,
            planes,
            center,
            scale,
            dirs,
            scale_dirs,
            is_rotate: mode == Mode::Rotate,
            rings: Handles {
                rings,
                joints: vec![],
            },
            initial: rotation.unwrap_or_default(),
            sizes,
            is_moving: matches!(mode, Mode::All | Mode::Move),
        })
    }
    fn reset_transform(&mut self, mode: Mode) {
        if self.tab == Tab::Lights {
            let Inspect::Lamp(i) = self.lights.selected else {
                return;
            };
            let l = &mut self.s.lighting.lamps[i];
            let default = match l.emitter {
                Emitter::Area { .. } => Lamp::area(),
                Emitter::Point => Lamp::point(),
                Emitter::Spot { .. } => Lamp::spot(),
            };
            match mode {
                Mode::Move if self.lights.is_aiming && !l.is_manual => {
                    l.follow = None;
                    l.target = default.target
                }
                Mode::Move => l.move_to(default.position),
                Mode::Rotate if l.is_manual => l.rotate(Vec3::ZERO),
                Mode::Scale => {
                    if let (Emitter::Area { size, .. }, Emitter::Area { size: original, .. }) =
                        (&mut l.emitter, default.emitter)
                    {
                        *size = original
                    } else {
                        l.radius = default.radius
                    }
                }
                _ => {}
            }
            return;
        }
        self.reset_object(mode);
    }
    pub(super) fn reset_object(&mut self, mode: Mode) {
        match self.selection.last().copied() {
            Some(Item::Shape(i)) => {
                let s = &mut self.editor_mut().objects.items[i];
                match mode {
                    Mode::Move => s.center = Vec3::Y * s.floor_height(),
                    Mode::Rotate => s.rotation = Vec3::ZERO,
                    Mode::Scale => s.size = shapes::Shape::new(s.kind, 0).size,
                    _ => {}
                }
                s.constrain()
            }
            Some(Item::Figure(i)) => {
                let f = &mut self.s.figures[i];
                match mode {
                    Mode::Move => f.position = Vec3::ZERO,
                    Mode::Rotate => f.pose_mut().angles[0] = Vec3::ZERO,
                    Mode::Scale => f.scale = 1.,
                    _ => {}
                }
                f.constrain_ground(self.r.rig_for(&f.model))
            }
            None => {}
        }
    }
}
const TIP: f32 = 97.;
const SQUARE: f32 = 48.;
impl Gizmo {
    fn square(&self, i: usize) -> Pos2 {
        self.center + self.scale_dirs[i] * if self.is_moving { SQUARE } else { TIP }
    }
    pub fn movement_at(&self, p: Pos2) -> Option<Constraint> {
        if !self.is_moving {
            return None;
        }
        if p.distance(self.center) <= 15. {
            return Some(Constraint::View);
        }
        for (i, plane) in self.planes.iter().enumerate() {
            if plane.is_some_and(|face| face.contains(p)) {
                return Some(Constraint::Plane(i));
            }
        }
        self.dirs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.length_sq() > 0.)
            .map(|(i, d)| {
                (
                    i,
                    selection::segment(
                        p,
                        self.center + d.normalized() * 18.,
                        self.center + *d * TIP,
                    ),
                )
            })
            .filter(|(_, distance)| *distance < 7.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| Constraint::Axis(i))
    }
    pub fn trackball_at(&self, p: Pos2) -> bool {
        self.is_rotate && p.distance(self.center) < RADIUS - 6. && self.rings.ring_at(p).is_none()
    }
    pub fn press(&self, p: Pos2, is_shift: bool) -> Option<Drag> {
        if self.is_moving && (is_shift || p.distance(self.center) <= 15.) {
            return self
                .movement_at(p)
                .map(|c| Drag::Move(Movement::new(c, self.pivot, p, is_shift)));
        }
        for (i, &size) in self.sizes.iter().enumerate() {
            if let Some(size) = size
                && self.square(i).distance(p) < 9.
            {
                return Some(Drag::Scale(Sizing {
                    size,
                    start: p,
                    direction: self.scale_dirs[i],
                    scale: self.scale,
                    axis: i,
                }));
            }
        }
        let distance = p.distance(self.center);
        let kind = if let Some((axis, ring)) = self.rings.ring_at(p) {
            RotationKind::Axis(axis, ring)
        } else if self.is_rotate && (distance - RADIUS).abs() <= 6. {
            RotationKind::View
        } else if self.is_rotate && distance < RADIUS {
            RotationKind::Trackball
        } else {
            return self
                .movement_at(p)
                .map(|c| Drag::Move(Movement::new(c, self.pivot, p, is_shift)));
        };
        Some(Drag::Rotate(Rotation::new(
            kind,
            self.initial,
            self.center,
            p,
        )))
    }
    pub fn draw(self, drag: Option<&Drag>, pointer: Pos2) -> Div {
        let movement = match drag {
            Some(Drag::Move(m)) => Some(m.constraint),
            None => self.movement_at(pointer),
            _ => None,
        };
        let active = match drag {
            Some(Drag::Move(m)) => match m.constraint {
                Constraint::Axis(i) => Some(i),
                _ => None,
            },
            Some(Drag::Scale(s)) => Some(s.axis),
            _ => None,
        };
        let rotating = matches!(drag, Some(Drag::Rotate(_)));
        let squares = std::array::from_fn::<_, 3, _>(|i| self.square(i));
        let mut layer = div().absolute().size_full();
        if self.is_rotate {
            let is_trackball = match drag {
                Some(Drag::Rotate(r)) => matches!(r.kind, RotationKind::Trackball),
                None => self.trackball_at(pointer),
                _ => false,
            };
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(self.center.x - RADIUS))
                    .top(px(self.center.y - RADIUS))
                    .size(px(2. * RADIUS))
                    .rounded_full()
                    .border_2()
                    .border_color(rgba(0xffffffdd))
                    .bg(rgba(if is_trackball { 0xffffff28 } else { 0 })),
            );
        }
        layer = layer.child(self.rings.draw(0, drag));
        if let Some(Drag::Move(m)) = drag {
            for (i, (_, color)) in AXES.into_iter().enumerate() {
                let show = match m.constraint {
                    Constraint::Axis(axis) => i == axis,
                    Constraint::Plane(axis) => i != axis,
                    Constraint::View => false,
                };
                if show && self.dirs[i] != Vec2::ZERO {
                    let extent = self.dirs[i].normalized() * 4000.;
                    layer = layer.child(room_tools::line(
                        self.center - extent,
                        self.center + extent,
                        (color << 8) | 145,
                        false,
                    ));
                }
            }
        }
        if self.is_moving {
            for (i, plane) in self.planes.iter().enumerate() {
                if let Some(face) = plane {
                    layer =
                        layer.child(face.draw(AXES[i].1, movement == Some(Constraint::Plane(i))));
                }
            }
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(self.center.x - 14.))
                    .top(px(self.center.y - 14.))
                    .size(px(28.))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(0xffffff))
                    .bg(rgba(if movement == Some(Constraint::View) {
                        0xffffff66
                    } else {
                        0x11111124
                    })),
            );
        }
        if let Some(Drag::Rotate(r)) = drag {
            let (name, color, degrees) = match r.kind {
                RotationKind::Axis(i, _) => {
                    (AXES[i].0, AXES[i].1, handles::axis_value(i, r.degrees))
                }
                RotationKind::View => ("View", 0xffffff, r.degrees),
                RotationKind::Trackball => ("Trackball", 0xffffff, r.degrees),
            };
            layer = layer.child(
                row()
                    .absolute()
                    .left(px(self.center.x - 40.))
                    .top(px((self.center.y - 125.).max(4.)))
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(rgb(0x212124))
                    .text_color(rgb(color))
                    .child(format!("{name}  {degrees:.1}°")),
            );
        }
        for (i, (_, color)) in AXES.into_iter().enumerate() {
            let d = if self.is_moving {
                self.dirs[i]
            } else {
                self.scale_dirs[i]
            };
            if d == Vec2::ZERO {
                continue;
            }
            let direction = d.normalized();
            let start = self.center + direction * 17.;
            let end = self.center + d * TIP;
            let square = squares[i];
            let scale_start = self.center + self.scale_dirs[i] * 20.;
            let is_separate =
                self.is_moving && self.sizes[i].is_some() && d.dot(self.scale_dirs[i]) < 0.999;
            let is_move = self.is_moving;
            let opacity = if rotating || active.is_some_and(|axis| axis != i) {
                65
            } else {
                255
            };
            if is_move || self.sizes[i].is_some() {
                layer = layer.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, _, w, _| {
                            let point = |p: Pos2| gpui::point(px(p.x), px(p.y));
                            let mut path = gpui::PathBuilder::stroke(px(2.));
                            path.move_to(point(start));
                            path.line_to(point(end));
                            if is_separate {
                                path.move_to(point(scale_start));
                                path.line_to(point(square));
                            }
                            let tint = if movement == Some(Constraint::Axis(i)) {
                                rgb(0xffffff)
                            } else {
                                rgba((color << 8) | opacity)
                            };
                            if let Ok(path) = path.build() {
                                w.paint_path(path, tint)
                            }
                            if is_move {
                                let side = vec2(-direction.y, direction.x) * 5.5;
                                let mut tip = gpui::PathBuilder::fill();
                                tip.move_to(point(end));
                                tip.line_to(point(end - direction * 15. + side));
                                tip.line_to(point(end - direction * 15. - side));
                                tip.close();
                                if let Ok(path) = tip.build() {
                                    w.paint_path(path, tint)
                                }
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }
            if self.sizes[i].is_some() {
                layer = layer.child(
                    div()
                        .absolute()
                        .left(px(square.x - 5.))
                        .top(px(square.y - 5.))
                        .size(px(10.))
                        .rounded(px(1.))
                        .bg(rgba((color << 8) | opacity))
                        .border_1()
                        .border_color(rgba(0x16161966)),
                );
            }
        }
        layer
    }
}
impl Studio {
    pub fn transform_bar(&self, root: Div, view: Rect, cx: &mut Context<Self>) -> Div {
        let width = 264.;
        let bottom = if self.app.tab == Tab::Builder {
            96.
        } else {
            54.
        };
        let origin = self
            .desk
            .gizmo
            .position
            .unwrap_or(pos2(view.center().x - width / 2., view.bottom() - bottom));
        let origin = pos2(
            origin.x.clamp(4., (view.width() - width - 4.).max(4.)),
            origin.y.clamp(4., (view.height() - 44.).max(4.)),
        );
        let mut bar = panel()
            .flex_row()
            .items_center()
            .w(px(width))
            .left(px(origin.x))
            .top(px(origin.y))
            .p(px(5.))
            .child(div().cursor_pointer().px(px(4.)).child("⠿").on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    s.drag = Some(Drag::Toolbar(input::position(e.position) - origin));
                    cx.stop_propagation()
                }),
            ));
        let selected = if self.app.supported(self.desk.gizmo.mode) {
            self.desk.gizmo.mode
        } else {
            Mode::All
        };
        for (i, (mode, label)) in [
            (Mode::All, "All"),
            (Mode::Move, "Move"),
            (Mode::Rotate, "Rotate"),
            (Mode::Scale, "Scale"),
        ]
        .into_iter()
        .enumerate()
        {
            if self.app.supported(mode) {
                bar = bar.child(
                    choice(("transform", i), label.into(), mode == selected).on_click(cx.listener(
                        move |s, _, _, cx| {
                            s.desk.gizmo.mode = mode;
                            cx.notify()
                        },
                    )),
                );
            }
        }
        let entries = [
            ("Move", Mode::Move),
            ("Rotation", Mode::Rotate),
            ("Scale", Mode::Scale),
        ]
        .into_iter()
        .filter(|(_, m)| self.app.supported(*m))
        .map(|(label, m)| (label.into(), false, m));
        root.child(bar.child(dropdown(
            icon_button("rotate-ccw", "Reset transform", false),
            entries,
            cx,
            |s, m, _, cx| s.edit(cx, |a| a.reset_transform(m)),
        )))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotate_disc_and_outer_ring_leave_axis_handles_pickable() {
        let app = App::new().unwrap();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.));
        let g = app.gizmo(view, Mode::Rotate).unwrap();
        for (offset, mode) in [
            (vec2(RADIUS, 0.), "view"),
            (vec2(22., 22.), "trackball"),
            (vec2(0., 42.), "axis"),
        ] {
            let Some(Drag::Rotate(r)) = g.press(g.center + offset, false) else {
                panic!("missed {mode}")
            };
            assert_eq!(
                match r.kind {
                    RotationKind::View => "view",
                    RotationKind::Trackball => "trackball",
                    RotationKind::Axis(..) => "axis",
                },
                mode
            );
        }
    }
    #[test]
    fn z_up_arrows_match_position_fields_and_plane_handles() {
        let mut app = App::new().unwrap();
        let expected = [Vec3::X, Vec3::NEG_Z, Vec3::Y];
        let mut origin = app.s.figures[0].position;
        for (i, (label, unit)) in handles::XYZ
            .into_iter()
            .zip(["X", "Y", "Z"].into_iter().zip(expected))
        {
            assert_eq!(AXES[i].0, label);
            app.adjust(Field::Position(i), 1.);
            assert!((app.s.figures[0].position - origin).abs_diff_eq(unit, 1e-5));
            origin = app.s.figures[0].position;
            let view = Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.));
            let pivot = app.handle_pivot().unwrap();
            app.s.camera.yaw = 0.65;
            app.s.camera.pitch = -0.45;
            app.s.camera.position = pivot - app.s.camera.forward() * 5.;
            let gizmo = app.gizmo(view, Mode::Move).unwrap();
            let end = app.s.camera.project(view, pivot + unit * 0.2).unwrap().0;
            assert!(
                (end - gizmo.center)
                    .normalized()
                    .dot(gizmo.dirs[i].normalized())
                    > 0.999
            );
            let arrow = gizmo.center + gizmo.dirs[i] * TIP;
            assert!(
                matches!(gizmo.press(arrow,false),Some(Drag::Move(m)) if m.constraint==Constraint::Axis(i))
            );
            assert!(
                matches!(gizmo.press(arrow,true),Some(Drag::Move(m)) if m.constraint==Constraint::Plane(i))
            );
            let plane = gizmo.planes[i].unwrap();
            assert_eq!(gizmo.movement_at(plane.center), Some(Constraint::Plane(i)));
        }
    }

    #[test]
    fn shared_transform_handles_and_resets() {
        let mut a = App::new().unwrap();
        a.s.is_study = true;
        a.editors[1] = Editor::study();
        a.choose(Some(Item::Shape(0)), false);
        a.s.camera = camera::Camera::default();
        a.s.camera.is_ortho = true;
        a.s.camera.yaw = 0.6;
        a.s.camera.pitch = -0.55;
        a.s.camera.position = Vec3::Y - a.s.camera.forward() * 5.;
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1400., 900.));
        let shape = &mut a.editor_mut().objects.items[0];
        shape.kind = Kind::Block;
        shape.center = Vec3::Y;
        shape.size = Vec3::splat(0.5);
        shape.rotation = Vec3::Y * 30.;
        for tab in [Tab::Scene, Tab::Builder] {
            a.tab = tab;
            let g = a.gizmo(view, Mode::All).unwrap();
            assert!(matches!(g.press(g.center, false), Some(Drag::Move(_))));
            for i in 0..3 {
                assert!(
                    matches!(g.press(g.center+g.dirs[i]*TIP,false),Some(Drag::Move(m)) if m.constraint==Constraint::Axis(i))
                );
                let p = g.square(i);
                let Some(Drag::Scale(size)) = g.press(p, false) else {
                    panic!("missed scale handle")
                };
                let initial = a.editor().shapes()[0].size;
                size.apply(&mut a, p + g.scale_dirs[i] * g.scale * 0.1);
                assert!(
                    (a.editor().shapes()[0].size - initial - Vec3::AXES[i] * 0.1).length() < 1e-4
                );
            }
        }
        let shape = &mut a.editor_mut().objects.items[0];
        shape.kind = Kind::Plane;
        shape.rotation = Vec3::X * 90.;
        let plane = a.gizmo(view, Mode::Scale).unwrap();
        assert!(plane.scale_dirs[1].dot(-plane.dirs[2]) > 0.999);
        assert!(plane.sizes[2].is_none());
        let shape = &mut a.editor_mut().objects.items[0];
        shape.kind = Kind::Block;
        let initial = a.editor().shapes()[0].clone();
        for mode in [Mode::Move, Mode::Rotate, Mode::Scale] {
            a.begin_edit();
            a.reset_transform(mode);
            a.finish_edit();
            let s = &a.editor().shapes()[0];
            assert_eq!(s.center == initial.center, mode != Mode::Move);
            assert_eq!(s.rotation == initial.rotation, mode != Mode::Rotate);
            assert_eq!(s.size == initial.size, mode != Mode::Scale);
            a.undo();
        }
    }
    #[test]
    fn front_arcs_follow_pointer_on_each_world_axis() {
        let camera = camera::Camera {
            yaw: 0.6,
            pitch: -0.5,
            is_ortho: true,
            ..Default::default()
        };
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.));
        for normal in Vec3::AXES {
            let ring = Ring {
                normal,
                pivot: Vec3::ZERO,
                radius: 0.4,
            };
            let points = arc(ring, camera, view);
            assert_eq!(points.len(), 49);
            let angle = ring.delta(camera, view, points[16], points[32]);
            assert!((angle - std::f32::consts::PI / 3.).abs() < 0.001);
        }
    }
}

#[test]
fn light_handles_respect_aim_and_emitter_type() {
    let mut a = App::new().unwrap();
    a.tab = Tab::Lights;
    a.s.lighting.lamps = vec![Lamp::area()];
    a.lights.selected = Inspect::Lamp(0);
    a.lights.is_aiming = true;
    assert!(a.supported(Mode::Move) && !a.supported(Mode::Rotate) && !a.supported(Mode::Scale));
    a.lights.is_aiming = false;
    assert!(a.transform_size(1).is_some() && a.transform_size(2).is_none());
    a.s.lighting.lamps[0].toggle_aim();
    let angles = a.transform_rotation().unwrap();
    let pos = a.s.lighting.lamps[0].position;
    let initial = a.s.lighting.lamps[0].target - pos;
    a.rotate_selected(angles, Vec3::Y, 30., false);
    let rotated = a.s.lighting.lamps[0].target - pos;
    assert!(rotated.distance(glam::Quat::from_rotation_y(30f32.to_radians()) * initial) < 1e-4);
    a.s.lighting.lamps[0] = Lamp::point();
    assert!(a.supported(Mode::Scale) && !a.supported(Mode::Rotate));
}
