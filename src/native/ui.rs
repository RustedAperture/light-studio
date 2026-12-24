use super::*;
use controls::dropdown;
use gpui::component::{
    Disableable,
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
};
use gpui::{Div, MouseButton, component::slider::SliderEvent, div, rgba};
use shapes::Kind;

thread_local! { static ACCENT: std::cell::Cell<u32> = const { std::cell::Cell::new(0xd6d6d9) }; }
fn accent() -> u32 {
    ACCENT.get()
}
fn highlight() -> gpui::Rgba {
    rgba(accent() << 8 | 0x38)
}
pub fn apply_accent(cx: &mut gpui::App) {
    let theme = Theme::global_mut(cx);
    let colour = gpui::Hsla::from(rgb(accent()));
    theme.tokens.button_primary = colour.into();
    theme.tokens.button_primary_hover = colour.into();
    theme.tokens.button_primary_active = colour.into();
    theme.tokens.button_primary_foreground =
        gpui::Hsla::from(rgb(if colour.l > 0.53 { 0x171719 } else { 0xffffff })).into();
    theme.tokens.slider_bar = colour.into();
    theme.tokens.slider_thumb = colour.into();
}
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
    Shutter,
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
    StencilX,
    StencilY,
    StencilScale,
    StencilAngle,
    SkyRotation,
    LightPos(usize),
    Target(usize),
    Orbit(usize),
    Angles(usize),
    Roll,
    Dimension(usize),
    Radius,
    RingWidth,
    Falloff,
    Sharpness,
    Beam,
    GelStrength,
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
        let value = match field {
            Position(i)
            | Rotation(i)
            | Pivot(i)
            | LightPos(i)
            | Target(i)
            | Angles(i)
            | Joint(_, i) => handles::axis_value(i, value),
            _ => value,
        };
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
                if let Some(&Item::Figure(i)) = self.selection.last()
                    && matches!(field, Rotation(_))
                {
                    let f = &mut self.s.figures[i];
                    f.pose_mut().angles[0][axis] = value;
                    f.constrain_ground(self.r.rig_for(&f.model));
                }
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
                    source.kelvin = (value / 100.).round().clamp(20., 120.) * 100.
                }
            }
            SunSize => self.s.lighting.softness = value,
            Backdrop => self.s.lighting.backdrop_scale = value,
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
            Gel(i) => {
                let source = self.source(which).unwrap();
                source.gel.get_or_insert([1.; 3])[i] = value;
            }
            Finish(param) => {
                let m = self.selected_material();
                if param == surfaces::Param::Depth {
                    m.effects.tint.get_or_insert(m.color);
                }
                *param.value(m) = value;
            }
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
            LightPos(_) | Target(_) | Orbit(_) | Angles(_) | Roll | Dimension(_) | Radius
            | RingWidth | Falloff | Sharpness | Beam => {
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
            Exposure => *self.s.display.compensation() = value,
            Shutter => self.s.display.shutter_seconds = value,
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
    div().flex().items_center().gap(px(4.))
}
fn col() -> Div {
    div().flex().flex_col().gap(px(4.))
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
#[path = "ui/gizmo.rs"]
pub mod gizmo;
#[path = "ui/handles.rs"]
mod handles;
#[path = "ui/layout.rs"]
mod layout;
#[path = "ui/lights.rs"]
mod lights;
#[path = "ui/movement.rs"]
pub mod movement;
#[path = "ui/pose.rs"]
mod pose_panel;
#[path = "ui/rendering.rs"]
mod rendering;
#[path = "ui/room_tools.rs"]
pub mod room_tools;
#[path = "ui/rotation.rs"]
pub mod rotation;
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
            .text_size(px(12.))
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
                        if matches!(s.drag, Some(Drag::Build(..) | Drag::Opening(_))) {
                            if e.button != MouseButton::Left {
                                return;
                            }
                            let p = input::position(e.position);
                            if matches!(s.drag, Some(Drag::Opening(_))) {
                                s.wall_cursor(input::rect(w), p, cx);
                            } else {
                                s.build_pointer(input::rect(w), p, true, cx);
                            }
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
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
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
                        let menu = if matches!(s.desk.build.paint, Some(room_tools::Paint::Floor)) {
                            let studio = studio.clone();
                            menu.item(PopupMenuItem::new("Floor colour").on_click(
                                move |_, w, cx| {
                                    let _ = studio.update(cx, |s, cx| {
                                        s.switch_tab(Tab::Builder, cx);
                                        let target = controls::ColourTarget::Paint;
                                        let _ = s.colour_select(
                                            target,
                                            s.app.s.floor.color,
                                            "Floor colour",
                                            w,
                                            cx,
                                        );
                                        let picker = s.desk.colours[&target].clone();
                                        w.defer(cx, move |_, cx| {
                                            picker.update(cx, |p, cx| p.set_open(true, cx))
                                        });
                                    });
                                },
                            ))
                        } else {
                            menu
                        };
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
            && let Some(gizmo) = self.app.gizmo(rect, self.desk.gizmo.mode)
        {
            root = root.child(gizmo.draw(self.drag.as_ref(), input::position(w.mouse_position())));
            root = self.transform_bar(root, rect, cx);
        }
        root = self.app.guides(root, rect);
        let rect = window_rect;
        let is_compact = rect.width() < 900.;
        let is_above_tools =
            is_compact && self.app.tab == Tab::Builder && self.desk.build.detail.is_none();
        let toolbar = panel()
            .flex_row()
            .items_center()
            .when(is_above_tools, |d| d.bottom(px(108.)))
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
            if self.desk.build.is_idle() && self.app.selection.is_empty() {
                "Drag empty space to orbit"
            } else if self.desk.build.draft.is_some() || self.desk.build.start.is_some() {
                "Esc to cancel drawing"
            } else {
                "Click empty space to clear selection before orbiting"
            }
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
            .child(div().text_color(rgb(accent())).child(status));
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
                                .text_color(rgb(accent()))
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
    fn z_up_numeric_edits_preserve_renderer_coordinates_and_joint_limits() {
        let mut app = App::new().unwrap();
        let [_, y, z] = handles::XYZ;
        app.s.camera.orbit_point = Some(glam::Vec3::ZERO);
        app.adjust(Field::Pivot(y), 2.);
        app.adjust(Field::Pivot(z), 3.);
        assert_eq!(app.s.camera.orbit_point, Some(glam::vec3(0., 3., -2.)));
        app.adjust(Field::Rotation(z), 30.);
        app.adjust(Field::Rotation(y), 12.);
        assert_eq!(app.s.figures[0].pose().angles[0], glam::vec3(0., 30., -12.));
        let pose = app.s.figures[0].pose();
        assert_eq!(
            handles::axis_limits(y, pose.editable_range(3, y)),
            [-165., 15.]
        );
        app.adjust(Field::Joint(3, y), -120.);
        assert_eq!(app.s.figures[0].pose().angle(3).z, 120.);
    }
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
        assert_eq!(reopened.s.lighting.sun.kelvin, 3800.);
    }
}
