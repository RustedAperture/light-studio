use super::*;
use camera::Ring;
use emath::{Pos2, Rect, Vec2, pos2, vec2};
use glam::Vec3;
use handles::{AXES, Handles};

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Mode {
    #[default]
    All,
    Move,
    Rotate,
    Scale,
}
#[derive(Default)]
pub struct Toolbar {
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
pub struct Gizmo {
    center: Pos2,
    scale: f32,
    dirs: [Vec2; 3],
    scale_dirs: [Vec2; 3],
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
        let dirs = std::array::from_fn(|i| camera.axis(i));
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
            let (_, ray) = camera.ray(view, center);
            [x, y, x.cross(y)].map(|axis| {
                let projected = if camera.is_ortho {
                    axis
                } else {
                    axis - ray * (axis.dot(camera.forward()) / ray.dot(camera.forward()))
                };
                vec2(projected.dot(camera.right()), -projected.dot(camera.up())).normalized()
            })
        } else {
            dirs
        };
        let scale_dirs = std::array::from_fn(|i| {
            if scale_dirs[i].length_sq() > 0. {
                scale_dirs[i]
            } else {
                dirs[i]
            }
        });
        Some(Gizmo {
            center,
            scale,
            dirs,
            scale_dirs,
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
    pub fn press(&self, p: Pos2) -> Option<Drag> {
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
        if let Some((axis, ring)) = self.rings.ring_at(p) {
            return Some(Drag::Rotate {
                axis,
                ring,
                start: p,
                initial: self.initial,
                degrees: 0.,
            });
        }
        if self.is_moving {
            for (i, d) in self.dirs.iter().enumerate() {
                if selection::segment(p, self.center + *d * 20., self.center + *d * TIP) < 6. {
                    return Some(Drag::Move(p, self.scale, i, Vec3::ZERO));
                }
            }
        }
        None
    }
    pub fn draw(self, drag: Option<&Drag>) -> Div {
        let active = match drag {
            Some(Drag::Move(_, _, i, _)) => Some(*i),
            Some(Drag::Scale(s)) => Some(s.axis),
            _ => None,
        };
        let rotating = matches!(drag, Some(Drag::Rotate { .. }));
        let squares = std::array::from_fn::<_, 3, _>(|i| self.square(i));
        let mut layer = self.rings.draw(0, drag);
        if let Some(Drag::Rotate { axis, degrees, .. }) = drag {
            let (name, color) = AXES[*axis];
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
            let start = self.center + d * 20.;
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
                            let tint = rgba((color << 8) | opacity);
                            if let Ok(path) = path.build() {
                                w.paint_path(path, tint)
                            }
                            if is_move {
                                let side = vec2(-d.y, d.x) * 5.;
                                let mut tip = gpui::PathBuilder::fill();
                                tip.move_to(point(end));
                                tip.line_to(point(end - d * 15. + side));
                                tip.line_to(point(end - d * 15. - side));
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
            assert!(g.press(g.center).is_none());
            for i in 0..3 {
                assert!(
                    matches!(g.press(g.center+g.dirs[i]*TIP),Some(Drag::Move(_,_,axis,_)) if axis==i)
                );
                let p = g.square(i);
                let Some(Drag::Scale(size)) = g.press(p) else {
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
        assert!(plane.scale_dirs[1].dot(plane.dirs[2]) > 0.999);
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
    a.rotate_selected(angles, Vec3::Y, 30.);
    let rotated = a.s.lighting.lamps[0].target - pos;
    assert!(rotated.distance(glam::Quat::from_rotation_y(30f32.to_radians()) * initial) < 1e-4);
    a.s.lighting.lamps[0] = Lamp::point();
    assert!(a.supported(Mode::Scale) && !a.supported(Mode::Rotate));
}
