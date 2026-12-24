use super::*;
use controls::{CAMERA, check, segments, setting_tip, stack};
use display::ToneCurve;
use gpui::component::input::{Input, InputEvent, InputState};

fn with_help(control: Div, section: &str, key: &str) -> Div {
    row()
        .child(control.flex_1().min_w_0())
        .child(setting_tip(CAMERA, section, key))
}

impl App {
    fn aim_camera(&mut self) {
        let c = self.s.camera;
        let pivot = c.orbit_point.unwrap_or_else(|| self.orbit_selection());
        if let Some(direction) = (pivot - c.position).try_normalize() {
            self.s.camera.yaw = direction.x.atan2(-direction.z);
            self.s.camera.pitch = direction.y.clamp(-1., 1.).asin().clamp(-1.56, 1.56);
        }
    }
    fn is_view_name_available(&self, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty() && !self.nav.views.iter().any(|(n, _)| n.trim() == name)
    }
    fn save_view(&mut self, name: &str) -> bool {
        if !self.is_view_name_available(name) {
            return false;
        }
        self.begin_edit();
        self.nav.views.push((name.trim().to_owned(), self.s.camera));
        self.finish_edit();
        true
    }
}
impl Studio {
    fn store_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.desk.view_name.as_ref() else {
            return;
        };
        if self.app.save_view(&input.read(cx).value()) {
            input.update(cx, |input, cx| input.set_value("", w, cx));
            self.focus.focus(w, cx);
            cx.notify();
        }
    }
    pub fn views(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let name = self.desk.view_name.get_or_insert_with(|| {
            let input = cx.new(|cx| InputState::new(w, cx).placeholder("View name"));
            cx.subscribe_in(&input, w, |s, _, event: &InputEvent, w, cx| match event {
                InputEvent::PressEnter { .. } => s.store_view(w, cx),
                InputEvent::Focus => {
                    s.keys.clear();
                    if s.is_moving && s.drag.is_none() {
                        s.release(cx);
                    }
                }
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
            input
        });
        let value = name.read(cx).value();
        let is_available = self.app.is_view_name_available(&value);
        let mut body = stack().child(
            row()
                .child(div().flex_1().min_w_0().child(Input::new(name).xsmall()))
                .child(
                    action("Save")
                        .disabled(!is_available)
                        .tooltip("Save the current framing")
                        .on_click(cx.listener(|s, _, w, cx| s.store_view(w, cx))),
                ),
        );
        if !is_available && !value.trim().is_empty() {
            body = body.child(
                div()
                    .text_color(rgb(accent()))
                    .text_size(px(12.))
                    .child("View name already in use"),
            );
        }
        let mut views = stack()
            .gap(px(2.))
            .bg(rgb(0x171719))
            .p(px(4.))
            .rounded(px(5.));
        for (i, (name, camera)) in self.app.nav.views.iter().enumerate() {
            let is_current = *camera == self.app.s.camera;
            views = views.child(
                row()
                    .id(("saved-view", i))
                    .gap(px(2.))
                    .child(
                        choice(("view", i), name.clone(), is_current)
                            .tooltip(name.clone())
                            .disabled(self.app.nav.is_locked)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.app.s.camera = s.app.nav.views[i].1;
                                s.submit(false);
                                cx.notify();
                            })),
                    )
                    .child(
                        icon_button("refresh-cw", "Update view", false)
                            .disabled(is_current)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.app.begin_edit();
                                s.app.nav.views[i].1 = s.app.s.camera;
                                s.app.finish_edit();
                                cx.notify();
                            })),
                    )
                    .child(
                        icon_button("trash", "Delete view", false).on_click(cx.listener(
                            move |s, _, _, cx| {
                                s.app.begin_edit();
                                s.app.nav.views.remove(i);
                                s.app.finish_edit();
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        if !self.app.nav.views.is_empty() {
            body = body.child(views);
        }
        body
    }
    pub fn camera_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.app.s.camera;
        let is_locked = self.app.nav.is_locked;
        let mut body = stack().child(
            row()
                .child(check("Lock camera", is_locked, cx, |a, v| {
                    a.nav.is_locked = v
                }))
                .child(setting_tip(CAMERA, "Framing", "Lock"))
                .child(div().flex_1())
                .child(
                    action("Home")
                        .disabled(is_locked)
                        .tooltip("Restore the starting view")
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.app.s.camera = camera::Camera {
                                lens: s.app.s.camera.lens.map(|_| Default::default()),
                                ..Default::default()
                            };
                            s.submit(false);
                            cx.notify();
                        })),
                ),
        );
        let projection = segments(
            "projection",
            [("Perspective", !c.is_ortho), ("Orthographic", c.is_ortho)],
            cx,
            |s, i, cx| {
                s.app.s.camera.is_ortho = i == 1;
                s.submit(false);
                cx.notify();
            },
        )
        .disabled(is_locked);
        body = body.child(with_help(div().child(projection), "Framing", "Projection"));
        if !c.is_ortho
            && let Some(l) = c.lens
        {
            body = body
                .child(self.control(Field::Focal, "Focal length", l.focal_mm, [5., 600.], w, cx))
                .child(self.control(Field::Aperture, "Aperture", l.aperture, [0.7, 64.], w, cx))
                .child(self.control(Field::Focus, "Focus", l.focus_m, [0.01, 1000.], w, cx))
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .child("Shift-click a surface to focus"),
                )
                .child(check(
                    "Sharp preview",
                    self.app.nav.is_sharp_preview,
                    cx,
                    |a, v| a.nav.is_sharp_preview = v,
                ));
            let [h, v] = l.angles();
            body = body
                .child(heading("Sensor"))
                .child(self.control(Field::SensorWidth, "Width", l.sensor.x, [1., 120.], w, cx))
                .child(self.control(Field::SensorHeight, "Height", l.sensor.y, [1., 120.], w, cx))
                .child(self.control(
                    Field::Ratio,
                    "Aspect ratio",
                    l.sensor.x / l.sensor.y,
                    [0.2, 5.],
                    w,
                    cx,
                ))
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(format!("Field of view   {h:.1}° × {v:.1}°")),
                )
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .child("Enter 3:2 or 16:9 to keep the diagonal"),
                );
        } else {
            let (field, label, key, value, limits) = if c.is_ortho {
                (
                    Field::OrthoHeight,
                    "Visible height",
                    "Visible height",
                    c.height,
                    [0.25, 16.],
                )
            } else {
                (
                    Field::Zoom,
                    "Field of view",
                    "Vertical field of view",
                    c.fov,
                    [10., 110.],
                )
            };
            body = body.child(with_help(
                self.control(field, label, value, limits, w, cx),
                "Framing",
                key,
            ));
            if !c.is_ortho {
                body = body.child(
                    action("Enable physical camera")
                        .disabled(is_locked)
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.edit(cx, |a| {
                                let camera = &mut a.s.camera;
                                camera.lens = Some(camera::Lens {
                                    focal_mm: 24. / camera.span(),
                                    ..Default::default()
                                });
                            });
                        })),
                );
            }
        }
        let projection = self
            .desk
            .group("projection-group", "Projection", true, true, body, cx);
        let mut body = stack();
        let view = c.frame(input::rect(w));
        let orbit = segments(
            "orbit",
            [
                ("Surface", c.orbit_point.is_none() && !c.is_orbit_selection),
                ("Selection", c.orbit_point.is_none() && c.is_orbit_selection),
                ("Point", c.orbit_point.is_some()),
            ],
            cx,
            move |s, i, cx| {
                let point = (i == 2).then(|| s.app.orbit_target(view));
                s.app.s.camera.orbit_point = point;
                s.app.s.camera.is_orbit_selection = i == 1;
                cx.notify();
            },
        )
        .disabled(is_locked);
        body = body.child(with_help(
            stack().child(orbit).child(
                action("Aim")
                    .disabled(is_locked)
                    .tooltip("Centre the fixed point or selected object")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.app.aim_camera();
                        s.submit(false);
                        cx.notify();
                    })),
            ),
            "Navigation",
            "Orbit target",
        ));
        if let Some(point) = c.orbit_point {
            body = body.child(with_help(
                self.axes(Field::Pivot, point, [-100., 100.], cx),
                "Navigation",
                "Pivot X / Y / Z",
            ));
        }
        let orbit = self
            .desk
            .group("orbit-group", "Orbit target", true, true, body, cx);
        let framing = self.desk.group(
            "framing",
            "Framing",
            false,
            true,
            stack().child(projection).child(orbit),
            cx,
        );
        let mut body = stack().child(with_help(
            self.control(
                Field::FlySpeed,
                "Fly speed",
                self.app.nav.speed,
                [0.1, 15.],
                w,
                cx,
            ),
            "Navigation",
            "Fly speed",
        ));
        body = body.child(
            self.desk.group(
                "nav-shortcuts",
                "Navigation shortcuts",
                true,
                false,
                stack()
                    .text_color(rgb(MUTED))
                    .text_size(px(12.))
                    .child("Drag empty space to orbit")
                    .child("Right-drag to look · Scroll to zoom")
                    .child("WASD to fly · Space to rise")
                    .child("Hold Ctrl while looking to descend"),
                cx,
            ),
        );
        let navigation = self
            .desk
            .group("navigation", "Navigation", false, false, body, cx);
        let d = self.app.s.display;
        let mut body = stack();
        let mut balance = stack();
        let exposure = "Exposure and colour";
        body = body.child(with_help(
            check("Auto exposure", d.is_auto, cx, |a, v| {
                a.s.display.is_auto = v
            }),
            exposure,
            "Auto exposure",
        ));
        let shutter = if d.is_auto {
            row()
                .child("Shutter speed")
                .child(div().flex_1())
                .child(div().text_color(rgb(MUTED)).child("Auto"))
        } else {
            self.control(
                Field::Shutter,
                "Shutter speed",
                d.shutter_seconds,
                display::Display::SHUTTER_RANGE,
                w,
                cx,
            )
        };
        body = body.child(with_help(shutter, exposure, "Shutter speed"));
        if !d.is_auto {
            body = body.child(self.control(Field::Iso, "ISO", d.iso, [25., 102400.], w, cx));
        }
        for (field, label, key, value, limits) in [
            (
                Field::Exposure,
                if d.is_auto {
                    "Compensation"
                } else {
                    "Exposure trim"
                },
                "Exposure compensation",
                if d.is_auto { d.auto_stops } else { d.stops },
                [-20., 12.],
            ),
            (
                Field::WhiteBalance,
                "White balance",
                "White balance",
                d.kelvin,
                [2000., 12000.],
            ),
            (Field::Tint, "Tint", "White balance tint", d.tint, [-1., 1.]),
        ] {
            let control = with_help(
                self.control(field, label, value, limits, w, cx),
                exposure,
                key,
            );
            if field == Field::Exposure {
                body = body.child(control);
            } else {
                balance = balance.child(control);
            }
        }
        const CURVES: [(ToneCurve, &str); 3] = [
            (ToneCurve::Reinhard, "Reinhard"),
            (ToneCurve::Linear, "Linear"),
            (ToneCurve::Filmic, "Filmic"),
        ];
        let curves = segments(
            "tone",
            CURVES.map(|(mode, label)| (label, d.curve == mode)),
            cx,
            |s, i, cx| s.edit(cx, |a| a.s.display.curve = CURVES[i].0),
        );
        let exposure_body = body.child(with_help(div().child(curves), exposure, "Tone mapping"));
        let balance = balance.child(action("Reset exposure and colour").on_click(cx.listener(
            |s, _, _, cx| {
                s.edit(cx, |a| {
                    a.s.display = display::Display {
                        is_auto: a.s.camera.lens.is_some(),
                        shutter_seconds: display::Display::DAYLIGHT_SECONDS,
                        ..Default::default()
                    }
                })
            },
        )));
        let aids = stack()
            .child(with_help(
                check("Highlight clipping", d.is_clipping_visible, cx, |a, v| {
                    a.s.display.is_clipping_visible = v
                }),
                exposure,
                "Highlight clipping",
            ))
            .child(
                stack()
                    .child(
                        row()
                            .child(check("Greyscale", self.app.s.is_greyscale, cx, |a, v| {
                                a.s.is_greyscale = v
                            }))
                            .child(setting_tip(CAMERA, "View aids", "Greyscale")),
                    )
                    .child(
                        row()
                            .child(check("Hide guides", self.app.nav.is_clean, cx, |a, v| {
                                a.nav.is_clean = v
                            }))
                            .child(setting_tip(CAMERA, "View aids", "Hide guides")),
                    ),
            );
        stack()
            .child(
                self.desk
                    .group("exposure", "Exposure", false, true, exposure_body, cx),
            )
            .child(framing)
            .child(
                self.desk
                    .group("white-balance", "White balance", false, true, balance, cx),
            )
            .child(self.desk.group("aids", "View aids", false, false, aids, cx))
            .child(navigation)
            .child(controls::guide(&self.desk, "camera-guide", CAMERA, cx))
    }
}
#[test]
fn saved_views_keep_unique_names_framing_and_undo_independent_of_navigation() {
    let mut app = App::new().unwrap();
    let original = app.s.camera;
    assert!(app.save_view("  Portrait  "));
    app.s.camera.fov = 60.;
    for name in ["", "   ", "Portrait", "  Portrait  "] {
        assert!(!app.save_view(name));
    }
    assert_eq!(app.nav.views, vec![("Portrait".into(), original)]);
    app.undo();
    assert!(app.nav.views.is_empty());
    assert_eq!(app.s.camera.fov, 60.);
    app.step_edit(true);
    assert_eq!(app.nav.views[0].1, original);
}
#[test]
fn point_orbit_centres_the_pivot_without_moving_the_eye() {
    let mut app = App::new().unwrap();
    let eye = app.s.camera.position;
    let target = glam::vec3(1., 0.6, -2.);
    app.s.camera.orbit_point = Some(target);
    app.aim_camera();
    assert_eq!(app.s.camera.position, eye);
    assert!(
        app.s
            .camera
            .forward()
            .abs_diff_eq((target - eye).normalize(), 1e-5)
    );
}
