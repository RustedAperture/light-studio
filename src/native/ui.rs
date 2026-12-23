use super::*;
use controls::dropdown;
use gpui::component::{
    Disableable,
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
};
use gpui::{
    Div, MouseButton,
    component::{
        slider::{Slider, SliderEvent},
        switch::Switch,
    },
    div, rgba,
};
use shapes::Kind;

const GOLD: u32 = 0xffc374;
const MUTED: u32 = 0xd3d0cf;

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Field {
    Position(usize),
    Scale,
    Size(usize),
    Rotation(usize),
    Intensity,
    Temperature,
    Azimuth,
    Elevation,
    Exposure,
    Iso,
    SensorWidth,
    SensorHeight,
    Ratio,
    Focal,
    Aperture,
    Focus,
    Bounces,
    SamplePower,
    Zoom,
    SunSize,
    SkyStops,
    Backdrop,
    Occlusion,
    StencilX,
    StencilY,
    StencilScale,
    StencilAngle,
    SkyRotation,
    LightPos(usize),
    Target(usize),
    Orbit(usize),
    Angles(usize),
    Dimension(usize),
    Radius,
    RingWidth,
    Falloff,
    Sharpness,
    Beam,
    GelStrength,
    Colour(usize),
    Gel(usize),
    Finish(surfaces::Param),
    WhiteBalance,
    Tint,
    Pivot(usize),
    FlySpeed,
    OrthoHeight,
    Joint(usize, usize),
    WallHeight,
    Grid,
}

impl App {
    pub fn adjust(&mut self, field: Field, value: f32) {
        use Field::*;
        let which = self.lights.selected;
        match field {
            Position(axis) => {
                if let Some(item) = self.selection.last() {
                    let p = match *item {
                        Item::Shape(i) => self.editor().shapes()[i].center,
                        Item::Figure(i) => self.s.figures[i].position,
                    };
                    let mut delta = glam::Vec3::ZERO;
                    delta[axis] = value - p[axis];
                    self.move_selection(delta);
                }
            }
            Scale => {
                if let Some(Item::Figure(i)) = self.selection.last().copied() {
                    let f = &mut self.s.figures[i];
                    f.resize(value, self.r.rig_for(&f.model));
                }
            }
            Size(axis) | Rotation(axis) => {
                if let Some(Item::Shape(i)) = self.selection.last().copied() {
                    let shape = &mut self.editor_mut().objects.items[i];
                    let previous = 2. * shape.half_height();
                    if matches!(field, Size(_)) {
                        shape.size[axis] = value;
                    } else {
                        shape.rotation[axis] = value;
                    }
                    shape.resize_from_base(previous);
                }
            }
            Intensity => {
                if let Some(source) = self.source(which) {
                    source.intensity = value
                }
            }
            Temperature => {
                if let Some(source) = self.source(which) {
                    source.is_temperature = true;
                    source.kelvin = value
                }
            }
            SunSize => self.s.lighting.softness = value,
            Backdrop => self.s.lighting.backdrop_scale = value,
            Occlusion => self.s.lighting.ao_intensity = value,
            StencilX | StencilY | StencilScale | StencilAngle => {
                if let Inspect::Lamp(i) = which
                    && let Emitter::Spot {
                        stencil: Some(mask),
                        ..
                    } = &mut self.s.lighting.lamps[i].emitter
                {
                    match field {
                        StencilX => mask.offset.x = value,
                        StencilY => mask.offset.y = value,
                        StencilScale => mask.scale = value,
                        _ => mask.angle = value,
                    }
                }
            }
            SkyStops => self.s.lighting.sky_stops = value,
            SkyRotation => self.s.lighting.environment.rotation = value,
            GelStrength => self.source(which).unwrap().gel_strength = value,
            Colour(i) | Gel(i) => {
                let source = self.source(which).unwrap();
                if matches!(field, Gel(_)) {
                    source.gel.get_or_insert([1.; 3])[i] = value;
                } else {
                    let mut rgb = source.tint().to_array();
                    rgb[i] = value;
                    source.colour = Some(rgb);
                    source.is_temperature = false;
                }
            }
            Finish(param) => *param.value(self.selected_material()) = value,
            WhiteBalance => self.s.display.kelvin = value,
            Tint => self.s.display.tint = value,
            FlySpeed => self.nav.speed = value,
            Pivot(i) => {
                if let Some(point) = &mut self.s.camera.orbit_point {
                    point[i] = value;
                }
            }
            OrthoHeight => self.s.camera.height = value,
            Joint(j, i) => self.edit_pose(|r| {
                r.selected = j;
                r.axis = i;
                r.set_angle(value)
            }),
            WallHeight => self.s.room.resize_height(value),
            Grid => self.s.room.grid = value,
            LightPos(_) | Target(_) | Orbit(_) | Angles(_) | Dimension(_) | Radius | RingWidth
            | Falloff | Sharpness | Beam => {
                if let Inspect::Lamp(i) = which {
                    lights::adjust_lamp(&mut self.s.lighting.lamps[i], field, value)
                }
            }
            Azimuth => self.s.lighting.azimuth = value,
            Elevation => self.s.lighting.elevation = value,
            Bounces => self.s.depth = value.round() as u32,
            SamplePower => {
                self.s.samples = 1 << (value.round() as u32).min(scene::MAX_SAMPLE_POWER)
            }
            Exposure => self.s.display.stops = value,
            Iso => self.s.display.iso = value,
            SensorWidth | SensorHeight | Ratio | Focal | Aperture | Focus => {
                if let Some(l) = &mut self.s.camera.lens {
                    match field {
                        SensorWidth => l.sensor.x = value,
                        SensorHeight => l.sensor.y = value,
                        Ratio => l.set_ratio(value),
                        Focal => l.focal_mm = value,
                        Aperture => l.aperture = value,
                        Focus => l.focus_m = value,
                        _ => unreachable!(),
                    }
                }
            }
            Zoom => self.s.camera.fov = value,
        }
    }
}
fn row() -> Div {
    div().flex().items_center().gap(px(5.))
}
fn col() -> Div {
    div().flex().flex_col().gap(px(5.))
}
fn panel() -> Div {
    col()
        .absolute()
        .occlude()
        .rounded(px(11.))
        .bg(rgba(0x212124f5))
        .border_1()
        .border_color(rgba(0xffffff1a))
        .p(px(7.))
        .shadow_lg()
}
#[path = "ui/camera.rs"]
mod camera_panel;
#[path = "ui/controls.rs"]
mod controls;
#[path = "ui/handles.rs"]
mod handles;
#[path = "ui/layout.rs"]
mod layout;
#[path = "ui/lights.rs"]
mod lights;
#[path = "ui/pose.rs"]
mod pose_panel;
#[path = "ui/rendering.rs"]
mod rendering;
#[path = "ui/room_tools.rs"]
pub mod room_tools;
#[path = "ui/scene.rs"]
mod scene_panel;
#[path = "ui/surfaces.rs"]
mod surfaces;
#[path = "ui/wall.rs"]
pub mod wall;
pub use controls::Scrub;
use controls::{Entry, swatch};
use gpui::component::Sizable;
pub use layout::{Desk, PanelDrag, Tab};
use layout::{action, choice, heading, icon, icon_button};
use lighting::{AimTarget, Emitter, Lamp};
use scene::METRES_PER_UNIT as M;
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_pose_target();
        let rect = input::rect(w);
        let scale = w
            .scale_factor()
            .min(3840. / rect.width())
            .min(2160. / rect.height());
        let size = [rect.width(), rect.height()].map(|v| (v * scale).round().max(1.) as u32);
        let logical = [rect.width(), rect.height()].map(|v| v.max(1.) as i32);
        if self.mode != launch::Mode::Editor
            && (!w.is_fullscreen()
                || matches!(self.mode, launch::Mode::Profile(_)) && self.revision > 0)
        {
            return div().size_full();
        }
        if self.size != size || self.logical_size != logical {
            if let Err(e) = self.layer.resize(logical[0], logical[1]) {
                self.notice = Some(Notice::Error(e.to_string()));
            }
            self.logical_size = logical;
            self.size = size;
            self.submit(self.is_moving);
        }
        if self.mode != launch::Mode::Editor {
            return div().size_full();
        }
        let studio = cx.weak_entity();
        let mut root = div()
            .relative()
            .size_full()
            .text_size(px(13.))
            .text_color(rgb(0xf4f2ef))
            .when(self.progress.is_none(), |d| d.bg(rgb(0x323235)))
            .on_drop(cx.listener(Self::drop_files))
            .on_modifiers_changed(cx.listener(Self::modifiers))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(|s, e: &gpui::KeyUpEvent, _, cx| {
                if s.keys.remove(&e.keystroke.key) && s.keys.is_empty() && s.drag.is_none() {
                    s.release(cx);
                }
            }))
            .child(
                gpui::canvas(|_, _, _| (), {
                    let motion = cx.listener(Self::motion);
                    let release = cx.listener(|s, e: &gpui::MouseUpEvent, w, cx| {
                        if matches!(s.drag, Some(Drag::Look { .. }))
                            && e.button != MouseButton::Right
                        {
                            return;
                        }
                        if let Some(Drag::Scrub(d)) = &s.drag
                            && !d.is_dragged
                        {
                            let data = *d;
                            s.drag = None;
                            s.begin_entry(
                                Entry::Number(data.field),
                                data.initial(),
                                Some(data),
                                w,
                                cx,
                            );
                        } else if matches!(s.drag, Some(Drag::Slider)) {
                            // A layer slider disappears at zero and can miss Kit's release event.
                            let studio = cx.weak_entity();
                            w.defer(cx, move |_, cx| {
                                let _ = studio.update(cx, |s, cx| {
                                    if matches!(s.drag, Some(Drag::Slider)) {
                                        s.release(cx);
                                    }
                                });
                            });
                        } else if s.drag.is_some() {
                            s.release(cx);
                        }
                    });
                    move |_, _, window, _| {
                        // A panel occludes the viewport, including the root hover hitbox during a drag.
                        window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, w, cx| {
                            if phase.capture() {
                                motion(e, w, cx)
                            }
                        });
                        window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, w, cx| {
                            if phase.capture() {
                                release(e, w, cx)
                            }
                        });
                    }
                })
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
                    .on_scroll(cx.listener(Self::zoom))
                    .context_menu(move |menu, w, cx| {
                        let Some(entity) = studio.upgrade() else {
                            return menu;
                        };
                        let s = entity.read(cx);
                        if s.app.tab != Tab::Builder {
                            return menu;
                        }
                        if let Some(detail) = &s.desk.build.detail {
                            if detail.contains(
                                input::rect(w),
                                &s.app.s.room,
                                input::position(w.mouse_position()),
                            ) {
                                return Self::wall_menu(menu, &studio, detail.index);
                            }
                            return menu;
                        }
                        if let Some(room_tools::Paint::Wall(index, _)) = s.desk.build.paint {
                            return Self::wall_menu(menu, &studio, index);
                        }
                        let Some(at) = s.desk.build.placement else {
                            return menu;
                        };
                        let studio = studio.clone();
                        menu.submenu("Add object", w, cx, move |menu, _, cx| {
                            Self::object_choices(menu, &studio, Some(at), cx)
                        })
                    }),
            );
        if self.desk.build.detail.is_some() {
            root = root.child(self.wall_detail(rect));
        } else if self.app.tab == Tab::Builder {
            if self.app.s.room.is_outside
                && (self.desk.build.tool == room_tools::Tool::Wall
                    || self.desk.build.wall.is_some())
            {
                self.desk.build = Default::default();
            }
            root = self.build_bar(root, rect, cx);
        }
        let window_rect = rect;
        let rect = self.app.s.camera.frame(rect);
        if let Some(pose) = self.pose_handles(rect) {
            root = root.child(pose.draw(self.desk.joint, self.drag.as_ref()));
        } else if self.desk.build.detail.is_none()
            && let Some((center, scale)) = self.app.handle_center(rect)
        {
            let camera = self.app.s.camera;
            let is_builder = self.app.tab == Tab::Builder;
            if is_builder {
                root = root.child(
                    self.app
                        .builder_handles(rect, scale)
                        .draw(self.desk.joint, self.drag.as_ref()),
                );
            }
            if let Some(Drag::Rotate { axis, degrees, .. }) = self.drag {
                let (name, color) = handles::AXES[axis];
                root = root.child(
                    row()
                        .absolute()
                        .top(px((center.y - 110.).clamp(4., rect.height() - 32.)))
                        .left(px((center.x - 38.).clamp(4., rect.width() - 94.)))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(rgb(0x212124))
                        .text_color(rgb(color))
                        .child(format!("{name}  {:.1}°", degrees + 0.)),
                );
            }
            for (i, (name, color)) in handles::AXES.into_iter().enumerate() {
                let is_dimmed = match self.drag {
                    Some(Drag::Rotate { .. }) => true,
                    Some(Drag::Move(_, _, Some(axis), _)) => axis != i,
                    _ => false,
                };
                let direction = camera.axis(i);
                let end = center + direction * if is_builder { 76. } else { 55. };
                root = root
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |_, _, window, _| {
                                let mut line = gpui::PathBuilder::stroke(px(2.));
                                let point = |p: emath::Pos2| gpui::point(px(p.x), px(p.y));
                                let tip = end - direction * 12.;
                                let base = tip - direction * 7.;
                                let side = emath::vec2(-direction.y, direction.x) * 4.;
                                line.move_to(point(center));
                                line.line_to(point(tip));
                                line.move_to(point(base + side));
                                line.line_to(point(tip));
                                line.line_to(point(base - side));
                                if let Ok(path) = line.build() {
                                    window.paint_path(
                                        path,
                                        rgba((color << 8) | if is_dimmed { 65 } else { 255 }),
                                    );
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        row()
                            .absolute()
                            .when(is_dimmed, |d| d.opacity(0.3))
                            .left(px(end.x - 11.))
                            .top(px(end.y - 11.))
                            .size(px(22.))
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(0x212124))
                            .border_1()
                            .border_color(rgb(color))
                            .text_color(rgb(color))
                            .text_size(px(12.))
                            .cursor_pointer()
                            .child(name),
                    );
            }
            root = root.child(
                div()
                    .absolute()
                    .left(px(center.x - 5.))
                    .top(px(center.y - 5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(GOLD))
                    .border_1()
                    .border_color(rgb(0x212124)),
            );
        }
        root = self.app.guides(root, rect);
        let rect = window_rect;
        let is_compact = rect.width() < 900.;
        let is_above_tools =
            is_compact && self.app.tab == Tab::Builder && self.desk.build.detail.is_none();
        let toolbar = panel()
            .flex_row()
            .items_center()
            .when(is_above_tools, |d| d.bottom(px(59.)))
            .when(!is_above_tools, |d| d.top(px(14.)))
            .p(px(6.))
            .child(
                action("Undo")
                    .disabled(!self.app.history.can_undo())
                    .on_click(cx.listener(|s, _, _, cx| s.step(false, cx))),
            )
            .child(
                action("Redo")
                    .disabled(!self.app.history.can_redo())
                    .on_click(cx.listener(|s, _, _, cx| s.step(true, cx))),
            );
        let status = if self.is_moving {
            "Preview".into()
        } else if let Some(p) = &self.progress {
            format!(
                "{}    {} / {} {}",
                if p.is_hardware { "Vulkan RT" } else { "Vulkan" },
                if self.revision == p.revision {
                    p.samples
                } else {
                    0
                },
                self.app.s.samples,
                if self.app.settings.is_adaptive
                    && self.app.settings.reuse_for(self.app.s.depth) == renderer::Reuse::Off
                {
                    "passes"
                } else {
                    "spp"
                }
            )
        } else {
            "Starting Vulkan…".into()
        };
        let status = if self.is_fps_visible
            && let Some(progress) = &self.progress
        {
            format!("{status}    {:.1} fps", progress.fps)
        } else {
            status
        };
        let hint = if self.app.tab == Tab::Builder {
            "Drag empty space to orbit"
        } else if self.app.nav.is_locked {
            "Camera locked"
        } else {
            "Drag to orbit   ·   Hold right-click to look   ·   WASD to fly"
        };
        let footer = row()
            .absolute()
            .right(px(12.))
            .bottom(px(14.))
            .bg(rgba(0x212124ea))
            .px(px(12.))
            .py(px(6.))
            .rounded(px(8.))
            .text_size(px(12.))
            .child(hint)
            .child(div().text_color(rgb(GOLD)).child(status));
        root = root.child(row().absolute().size_full().justify_center().child(toolbar));
        if self.desk.build.detail.is_none() && !self.app.nav.is_clean {
            if !is_compact && rect.height() > 602. {
                root = root.child(footer);
            } else if self.progress.is_none() || self.is_fps_visible {
                let text = match &self.progress {
                    Some(p) => format!("{:.1} fps", p.fps),
                    None => "Starting Vulkan…".into(),
                };
                root = root.child(
                    row()
                        .absolute()
                        .w_full()
                        .top(px(59.))
                        .justify_center()
                        .child(
                            div()
                                .bg(rgb(0x212124))
                                .text_color(rgb(GOLD))
                                .px(px(9.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .child(text),
                        ),
                );
            }
        }
        root = self.workspace(root, rect, w, cx);
        if self.app.tab == Tab::Builder
            && let Some(p) = self.desk.build.object_menu
            && let Some(&item) = self.app.selection.last()
        {
            root = root.child(self.object_menu(p, rect, item, cx));
        }
        if let Some(notice) = self.notice.take() {
            use gpui::component::{WindowExt, notification::Notification};
            w.defer(cx, move |w, cx| {
                let notification = match notice {
                    Notice::Info(message) => Notification::new().message(message),
                    Notice::Error(message) => Notification::error(message).autohide(false),
                    Notice::Dismiss => return w.remove_notification::<Studio>(cx),
                };
                w.push_notification(notification.id::<Studio>(), cx);
            });
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_drag_is_one_undo_step_and_round_trips_with_lighting() {
        let mut app = App::new().unwrap();
        app.s.is_study = true;
        app.editors[1] = Editor::study();
        let before = app.editor().shapes()[1].center;
        let view = emath::Rect::from_min_size(emath::Pos2::ZERO, emath::vec2(1200., 720.));
        let (screen, scale) = app.s.camera.project(view, before).unwrap();
        let hit = app.pick_object(view, screen);
        assert_eq!(hit, Some(Item::Shape(1)));
        app.choose(hit, false);
        let delta = app.s.camera.drag(emath::vec2(16., -8.), scale);
        for _ in 0..4 {
            app.begin_edit();
            app.translate(delta);
        }
        app.finish_edit();
        let after = app.editor().shapes()[1].center;
        assert!((after - before - 4. * delta).length() < 0.00001);
        app.s.camera.orbit(after, emath::vec2(44., 12.));
        let camera = app.s.camera;
        app.undo();
        assert_eq!(app.editor().shapes()[1].center, before);
        assert_eq!(app.s.camera, camera);
        assert!(!app.history.can_undo());
        app.step_edit(true);
        app.lights.select(Inspect::Sun);
        app.begin_edit();
        app.adjust(Field::Intensity, 3.5);
        app.adjust(Field::Temperature, 3750.);
        app.finish_edit();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("native.lightstudy");
        Project::capture(&app).write(&path).unwrap();
        let reopened = App::load(Some(&path)).unwrap();
        assert_eq!(reopened.editor().shapes()[1].center, after);
        assert_eq!(reopened.s.camera, camera);
        assert_eq!(reopened.s.lighting.sun.intensity, 3.5);
        assert_eq!(reopened.s.lighting.sun.kelvin, 3750.);
    }
}
