use super::*;
use camera::Ring;
use emath::{Pos2, Rect};

pub const AXES: [(&str, u32); 3] = [("X", 0xff6e67), ("Y", 0x6be196), ("Z", 0x5fafff)];

pub struct Handles {
    joints: Vec<(usize, Pos2)>,
    rings: Vec<(Ring, Vec<Pos2>)>,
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
                .border_color(rgb(GOLD))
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
                .bg(rgb(GOLD)),
        );
    }
    mark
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
        if self.tab == Tab::Lights
            && let Inspect::Lamp(index) = self.lights.selected
        {
            let lamp = &self.s.lighting.lamps[index];
            let colour = if lamp.source.is_enabled {
                0xffc374cc
            } else {
                0xaaaaaacc
            };
            for points in lamp.panel_outlines(camera, view) {
                root = root.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, _, w, _| {
                            let mut path = gpui::PathBuilder::stroke(px(1.5));
                            path.move_to(gpui::point(px(points[0].x), px(points[0].y)));
                            for p in points.iter().skip(1) {
                                path.line_to(gpui::point(px(p.x), px(p.y)));
                            }
                            path.close();
                            if let Ok(line) = path.build() {
                                w.paint_path(line, rgba(colour));
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }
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
                GOLD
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
    pub fn builder_handles(&self, view: Rect, scale: f32) -> Handles {
        let pivot = self.orbit_selection();
        let rings = [glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z]
            .into_iter()
            .map(|normal| {
                let ring = Ring {
                    pivot,
                    normal,
                    radius: 44. / scale,
                };
                (ring, ring.project(self.s.camera, view))
            })
            .collect();
        Handles {
            rings,
            joints: vec![],
        }
    }

    pub fn rotate_selected(&mut self, initial: glam::Vec3, normal: glam::Vec3, delta: f32) -> f32 {
        let degrees = self.s.room.snap_angle(delta);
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
        r.selected = self.desk.joint;
        let camera = a.s.camera;
        let world = |i| f.position + f.scale * r.position(i);
        let joints = (0..rig::NAMES.len())
            .filter_map(|i| {
                let (p, _) = camera.project(view, world(i))?;
                view.contains(p).then_some((i, p))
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
                    ring.project(camera, view)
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
            .map(|(i, q)| (*i, p.distance(*q)))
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
            Some(Drag::Rotate { axis, .. } | Drag::Joint(_, axis, ..)) => {
                let mut values = [65; 3];
                values[*axis] = 255;
                values
            }
            Some(Drag::Move(_, _, Some(_), _)) => [65; 3],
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
        for (i, p) in self.joints {
            layer = layer.child(
                div()
                    .id(("joint-handle", i))
                    .absolute()
                    .left(px(p.x - 5.))
                    .top(px(p.y - 5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(if i == selected { GOLD } else { 0xffffff }))
                    .border_1()
                    .border_color(rgb(0x171719))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(GOLD)))
                    .tooltip(move |w, cx| {
                        gpui::component::tooltip::Tooltip::new(rig::NAMES[i]).build(w, cx)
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
    for (is_snapping, expected) in [(true, 15.), (false, 21.)] {
        a.s.room.is_snapping = is_snapping;
        a.begin_edit();
        let degrees = a.rotate_selected(glam::Vec3::ZERO, glam::Vec3::Y, 21.);
        assert_eq!(degrees, expected);
        a.finish_edit();
        let rotation = a.editor().shapes()[0].rotation;
        assert!(rotation.distance(glam::Vec3::Y * expected) < 1e-4);
        a.undo();
        assert_eq!(a.editor().shapes()[0].rotation, old);
    }
}
