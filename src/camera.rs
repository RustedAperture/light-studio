use eframe::egui::{self, Key, Pos2, Rect, Ui, Vec2, vec2};
use glam::{Vec3, vec3};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    position: Vec3,
    yaw: f32,
    pitch: f32,
    fov: f32,
    height: f32,
    is_ortho: bool,
    #[serde(default)]
    pub orbit_point: Option<Vec3>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: vec3(0., 1.14, 5.),
            yaw: 0.,
            pitch: 0.,
            fov: 2. * 0.325_f32.atan().to_degrees(),
            height: 3.25,
            is_ortho: false,
            orbit_point: None,
        }
    }
}

impl Camera {
    pub fn is_valid(self) -> bool {
        self.position.is_finite()
            && self.orbit_point.is_none_or(|p| p.is_finite())
            && self.yaw.is_finite()
            && (-1.56..=1.56).contains(&self.pitch)
            && (10.0..=110.0).contains(&self.fov)
            && (0.25..=16.).contains(&self.height)
    }

    fn right(self) -> Vec3 {
        vec3(self.yaw.cos(), 0., self.yaw.sin())
    }
    fn forward(self) -> Vec3 {
        self.right().cross(Vec3::NEG_Y) * self.pitch.cos() + Vec3::Y * self.pitch.sin()
    }
    fn up(self) -> Vec3 {
        self.right().cross(self.forward())
    }
    fn span(self) -> f32 {
        if self.is_ortho {
            self.height
        } else {
            2. * (self.fov.to_radians() * 0.5).tan()
        }
    }
    pub fn uniforms(self, is_greyscale: bool, ao: f32, backdrop_scale: f32) -> [f32; 16] {
        // Orthographic rays are parallel. Project the backdrop with the saved
        // perspective field of view so it stays independent of world zoom.
        let backdrop_scale = if self.is_ortho {
            backdrop_scale * self.height / (2. * (self.fov.to_radians() * 0.5).tan())
        } else {
            backdrop_scale
        };
        let mut result = [0.; 16];
        for (dst, src) in result.as_chunks_mut::<4>().0.iter_mut().zip([
            self.position.extend(self.is_ortho as u8 as f32),
            self.forward().extend(is_greyscale as u8 as f32),
            (self.right() * self.span()).extend(ao),
            (self.up() * self.span()).extend(backdrop_scale),
        ]) {
            dst.copy_from_slice(&src.to_array());
        }
        result
    }
    fn plane(self, v: Vec2) -> Vec3 {
        self.right() * v.x - self.up() * v.y
    }
    pub fn ray(self, view: Rect, pos: Pos2) -> (Vec3, Vec3) {
        let offset = self.plane(pos - view.center()) * (self.span() / view.height());
        if self.is_ortho {
            (self.position + offset, self.forward())
        } else {
            (self.position, (self.forward() + offset).normalize())
        }
    }
    pub fn project(self, view: Rect, p: Vec3) -> Option<(Pos2, f32)> {
        let v = p - self.position;
        let depth = v.dot(self.forward());
        if depth <= 0.001 {
            return None;
        }
        let scale = view.height() / self.span() / if self.is_ortho { 1. } else { depth };
        let pos = view.center() + vec2(v.dot(self.right()), -v.dot(self.up())) * scale;
        Some((pos, scale))
    }
    pub fn relative_to(mut self, origin: Vec3, scale: f32) -> Self {
        self.position = (self.position - origin) / scale;
        self.height /= scale;
        self
    }
    pub fn drag(self, delta: Vec2, scale: f32) -> Vec3 {
        self.plane(delta) / scale
    }
    pub fn axis(self, i: usize) -> Vec2 {
        let v = vec2(self.right()[i], -self.up()[i]);
        if v.length() < 0.15
            || (i == 2
                && v.normalized()
                    .dot(vec2(self.right().x, -self.up().x).normalized())
                    > 0.85)
        {
            vec2(-1., 1.).normalized()
        } else {
            v.normalized()
        }
    }
    fn orbit(&mut self, pivot: Vec3, drag: Vec2) {
        // Keep the pivot fixed in view space, even for off-centre compositions.
        let offset = self.position - pivot;
        let local = vec3(
            offset.dot(self.right()),
            offset.dot(self.up()),
            offset.dot(self.forward()),
        );
        self.yaw -= drag.x * 0.005;
        self.pitch = (self.pitch + drag.y * 0.005).clamp(-1.56, 1.56);
        self.position =
            pivot + self.right() * local.x + self.up() * local.y + self.forward() * local.z;
    }

    fn fly(&mut self, look: Vec2, keys: Vec3, dt: f32, speed: f32) {
        self.yaw += look.x * 0.003;
        self.pitch = (self.pitch - look.y * 0.003).clamp(-1.56, 1.56);
        let right = self.right();
        let movement = right * keys.x + Vec3::Y * keys.y + right.cross(Vec3::NEG_Y) * keys.z;
        self.position += movement.normalize_or_zero() * dt.min(0.05) * speed;
    }
}

pub const fn default_speed() -> f32 {
    2.
}
pub struct Navigation {
    pub speed: f32,
    pub is_looking: bool,
    pub is_clean: bool,
    pub is_locked: bool,
    name: String,
    pub views: Vec<(String, Camera)>,
}
impl Default for Navigation {
    fn default() -> Self {
        Self {
            speed: default_speed(),
            is_looking: false,
            is_clean: false,
            is_locked: false,
            name: String::new(),
            views: Vec::new(),
        }
    }
}
impl Navigation {
    pub fn input(&mut self, ctx: &egui::Context, view: Rect, camera: &mut Camera) -> bool {
        use egui::{PointerButton, ViewportCommand, viewport::CursorGrab};
        let enabled =
            !self.is_locked && !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx);
        let is_over_window = ctx
            .pointer_hover_pos()
            .and_then(|pos| ctx.layer_id_at(pos))
            .is_some_and(|layer| layer.order != egui::Order::Background);
        let was_looking = self.is_looking;
        let old = *camera;
        ctx.input(|i| {
            let inside = !is_over_window && i.pointer.hover_pos().is_some_and(|p| view.contains(p));
            let active = enabled && i.focused && !i.pointer.primary_down();
            self.is_looking = active
                && i.pointer.secondary_down()
                && !i.key_pressed(Key::Escape)
                && (was_looking || (inside && i.pointer.button_pressed(PointerButton::Secondary)));
            if !active || !(self.is_looking || inside) {
                return;
            }
            let look = if was_looking && self.is_looking {
                i.pointer.motion().unwrap_or_else(|| i.pointer.delta())
            } else {
                Vec2::ZERO
            };
            let key = |k| i.key_down(k) as u8 as f32;
            let keys = vec3(
                key(Key::D) - key(Key::A),
                key(Key::Space) - i.modifiers.ctrl as u8 as f32,
                key(Key::W) - key(Key::S),
            );
            camera.fly(look, keys, i.stable_dt, self.speed);
            if inside {
                let scroll = i.smooth_scroll_delta().y;
                if camera.is_ortho {
                    camera.height = (camera.height * (-scroll * 0.002).exp()).clamp(0.25, 16.);
                } else {
                    camera.fov = (camera.fov - scroll * 0.06).clamp(10., 110.);
                }
            }
        });
        if was_looking != self.is_looking {
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(if self.is_looking {
                CursorGrab::Locked
            } else {
                CursorGrab::None
            }));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(!self.is_looking));
        }
        if self.is_looking {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        let moving = old != *camera;
        if moving {
            ctx.request_repaint();
        }
        moving
    }

    pub fn orbit_drag(
        &self,
        camera: &mut Camera,
        selection: Vec3,
        surface: &egui::Response,
    ) -> bool {
        if self.is_locked || !surface.dragged_by(egui::PointerButton::Primary) {
            return false;
        }
        let delta = surface.drag_delta();
        if delta == Vec2::ZERO {
            return false;
        }
        camera.orbit(camera.orbit_point.unwrap_or(selection), delta);
        true
    }

    pub fn point_handle(&self, ui: &mut Ui, view: Rect, camera: &mut Camera) {
        let Some(point) = camera.orbit_point else {
            return;
        };
        let Some((pos, scale)) = camera.project(view, point) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(view);
        painter.circle(
            pos,
            10.,
            egui::Color32::from_black_alpha(155),
            (1.6, crate::GOLD),
        );
        for axis in [Vec2::X, Vec2::Y] {
            painter.line_segment([pos - axis * 15., pos + axis * 15.], (1.4, crate::GOLD));
        }
        if !self.is_locked {
            let handle = ui
                .interact(
                    Rect::from_center_size(pos, Vec2::splat(30.)).intersect(view),
                    ui.id().with("orbit-point"),
                    egui::Sense::drag(),
                )
                .on_hover_cursor(egui::CursorIcon::Grab);
            if handle.dragged_by(egui::PointerButton::Primary) {
                camera.orbit_point = Some(point + camera.drag(handle.drag_delta(), scale));
            }
        }
    }

    pub fn controls(&mut self, ui: &mut Ui, camera: &mut Camera, selection: Vec3) {
        ui.horizontal(|ui| {
            crate::controls::switch(ui, &mut self.is_locked, "Lock");
            crate::inspector::help(ui, crate::inspector::CAMERA, "Lock");
            if ui
                .add_enabled(!self.is_locked, egui::Button::new("Home"))
                .clicked()
            {
                *camera = Camera::default();
            }
        });
        ui.add_enabled_ui(!self.is_locked, |ui| {
            ui.spacing_mut().item_spacing = vec2(4., 5.);
            ui.horizontal(|ui| {
                ui.label("Orbit");
                if ui
                    .selectable_label(camera.orbit_point.is_none(), "Selection")
                    .clicked()
                {
                    camera.orbit_point = None;
                }
                if ui
                    .selectable_label(camera.orbit_point.is_some(), "Point")
                    .clicked()
                {
                    camera.orbit_point.get_or_insert(selection);
                }
                if ui
                    .button("Aim")
                    .on_hover_text("Centre the orbit target in the view")
                    .clicked()
                {
                    let offset = camera.orbit_point.unwrap_or(selection) - camera.position;
                    if let Some(dir) = offset.try_normalize() {
                        camera.yaw = dir.x.atan2(-dir.z);
                        camera.pitch = dir.y.clamp(-1., 1.).asin().clamp(-1.56, 1.56);
                    }
                }
            });
            if let Some(p) = &mut camera.orbit_point {
                ui.horizontal(|ui| {
                    for (axis, label) in ["X ", "Y ", "Z "].into_iter().enumerate() {
                        ui.add(
                            egui::DragValue::new(&mut p[axis])
                                .custom_formatter(crate::inspector::cm)
                                .custom_parser(crate::inspector::parse_cm)
                                .prefix(label)
                                .speed(0.01)
                                .fixed_decimals(2),
                        );
                    }
                });
                ui.small("Pivot · cm");
            }
        });
        ui.collapsing("Navigation shortcuts", |ui| {
            ui.label("Left-drag empty space to orbit.");
            ui.label("Hold right-click to look · WASD to fly");
            ui.label("Space up · Ctrl down · Wheel to zoom");
        });
        ui.separator();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;

            crate::controls::slider_row(
                ui,
                |ui| {
                    ui.label("Fly speed · cm/s");
                },
                egui::Slider::new(&mut self.speed, 0.1..=15.)
                    .logarithmic(true)
                    .custom_formatter(crate::inspector::cm)
                    .custom_parser(crate::inspector::parse_cm),
            );
            ui.add_enabled_ui(!self.is_locked, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut camera.is_ortho, false, "Perspective");
                    ui.selectable_value(&mut camera.is_ortho, true, "Orthographic");
                    crate::inspector::help(ui, crate::inspector::CAMERA, "Projection");
                });
                if camera.is_ortho {
                    crate::controls::slider_row(
                        ui,
                        |ui| {
                            ui.label("Height");
                        },
                        egui::Slider::new(&mut camera.height, 0.25..=16.)
                            .logarithmic(true)
                            .custom_formatter(crate::inspector::cm)
                            .custom_parser(crate::inspector::parse_cm)
                            .suffix(" cm"),
                    );
                } else {
                    crate::controls::slider_row(
                        ui,
                        |ui| {
                            ui.label("Field of view");
                        },
                        egui::Slider::new(&mut camera.fov, 10.0..=110.)
                            .clamping(egui::SliderClamping::Edits)
                            .fixed_decimals(1)
                            .suffix("°"),
                    );
                }
            });
        });
    }
    pub fn saved_views(&mut self, ui: &mut Ui, camera: &mut Camera) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .desired_width(132.)
                    .hint_text("View name"),
            );
            let name = self.name.trim();
            let unique = !name.is_empty() && !self.views.iter().any(|(n, _)| n == name);
            if ui
                .add_enabled(unique, egui::Button::new("Save"))
                .on_disabled_hover_text("Enter a new name")
                .clicked()
            {
                self.views.push((name.to_owned(), *camera));
                self.name.clear();
            }
        });
        self.views.retain_mut(|(name, view)| {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.is_locked, |ui| {
                    if ui
                        .add_sized([102., 20.], egui::Button::new(name.as_str()).truncate())
                        .on_hover_text(name.as_str())
                        .clicked()
                    {
                        *camera = *view;
                    }
                });
                if ui.button("Update").clicked() {
                    *view = *camera;
                }
                !ui.button("×").on_hover_text("Remove view").clicked()
            })
            .inner
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput, pos2};
    #[test]
    fn backdrop_uses_the_same_angular_scale_across_camera_modes() {
        let camera = Camera::default();
        let reference = camera.uniforms(false, 0., 1.);
        for (is_ortho, height) in [(false, 3.), (true, 1.), (true, 6.)] {
            let c = Camera {
                is_ortho,
                height,
                ..camera
            };
            let data = c.uniforms(false, 2., 0.5);
            assert_eq!(data[11], 2.);
            assert!((data[13] / data[15] - 2. * reference[13]).abs() < 1e-5);
        }
    }

    #[test]
    fn projected_points_match_pick_rays_and_drag() {
        let view = Rect::from_min_size(pos2(180., 54.), vec2(900., 660.));
        for is_ortho in [false, true] {
            let c = Camera {
                position: vec3(2.1, 2.5, 3.9),
                yaw: -0.48,
                pitch: -0.3,
                fov: 49.,
                height: 2.5,
                is_ortho,
                orbit_point: None,
            };
            let light = vec3(0.5, 1.8, 1.5);
            let (pixel, scale) = c.project(view, light).unwrap();
            let offset = vec3(0.8, 0.3, -0.9);
            let local = c.relative_to(offset, 0.7);
            let joint = (light - offset) / 0.7;
            assert!(local.project(view, joint).unwrap().0.distance(pixel) < 0.001);
            let (eye, ray) = c.ray(view, pixel);
            assert!((light - eye).cross(ray).length() < 1e-5);
            let drag = vec2(43., -17.);
            let (moved, _) = c.project(view, light + c.drag(drag, scale)).unwrap();
            assert!(moved.distance(pixel + drag) < 0.001);
            assert!(c.project(view, c.position - c.forward()).is_none());
        }
    }
    #[test]
    fn orbit_preserves_distance_and_screen_position_for_an_off_axis_pivot() {
        let view = Rect::from_min_size(pos2(40., 0.), vec2(900., 660.));
        let pivot = vec3(0.55, 1.5, -0.6);
        for is_ortho in [false, true] {
            let mut camera = Camera {
                is_ortho,
                ..Default::default()
            };
            let pixel = camera.project(view, pivot).unwrap().0;
            let distance = camera.position.distance(pivot);
            for drag in [vec2(155., -76.), vec2(12., 2000.), vec2(-910., -3200.)] {
                camera.orbit(pivot, drag);
                assert!(camera.is_valid());
                assert!(camera.project(view, pivot).unwrap().0.distance(pixel) < 0.001);
                assert!((camera.position.distance(pivot) - distance).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn displaying_camera_controls_preserves_saved_precision() {
        let ctx = Context::default();
        let mut nav = Navigation::default();
        let mut camera = Camera::default();
        let before = camera;
        let _ = ctx.run_ui(RawInput::default(), |ui| {
            nav.controls(ui, &mut camera, Vec3::Y)
        });
        assert_eq!(camera, before);
    }

    #[test]
    fn movement_uses_heading_even_at_steep_pitch() {
        let mut c = Camera {
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 1.5,
            ..Default::default()
        };
        let start = c.position;
        c.fly(Vec2::ZERO, Vec3::Z, 0.05, 2.);
        assert!(c.position.distance(start + Vec3::X * 0.1) < 1e-5);
        c.fly(Vec2::ZERO, Vec3::Y, 0.05, 4.);
        assert!((c.position.y - start.y - 0.2).abs() < 1e-5);
    }
    #[test]
    fn wheel_reframes_only_over_an_unlocked_view() {
        let view = Rect::from_min_size(pos2(180., 0.), vec2(720., 540.));
        for (inside, locked, ortho, covered) in [
            (true, false, false, false),
            (true, false, true, false),
            (false, false, false, false),
            (true, true, false, false),
            (true, false, false, true),
        ] {
            let ctx = Context::default();
            if covered {
                let _ = ctx.run_ui(RawInput::default(), |ui| {
                    egui::Window::new("Inspector")
                        .fixed_pos(view.center() - vec2(20., 20.))
                        .show(ui.ctx(), |ui| {
                            ui.set_min_size(vec2(100., 100.));
                        });
                });
            }
            let mut nav = Navigation {
                is_locked: locked,
                ..Default::default()
            };
            let mut camera = Camera {
                is_ortho: ortho,
                ..Default::default()
            };
            let initial = camera;
            let events = vec![
                Event::PointerMoved(if inside {
                    view.center()
                } else {
                    pos2(40., 50.)
                }),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., 5.),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                },
            ];
            let _ = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    nav.input(ui.ctx(), view, &mut camera);
                },
            );
            assert_eq!(camera.position, initial.position);
            assert_eq!(
                camera.height < initial.height,
                inside && !covered && !locked && ortho
            );
            assert_eq!(
                camera.fov < initial.fov,
                inside && !covered && !locked && !ortho
            );
        }
    }
    #[test]
    fn right_drag_releases_and_lock_blocks_flight() {
        let mut nav = Navigation::default();
        let mut c = Camera::default();
        let ctx = Context::default();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let pos = view.center();
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let run = |nav: &mut Navigation, c: &mut Camera, events| {
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(view),
                    events,
                    ..Default::default()
                },
                |ui| {
                    nav.input(ui.ctx(), view, c);
                },
            );
        };
        run(
            &mut nav,
            &mut c,
            vec![Event::PointerMoved(pos), button(true)],
        );
        let motion = Event::MouseMoved(vec2(15., -32.));
        run(&mut nav, &mut c, vec![motion.clone()]);
        assert!(nav.is_looking && c.yaw > 0. && c.pitch > 0.);
        run(&mut nav, &mut c, vec![button(false)]);
        assert!(!nav.is_looking);
        nav.is_locked = true;
        let old = c;
        run(
            &mut nav,
            &mut c,
            vec![
                button(true),
                motion,
                Event::Key {
                    key: Key::W,
                    physical_key: Some(Key::W),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(old, c);
        assert!(!nav.is_looking);
    }
}
