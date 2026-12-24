use super::*;
use camera::Ring;
use emath::{Pos2, Rect};

// Keep field IDs and hit tests in renderer order. The editor basis is (X, -Z, Y).
pub const XYZ: [usize; 3] = [0, 2, 1];
pub const AXES: [(&str, u32); 3] = [("X", 0xff6e67), ("Z", 0x5fafff), ("Y", 0x6be196)];
pub const SIGN: [f32; 3] = [1., 1., -1.];

pub fn axis_value(axis: usize, value: f32) -> f32 {
    if value == 0. { 0. } else { SIGN[axis] * value }
}
pub fn axis_limits(axis: usize, [lo, hi]: [f32; 2]) -> [f32; 2] {
    if SIGN[axis] < 0. {
        [-hi, -lo]
    } else {
        [lo, hi]
    }
}

pub struct Handles {
    pub(super) joints: Vec<(usize, Pos2, String)>,
    pub(super) rings: Vec<(Ring, Vec<Pos2>)>,
}

fn crosshair(p: Pos2) -> Div {
    let mut mark = div()
        .absolute()
        .left(px(p.x - 15.))
        .top(px(p.y - 15.))
        .size(px(30.))
        .child(
            div()
                .absolute()
                .left(px(5.))
                .top(px(5.))
                .size(px(20.))
                .rounded_full()
                .border_1()
                .border_color(rgb(accent()))
                .bg(rgba(0x19191c99)),
        );
    for (width, height) in [(30., 1.5), (1.5, 30.)] {
        mark = mark.child(
            div()
                .absolute()
                .left(px((30. - width) * 0.5))
                .top(px((30. - height) * 0.5))
                .w(px(width))
                .h(px(height))
                .bg(rgb(accent())),
        );
    }
    mark
}

fn source_guide(
    rim: Vec<Pos2>,
    apex: Option<Pos2>,
    tint: u32,
    translucent: bool,
    hole: Option<Vec<Pos2>>,
) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            let point = |p: Pos2| gpui::point(px(p.x), px(p.y));
            let mut fill = gpui::PathBuilder::fill();
            let mut edge = gpui::PathBuilder::stroke(px(1.35));
            let mut line = |a: Pos2, b: Pos2| {
                let n = if translucent {
                    (a.distance(b) / 6.).ceil().clamp(1., 512.) as usize
                } else {
                    1
                };
                for i in 0..n {
                    edge.move_to(point(a.lerp(b, i as f32 / n as f32)));
                    edge.line_to(point(a.lerp(
                        b,
                        (i as f32 + if translucent { 0.38 } else { 1. }) / n as f32,
                    )));
                }
            };
            let cross = |a: Pos2, b: Pos2, c: Pos2| {
                let u = b - a;
                let v = c - a;
                u.x * v.y - u.y * v.x
            };
            let winding = cross(rim[0], rim[1], rim[2]);
            let mut silhouette = vec![];
            for i in 0..rim.len() {
                let a = rim[i];
                let b = rim[(i + 1) % rim.len()];
                line(a, b);
                if let Some(p) = apex {
                    // The projected cone touches the rim where its edges change facing.
                    let prev = rim[(i + rim.len() - 1) % rim.len()];
                    let front = cross(a, b, p) * winding >= 0.;
                    if front != (cross(prev, a, p) * winding >= 0.) {
                        line(p, a);
                        if front {
                            silhouette.push(p);
                        }
                    }
                    if !front {
                        continue;
                    }
                }
                silhouette.push(a);
            }
            if translucent && silhouette.len() >= 3 {
                fill.move_to(point(silhouette[0]));
                for p in &silhouette[1..] {
                    fill.line_to(point(*p));
                }
                fill.close();
                if let Some(inner) = hole {
                    fill.move_to(point(inner[0]));
                    for i in (1..inner.len()).rev() {
                        fill.line_to(point(inner[i]));
                        line(inner[i], inner[(i + 1) % inner.len()]);
                    }
                    line(inner[0], inner[1]);
                    fill.close();
                }
                if let Ok(path) = fill.build() {
                    w.paint_path(path, rgba((tint << 8) | 0x24));
                }
            }
            if let Ok(path) = edge.build() {
                w.paint_path(path, rgba((tint << 8) | 0xd0));
            }
        },
    )
    .absolute()
    .size_full()
}

impl App {
    pub fn lamp_handles(&self, view: Rect) -> impl Iterator<Item = (usize, Pos2, f32)> {
        let is_visible =
            !self.nav.is_clean && matches!(self.tab, Tab::Scene | Tab::Camera | Tab::Lights);
        self.s
            .lighting
            .lamps
            .iter()
            .enumerate()
            .filter_map(move |(i, lamp)| {
                if !is_visible {
                    return None;
                }
                let (p, scale) = self.s.camera.project(view, lamp.position)?;
                view.contains(p).then_some((i, p, scale))
            })
    }

    pub fn guides(&self, mut root: Div, view: Rect) -> Div {
        if self.nav.is_clean || self.tab == Tab::Builder {
            return root;
        }
        let camera = self.s.camera;
        if self.tab == Tab::Camera
            && let Some(point) = camera.orbit_point
            && let Some((p, _)) = camera.project(view, point)
        {
            root = root.child(crosshair(p));
        }
        for (i, lamp) in self.s.lighting.lamps.iter().enumerate() {
            let is_selected = self.tab == Tab::Lights && self.lights.selected == Inspect::Lamp(i);
            let is_visible = lamp.source.is_enabled && lamp.is_source_visible;
            if !is_selected && !is_visible {
                continue;
            }
            let tint = if is_selected { accent() } else { 0xffedce };
            let eye = if camera.is_ortho {
                -camera.forward()
            } else {
                camera.position - lamp.position
            };
            let is_back = eye.dot(lamp.target - lamp.position) < 0.;
            if let Emitter::Spot { spread, .. } = lamp.emitter {
                if is_visible && let Some(apex) = camera.project(view, lamp.position) {
                    let (u, v) = lamp.panel_axes();
                    let radius =
                        lamp.position.distance(lamp.target) * (spread * 0.5).to_radians().tan();
                    let rim = (0..64)
                        .map(|j| {
                            let (s, c) = (std::f32::consts::TAU * j as f32 / 64.).sin_cos();
                            camera
                                .project(view, lamp.target + radius * (u * c + v * s))
                                .map(|v| v.0)
                        })
                        .collect::<Option<Vec<_>>>();
                    if let Some(rim) = rim {
                        root = root.child(source_guide(rim, Some(apex.0), tint, true, None));
                    }
                }
            } else if is_selected || (is_visible && is_back) {
                let mut outlines = lamp.panel_outlines(camera, view).into_iter();
                if is_visible && is_back {
                    if let Some(outer) = outlines.next() {
                        root = root.child(source_guide(outer, None, tint, true, outlines.next()));
                    }
                } else {
                    for points in outlines {
                        root = root.child(source_guide(points, None, tint, false, None));
                    }
                }
            }
        }
        if self.tab == Tab::Lights
            && let Inspect::Lamp(index) = self.lights.selected
        {
            let lamp = &self.s.lighting.lamps[index];
            let colour = if lamp.source.is_enabled {
                accent() << 8 | 0xcc
            } else {
                0xaaaaaacc
            };
            if self.lights.is_aiming
                && !lamp.is_manual
                && !matches!(lamp.emitter, Emitter::Point)
                && let Some((aim, _)) = camera.project(view, lamp.target)
            {
                if let Some((start, _)) = camera.project(view, lamp.position) {
                    root = root.child(room_tools::line(start, aim, colour, true));
                }
                root = root.child(crosshair(aim));
            }
        }
        for (i, p, _) in self.lamp_handles(view) {
            let lamp = &self.s.lighting.lamps[i];
            let is_area = matches!(lamp.emitter, Emitter::Area { .. });
            let colour = if !lamp.source.is_enabled {
                0xaaaaaa
            } else if self.tab == Tab::Lights && self.lights.selected == Inspect::Lamp(i) {
                accent()
            } else {
                0xffffff
            };
            root = root.child(
                row()
                    .absolute()
                    .left(px(p.x - 15.))
                    .top(px(p.y - 15.))
                    .size(px(30.))
                    .justify_center()
                    .bg(rgba(0x161618dd))
                    .border_1()
                    .border_color(rgb(colour))
                    .text_color(rgb(colour))
                    .cursor_pointer()
                    .rounded(px(if is_area { 5. } else { 15. }))
                    .child((i + 1).to_string()),
            );
        }
        root
    }
}
impl App {
    pub fn rotate_selected(
        &mut self,
        initial: glam::Vec3,
        normal: glam::Vec3,
        delta: f32,
        is_ctrl: bool,
    ) -> f32 {
        let builder = self.tab == Tab::Builder;
        let degrees = if (builder && self.s.room.is_snapping) != is_ctrl {
            let step = if builder { self.s.room.angle } else { 5. };
            if step > 0. {
                (delta / step).round() * step
            } else {
                delta
            }
        } else {
            delta
        };
        if self.tab == Tab::Lights {
            if let Inspect::Lamp(i) = self.lights.selected {
                self.s.lighting.lamps[i].rotate(room::rotate_object(initial, normal, degrees));
            }
            return degrees;
        }
        let rotation = room::rotate_object(initial, normal, degrees);
        match self.selection.last().copied() {
            Some(Item::Shape(i)) => {
                let shape = &mut self.editor_mut().objects.items[i];
                shape.rotation = rotation;
                shape.constrain();
            }
            Some(Item::Figure(i)) => {
                let f = &mut self.s.figures[i];
                f.pose_mut().angles[0] = rotation;
                f.constrain_ground(self.r.rig_for(&f.model));
            }
            None => {}
        }
        degrees
    }
}
impl Studio {
    pub fn pose_handles(&mut self, view: Rect) -> Option<Handles> {
        let a = &mut self.app;
        if a.tab != Tab::Scene || !self.desk.is_posing || a.nav.is_clean {
            return None;
        }
        let Item::Figure(i) = *a.selection.last()? else {
            return None;
        };
        let f = &a.s.figures[i];
        if !f.is_visible || !a.s.is_figure_visible {
            return None;
        }
        let r = a.r.rig_for(&f.model)?;
        r.restore(f.pose());
        let names = r.joint_names(self.desk.is_hand_posing);
        if !names.iter().any(|(i, _)| *i == self.desk.joint) {
            self.desk.joint = names.first()?.0;
        }
        r.selected = self.desk.joint;
        let camera = a.s.camera;
        let positions = r.joint_positions();
        let world = |i: usize| f.position + f.scale * positions[i];
        let joints = names
            .into_iter()
            .filter_map(|(i, name)| {
                let (p, _) = camera.project(view, world(i))?;
                view.contains(p).then_some((i, p, name))
            })
            .collect();
        let pivot = world(r.selected);
        let mut rings = Vec::new();
        if let Some((_, scale)) = camera.project(view, pivot) {
            let radius = (view.height() * 0.075).clamp(32., 62.);
            for (axis, normal) in r.rotation_axes().into_iter().enumerate() {
                let ring = Ring {
                    pivot,
                    normal,
                    radius: (radius + axis as f32 * 11.) / scale,
                };
                let [lo, hi] = f.pose().editable_range(r.selected, axis);
                let points = if lo < hi {
                    gizmo::arc(ring, camera, view)
                } else {
                    Vec::new()
                };
                rings.push((ring, points));
            }
        }
        Some(Handles { joints, rings })
    }
}
impl Handles {
    pub fn joint_at(&self, p: Pos2) -> Option<usize> {
        self.joints
            .iter()
            .map(|(i, q, _)| (*i, p.distance(*q)))
            .filter(|(_, d)| *d < 8.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    pub fn ring_at(&self, p: Pos2) -> Option<(usize, Ring)> {
        self.rings
            .iter()
            .enumerate()
            .map(|(axis, (ring, points))| (axis, *ring, Ring::distance(points, p)))
            .filter(|(_, _, d)| *d < 5.5)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, r, _)| (i, r))
    }
    pub fn draw(self, selected: usize, drag: Option<&Drag>) -> Div {
        let opacity = match drag {
            Some(Drag::Rotate(r)) => {
                std::array::from_fn(|i| if r.axis() == Some(i) { 255 } else { 65 })
            }
            Some(Drag::Joint(_, axis, ..)) => {
                let mut values = [65; 3];
                values[*axis] = 255;
                values
            }
            Some(Drag::Move(..) | Drag::Scale(..)) => [65; 3],
            _ => [255; 3],
        };
        let mut layer = div().absolute().size_full().child(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, w, _| {
                    let point = |p: Pos2| gpui::point(px(p.x), px(p.y));
                    for (axis, (_, points)) in self.rings.into_iter().enumerate() {
                        if let Some((start, rest)) = points.split_first() {
                            let mut path = gpui::PathBuilder::stroke(px(2.));
                            path.move_to(point(*start));
                            for p in rest {
                                path.line_to(point(*p));
                            }
                            if let Ok(line) = path.build() {
                                w.paint_path(line, rgba((AXES[axis].1 << 8) | opacity[axis]));
                            }
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, p, name) in self.joints {
            layer = layer.child(
                div()
                    .id(("joint-handle", i))
                    .absolute()
                    .left(px(p.x - 5.))
                    .top(px(p.y - 5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(if i == selected { accent() } else { 0xffffff }))
                    .border_1()
                    .border_color(rgb(0x171719))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(accent())))
                    .tooltip(move |w, cx| {
                        gpui::component::tooltip::Tooltip::new(name.clone()).build(w, cx)
                    }),
            );
        }
        layer
    }
}

#[test]
fn builder_ring_snaps_world_rotation_and_undo_restores_orientation() {
    let mut a = App::new().unwrap();
    a.tab = Tab::Builder;
    a.s.is_study = true;
    a.editors[1] = Editor::study();
    a.choose(Some(Item::Shape(0)), false);
    let old = a.editor().shapes()[0].rotation;
    a.s.room.angle = 15.;
    for (is_snapping, is_ctrl, expected) in [
        (true, false, 15.),
        (false, false, 21.),
        (true, true, 21.),
        (false, true, 15.),
    ] {
        a.s.room.is_snapping = is_snapping;
        a.begin_edit();
        let degrees = a.rotate_selected(glam::Vec3::ZERO, glam::Vec3::Y, 21., is_ctrl);
        assert_eq!(degrees, expected);
        a.finish_edit();
        let rotation = a.editor().shapes()[0].rotation;
        assert!(rotation.distance(glam::Vec3::Y * expected) < 1e-4);
        a.undo();
        assert_eq!(a.editor().shapes()[0].rotation, old);
    }
}
