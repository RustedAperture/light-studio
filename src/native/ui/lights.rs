use super::*;
use Field::*;
use controls::{LIGHT, check, setting_tip, stack};
use glam::Vec3;

fn angles(l: &Lamp) -> Vec3 {
    let o = l.orbit();
    let roll = if let Emitter::Area { roll, .. } = l.emitter {
        roll
    } else {
        l.spot_roll
    };
    Vec3::new(-o.altitude, o.azimuth, roll)
}
pub fn adjust_lamp(l: &mut Lamp, field: Field, value: f32) {
    match field {
        LightPos(i) => {
            let mut p = l.position;
            p[i] = value;
            l.move_to(p);
        }
        Target(i) => l.target[i] = value,
        Orbit(i) => {
            let mut o = l.orbit();
            match i {
                0 => o.distance = value,
                1 => o.altitude = value,
                _ => o.azimuth = value,
            }
            l.vertical_azimuth = o.azimuth;
            l.position = o.position(l.target);
        }
        Angles(2) => {
            if let Emitter::Area { roll, .. } = &mut l.emitter {
                *roll = value;
            } else {
                l.spot_roll = value;
            }
        }
        Angles(i) => {
            let mut a = angles(l);
            a[i] = value;
            l.rotate(a);
        }
        Dimension(i) => {
            if let Emitter::Area { size, .. } = &mut l.emitter {
                size[i] = value
            }
        }
        RingWidth => {
            if let Emitter::Area {
                ring_width, size, ..
            } = &mut l.emitter
            {
                *ring_width = (2. * value / size.x).clamp(0.02, 0.99)
            }
        }
        Radius => l.radius = value,
        Falloff => {
            if let Emitter::Area { falloff, .. } = &mut l.emitter {
                *falloff = value
            }
        }
        Sharpness => l.sharpness = value,
        Beam => {
            if let Emitter::Spot { spread, .. } = &mut l.emitter {
                *spread = value
            }
        }
        _ => unreachable!(),
    }
}
fn target_name(a: &App, target: Option<AimTarget>) -> String {
    match target {
        None => "Manual point".into(),
        Some(AimTarget::Mannequin(i)) => format!("{} · {}", i + 1, a.s.figures[i].model),
        Some(AimTarget::Shape { is_study, index }) => format!(
            "{:?} {}{}",
            a.editors[is_study as usize].shapes()[index].kind,
            index + 1,
            if is_study != a.s.is_study {
                " · other stage"
            } else {
                ""
            }
        ),
    }
}
impl Studio {
    pub fn light_list(&self, cx: &mut Context<Self>) -> Div {
        let a = &self.app;
        let l = &a.s.lighting;
        let is_local = matches!(a.lights.selected, Inspect::Lamp(_));
        let count = a.lights.additional.len() + 1;
        let title = if count == 1 {
            "Sources".into()
        } else {
            format!("{count} selected")
        };
        let body = stack().child(
            row().justify_between().child(title).child(
                row()
                    .gap(px(1.))
                    .child(
                        icon_button("trash", "Delete selected lights", false)
                            .opacity(if is_local { 1. } else { 0.35 })
                            .on_click(cx.listener(|s, _, _, cx| {
                                if matches!(s.app.lights.selected, Inspect::Lamp(_)) {
                                    s.edit(cx, |a| a.lights.delete(&mut a.s.lighting));
                                }
                            })),
                    )
                    .child(dropdown(
                        icon_button("plus", "Add light", false)
                            .disabled(l.lamps.len() >= lighting::MAX_LAMPS),
                        [
                            ("Spot", Lamp::spot as fn() -> Lamp),
                            ("Area", Lamp::area),
                            ("Point", Lamp::point),
                        ]
                        .map(|(name, make)| (name.to_string(), false, make)),
                        cx,
                        |s, make, _, cx| {
                            s.switch_tab(Tab::Lights, cx);
                            s.edit(cx, |a| a.lights.add(&mut a.s.lighting, make()));
                        },
                    )),
            ),
        );
        let mut list = stack()
            .gap(px(2.))
            .p(px(4.))
            .rounded(px(5.))
            .bg(rgb(0x171719));
        let lights = [
            (Inspect::Sun, "Sun".into(), l.sun),
            (Inspect::Sky, "Sky".into(), l.sky),
        ]
        .into_iter()
        .chain(
            l.lamps
                .iter()
                .enumerate()
                .map(|(i, l)| (Inspect::Lamp(i), l.label(i), l.source)),
        );
        for (index, (id, label, source)) in lights.enumerate() {
            let is_selected = a.lights.selected == id
                || matches!(id,Inspect::Lamp(i) if a.lights.additional.contains(&i));
            let editing = if let Inspect::Lamp(i) = id {
                self.entry(Entry::Name(i))
            } else {
                None
            };
            let name = editing.unwrap_or_else(|| {
                row().min_w_0().flex_1().child(
                    choice(("source", index), label.clone(), is_selected)
                        .tooltip(label.clone())
                        .on_click(cx.listener(move |s, e: &gpui::ClickEvent, w, cx| {
                            s.switch_tab(Tab::Lights, cx);
                            s.app.lights.choose(id, e.modifiers().control);
                            if e.click_count() == 2
                                && let Inspect::Lamp(i) = id
                            {
                                let title = s.app.s.lighting.lamps[i].label(i);
                                s.begin_entry(Entry::Name(i), title, None, w, cx);
                            }
                            cx.notify();
                        })),
                )
            });
            list = list.child(
                row()
                    .gap(px(5.))
                    .child(
                        Switch::new(("source-enabled", index))
                            .accessibility_label(format!("Enable {label}"))
                            .xsmall()
                            .color(rgb(GOLD))
                            .checked(source.is_enabled)
                            .on_change(cx.listener(move |s, v: &bool, _, cx| {
                                s.edit(cx, |a| a.source(id).unwrap().is_enabled = *v)
                            })),
                    )
                    .child(controls::colour_dot(source.tint().to_array()))
                    .child(name),
            );
        }
        let body = body.child(list).child(
            action("Emissive surfaces…")
                .on_click(cx.listener(|s, _, _, cx| s.switch_tab(Tab::Materials, cx))),
        );
        self.pane_list(body, cx)
    }
    fn properties(&mut self, l: &Lamp, i: usize, cx: &mut Context<Self>) -> Div {
        let mut body = stack();
        match l.emitter {
            Emitter::Area {
                size,
                roll,
                is_ring,
                ring_width,
                ..
            } => {
                if is_ring {
                    body = body
                        .child(self.fields(&[("Diameter", Dimension(0), size.x, [0.05, 5.])], cx));
                    if ring_width < 1. {
                        body = body.child(self.fields(
                            &[(
                                "Ring width",
                                RingWidth,
                                ring_width * size.x / 2.,
                                [0.01 * size.x, 0.495 * size.x],
                            )],
                            cx,
                        ));
                    }
                } else {
                    body = body.child(self.fields(
                        &[
                            ("W", Dimension(0), size.x, [0.05, 5.]),
                            ("H", Dimension(1), size.y, [0.05, 5.]),
                        ],
                        cx,
                    ));
                    if !l.is_manual {
                        body = body
                            .child(self.fields(&[("Roll", Angles(2), roll, [-180., 180.])], cx));
                    }
                }
            }
            _ => body = body.child(self.fields(&[("Radius", Radius, l.radius, [0., 1.])], cx)),
        }
        body = body
            .child(
                row()
                    .justify_between()
                    .child(heading("Position"))
                    .child(setting_tip(LIGHT, "Placement", "Position X / Y / Z")),
            )
            .child(self.axes(LightPos, l.position, [-100., 100.], cx));
        if matches!(l.emitter, Emitter::Point) {
            return body;
        }
        body = body.child(
            row()
                .child(heading("Light Aim"))
                .child(
                    action(if l.is_manual { "Link aim" } else { "Detach" }).on_click(cx.listener(
                        move |s, _, _, cx| {
                            s.edit(cx, |a| {
                                a.s.lighting.lamps[i].toggle_aim();
                                a.lights.is_aiming = false;
                            })
                        },
                    )),
                )
                .child(div().flex_1())
                .child(
                    action("Reset aim").on_click(cx.listener(move |s, _, _, cx| {
                        s.edit(cx, |a| {
                            let l = &mut a.s.lighting.lamps[i];
                            l.follow = None;
                            l.target = Vec3::Y;
                            l.is_manual = false;
                            a.lights.is_aiming = false;
                        })
                    })),
                ),
        );
        if l.is_manual {
            let a = angles(l);
            return body.child(heading("Rotation")).child(self.fields(
                &[
                    ("X", Angles(0), a.x, [-90., 90.]),
                    ("Y", Angles(1), a.y, [-180., 180.]),
                    ("Z", Angles(2), a.z, [-180., 180.]),
                ],
                cx,
            ));
        }
        body = body.child(
            row()
                .child(
                    Switch::new("aim")
                        .accessibility_label("Show aim handle")
                        .xsmall()
                        .color(rgb(GOLD))
                        .checked(self.app.lights.is_aiming)
                        .on_change(cx.listener(|s, v: &bool, _, cx| {
                            s.app.lights.is_aiming = *v;
                            cx.notify();
                        })),
                )
                .child("Show aim handle")
                .child(div().flex_1())
                .child(setting_tip(LIGHT, "Aiming", "Show aim handle")),
        );
        let is_study = self.app.s.is_study;
        let targets = std::iter::once(None)
            .chain((0..self.app.s.figures.len()).map(|j| Some(AimTarget::Mannequin(j))))
            .chain(
                (0..self.app.editor().shapes().len())
                    .map(|index| Some(AimTarget::Shape { is_study, index })),
            );
        body = body.child(row().child("Target").child(div().flex_1().child(dropdown(
            controls::selector("Target", target_name(&self.app, l.follow)),
            targets.map(|t| (target_name(&self.app, t), t == l.follow, t)),
            cx,
            move |s, target, _, cx| s.edit(cx, |a| a.s.lighting.lamps[i].follow = target),
        ))));
        if l.follow.is_none() {
            body =
                body.child("Target position")
                    .child(self.axes(Target, l.target, [-100., 100.], cx));
        }
        let o = l.orbit();
        body.child(
            row()
                .justify_between()
                .child("Orbit adjustments")
                .child(setting_tip(LIGHT, "Aiming", "Orbit around target")),
        )
        .child(self.fields(
            &[
                ("Dist", Orbit(0), o.distance, [0.01, 10.]),
                ("Alt", Orbit(1), o.altitude, [-90., 90.]),
                ("Az", Orbit(2), o.azimuth, [-180., 180.]),
            ],
            cx,
        ))
    }
    pub fn artistic(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = stack().child(
            section("Artistic override", !self.desk.is_artistic_open).on_click(cx.listener(
                |s, _, _, cx| {
                    s.desk.is_artistic_open = !s.desk.is_artistic_open;
                    cx.notify();
                },
            )),
        );
        if self.desk.is_artistic_open {
            body = body.child(
                self.control(
                    Occlusion,
                    "AO intensity",
                    self.app.s.lighting.ao_intensity,
                    [0., 4.],
                    w,
                    cx,
                )
                .child(setting_tip(LIGHT, "Artistic override", "AO intensity")),
            );
        }
        body
    }
    pub fn lighting(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = stack();
        let which = self.app.lights.selected;
        let source = *self.app.source(which).unwrap();
        let lamp = if let Inspect::Lamp(i) = which {
            Some((i, self.app.s.lighting.lamps[i].clone()))
        } else {
            None
        };
        if which != Inspect::Sky {
            body = body.child(
                section("Properties", self.desk.is_properties_folded).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.desk.is_properties_folded = !s.desk.is_properties_folded;
                        cx.notify();
                    },
                )),
            );
            if !self.desk.is_properties_folded {
                if let Some((i, l)) = &lamp {
                    body = body.child(self.properties(l, *i, cx));
                } else {
                    let l = &self.app.s.lighting;
                    for (field, label, value, range) in [
                        (Azimuth, "Azimuth", l.azimuth, [-180., 180.]),
                        (Elevation, "Elevation", l.elevation, [0., 90.]),
                        (SunSize, "Angular diameter", l.softness, [0., 15.]),
                    ] {
                        body = body.child(
                            self.control(field, label, value, range, w, cx)
                                .child(setting_tip(LIGHT, "Sun", label)),
                        );
                    }
                }
            }
        }
        body = body.child(
            section("Emission", self.desk.is_emission_folded).on_click(cx.listener(
                |s, _, _, cx| {
                    s.desk.is_emission_folded = !s.desk.is_emission_folded;
                    cx.notify();
                },
            )),
        );
        if self.desk.is_emission_folded {
            return body;
        }
        if let Some((
            i,
            Lamp {
                emitter:
                    Emitter::Area {
                        is_ring,
                        ring_width,
                        ..
                    },
                ..
            },
        )) = lamp
        {
            let shape = controls::segments(
                "shape",
                [
                    ("Rectangle", !is_ring),
                    ("Disc", is_ring && ring_width == 1.),
                    ("Ring", is_ring && ring_width < 1.),
                ],
                cx,
                move |s, j, cx| {
                    s.edit(cx, |a| {
                        if let Emitter::Area {
                            is_ring,
                            ring_width,
                            ..
                        } = &mut a.s.lighting.lamps[i].emitter
                        {
                            *is_ring = j != 0;
                            if j == 1 {
                                *ring_width = 1.;
                            } else if j == 2 && *ring_width == 1. {
                                *ring_width = 0.25;
                            }
                        }
                    })
                },
            );
            body = body.child(
                row()
                    .child(div().flex_1().child(shape))
                    .child(setting_tip(LIGHT, "Area", "Shape")),
            );
        }
        let tint = source.tint().to_array();
        body =
            body.child(
                Button::new("colour")
                    .ghost()
                    .xsmall()
                    .w_full()
                    .h(px(22.))
                    .px_0()
                    .accessibility_label("Light colour")
                    .aria_expanded(self.desk.is_picker_open)
                    .child(
                        row()
                            .w_full()
                            .child(div().rounded(px(4.)).w(px(40.)).h(px(16.)).bg(swatch(tint)))
                            .child("Light colour")
                            .child(div().flex_1())
                            .child(div().text_color(rgb(MUTED)).child(
                                if self.desk.is_picker_open {
                                    String::new()
                                } else if source.is_rgb() {
                                    let c = swatch(tint);
                                    let [r, g, b] =
                                        [c.r, c.g, c.b].map(|x| (x * 255.).round() as u8);
                                    format!("#{r:02X}{g:02X}{b:02X}")
                                } else {
                                    format!("{:.0} K", source.kelvin)
                                },
                            ))
                            .child(icon(
                                if self.desk.is_picker_open {
                                    "chevron-down"
                                } else {
                                    "chevron-right"
                                },
                                13.,
                            )),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.desk.is_picker_open = !s.desk.is_picker_open;
                        cx.notify();
                    })),
            );
        if self.desk.is_picker_open {
            let mut picker = stack().bg(rgb(0x171719)).rounded(px(5.)).p(px(6.));
            let colours = [
                [1., 0.16, 0.08],
                [1., 0.48, 0.17],
                [1., 0.86, 0.32],
                [0.39, 1., 0.53],
                [0.16, 0.8, 1.],
                [0.23, 0.32, 1.],
                [0.72, 0.35, 1.],
                [1., 0.35, 0.58],
                [1.; 3],
            ]
            .into_iter()
            .map(|c| swatch(c).into())
            .collect();
            picker = picker
                .child(
                    self.colour_select(controls::ColourTarget::Light, tint, "Light colour", w, cx)
                        .featured_colors(colours),
                )
                .child(rgb_fields(self, Colour, tint, cx));
            let stop =
                |k, t| gpui::linear_color_stop(swatch(Source::new(1., k).tint().to_array()), t);
            let ramp = row()
                .gap_0()
                .h(px(5.))
                .rounded(px(3.))
                .overflow_hidden()
                .children((2..12).map(|i| {
                    let k = i as f32 * 1000.;
                    div().flex_1().h_full().bg(gpui::linear_gradient(
                        90.,
                        stop(k, 0.),
                        stop(k + 1000., 1.),
                    ))
                }));
            body = body.child(
                picker.child(ramp).child(
                    self.control(Temperature, "Kelvin", source.kelvin, [2000., 12000.], w, cx)
                        .child(setting_tip(LIGHT, "Colour", "Temperature")),
                ),
            );
        }
        let (label, section, key) = match &lamp {
            Some((_, l)) => match l.emitter {
                Emitter::Spot { .. } => ("Centre intensity (cd)", "Spot", "Centre intensity"),
                Emitter::Area { .. } if l.is_luminance => {
                    ("Luminance (cd/m²)", "Area", "Luminance")
                }
                Emitter::Area { .. } => ("Luminous flux (lm)", "Area", "Luminous flux"),
                Emitter::Point => ("Luminous flux (lm)", "Point / sphere", "Luminous flux"),
            },
            None if which == Inspect::Sun => ("Illuminance (lx)", "Sun", "Illuminance"),
            None if self.app.s.lighting.environment.sky == picture::Sky::Studio => {
                ("Luminance (cd/m²)", "Sky", "Sky luminance")
            }
            _ => ("Sky multiplier", "Sky", "Sky multiplier"),
        };
        let intensity = self.control(Intensity, label, source.intensity, [0., 1e8], w, cx);
        body = body.child(if key == "Sky multiplier" {
            intensity.child(controls::help(
                "sky-multiplier",
                key,
                "Scale the light from the panorama. A value of 1 leaves its brightness unchanged.",
            ))
        } else {
            intensity.child(setting_tip(LIGHT, section, key))
        });
        if let Some((_, l)) = &lamp {
            if let Emitter::Area { falloff, .. } = l.emitter {
                body = body.child(
                    self.control(Falloff, "Edge falloff", falloff, [0., 1.], w, cx)
                        .child(setting_tip(LIGHT, "Area", "Edge falloff")),
                );
            }
            let sharpness = match l.emitter {
                Emitter::Spot { .. } => "Raise sharpness to give the beam a more defined edge.",
                Emitter::Area { .. } => "Raise sharpness to narrow the beam leaving the panel.",
                Emitter::Point => {
                    "Raise sharpness to concentrate light along the surface normal of the sphere."
                }
            };
            body = body.child(
                self.control(Sharpness, "Sharpness", l.sharpness, [0., 1.], w, cx)
                    .child(controls::help("sharpness", "Sharpness", sharpness)),
            );
        }
        body = body.child(
            check(
                "Gel",
                source.gel.is_some() && !source.is_gel_bypassed,
                cx,
                move |a, v| {
                    let src = a.source(which).unwrap();
                    src.is_gel_bypassed = !v;
                    if v {
                        src.gel.get_or_insert([0.5, 0.75, 1.]);
                        if src.gel_strength == 0. {
                            src.gel_strength = 1.;
                        }
                    }
                },
            )
            .child(div().flex_1())
            .child(setting_tip(LIGHT, "Colour", "Gel")),
        );
        if let Some(gel) = source.gel
            && !source.is_gel_bypassed
        {
            body = body
                .child(
                    row()
                        .child("Gel colour")
                        .child(div().flex_1().child(self.colour_select(
                            controls::ColourTarget::Gel,
                            gel,
                            "Gel colour",
                            w,
                            cx,
                        )))
                        .child(setting_tip(LIGHT, "Colour", "Gel colour")),
                )
                .child(rgb_fields(self, Gel, gel, cx))
                .child(
                    row()
                        .child("Resulting colour")
                        .child(
                            div().w(px(38.)).h(px(14.)).rounded(px(3.)).bg(swatch(
                                (source.tint()
                                    * Vec3::ONE.lerp(Vec3::from_array(gel), source.gel_strength))
                                .to_array(),
                            )),
                        )
                        .child(
                            action("Reset gel").on_click(cx.listener(move |s, _, _, cx| {
                                s.edit(cx, |a| {
                                    let src = a.source(which).unwrap();
                                    src.gel = None;
                                    src.is_gel_bypassed = false;
                                    src.gel_strength = 0.;
                                })
                            })),
                        ),
                )
                .child(
                    self.control(
                        GelStrength,
                        "Gel strength",
                        source.gel_strength,
                        [0., 1.],
                        w,
                        cx,
                    )
                    .child(setting_tip(LIGHT, "Colour", "Gel strength")),
                );
        }
        if let Some((i, l)) = lamp {
            body = body.child(
                check("Show source", l.is_source_visible, cx, move |a, v| {
                    a.s.lighting.lamps[i].is_source_visible = v
                })
                .child(div().flex_1())
                .child(setting_tip(LIGHT, "Placement", "Show source")),
            );
            match l.emitter {
                Emitter::Area { .. } => {
                    body = body
                        .child(
                            check("Two-sided emission", l.is_two_sided, cx, move |a, v| {
                                a.s.lighting.lamps[i].is_two_sided = v
                            })
                            .child(div().flex_1())
                            .child(setting_tip(
                                LIGHT,
                                "Area",
                                "Two-sided emission",
                            )),
                        )
                        .child(
                            check("Fixed luminance", l.is_luminance, cx, move |a, v| {
                                a.s.lighting.lamps[i].is_luminance = v
                            })
                            .child(div().flex_1())
                            .child(setting_tip(
                                LIGHT,
                                "Area",
                                "Output mode",
                            )),
                        )
                }
                Emitter::Spot { spread, stencil } => {
                    body = body
                        .child(
                            self.control(Beam, "Beam angle", spread, [5., 150.], w, cx)
                                .child(setting_tip(LIGHT, "Spot", "Beam angle")),
                        )
                        .child(action("Import stencil PNG…").on_click(
                            cx.listener(|s, _, _, cx| s.import(files::Import::Stencil, cx)),
                        ));
                    if let Some(mask) = stencil {
                        body = body.child(
                            row()
                                .child(check("Stencil", mask.is_enabled, cx, move |a, v| {
                                    if let Emitter::Spot {
                                        stencil: Some(m), ..
                                    } = &mut a.s.lighting.lamps[i].emitter
                                    {
                                        m.is_enabled = v;
                                    }
                                }))
                                .child(div().flex_1().truncate().child(mask.name))
                                .child(icon_button("trash", "Remove stencil", false).on_click(
                                    cx.listener(move |s, _, _, cx| {
                                        s.edit(cx, |a| {
                                            if let Emitter::Spot { stencil, .. } =
                                                &mut a.s.lighting.lamps[i].emitter
                                            {
                                                *stencil = None;
                                            }
                                        })
                                    }),
                                )),
                        );
                        for (f, n, v, limits) in [
                            (StencilX, "Left / right", mask.offset.x, [-1., 1.]),
                            (StencilY, "Down / up", mask.offset.y, [-1., 1.]),
                            (StencilScale, "Scale", mask.scale, [0.05, 4.]),
                            (StencilAngle, "Rotate", mask.angle, [-180., 180.]),
                        ] {
                            body = body.child(self.control(f, n, v, limits, w, cx));
                        }
                    }
                }
                _ => {}
            }
        }
        if which == Inspect::Sky {
            let env = &self.app.s.lighting.environment;
            let choices = [
                ("Studio", picture::Sky::Studio),
                ("Desert", picture::Sky::Desert),
                ("Imported", picture::Sky::Imported),
            ];
            let current = choices.iter().find(|(_, sky)| env.sky == *sky).unwrap().0;
            body = body.child(
                row()
                    .child("Skybox")
                    .child(
                        div().flex_1().child(dropdown(
                            controls::selector("Skybox", current),
                            choices
                                .into_iter()
                                .filter(|(_, sky)| {
                                    *sky != picture::Sky::Imported || env.image.is_some()
                                })
                                .map(|(name, sky)| (name.into(), env.sky == sky, sky)),
                            cx,
                            |s, sky, _, cx| s.edit(cx, |a| a.s.lighting.environment.sky = sky),
                        )),
                    )
                    .child(setting_tip(LIGHT, "Sky", "Environment")),
            );
            if self.app.s.lighting.environment.sky != picture::Sky::Studio {
                body = body
                    .child(
                        self.control(
                            SkyStops,
                            "Sky exposure",
                            self.app.s.lighting.sky_stops,
                            [-16., 16.],
                            w,
                            cx,
                        )
                        .child(setting_tip(
                            LIGHT,
                            "Sky",
                            "Environment exposure",
                        )),
                    )
                    .child(
                        self.control(
                            SkyRotation,
                            "Rotation",
                            self.app.s.lighting.environment.rotation,
                            [-180., 180.],
                            w,
                            cx,
                        )
                        .child(setting_tip(LIGHT, "Sky", "Rotation")),
                    )
                    .child(check(
                        "Hide backdrop",
                        self.app.s.lighting.is_backdrop_hidden,
                        cx,
                        |a, v| a.s.lighting.is_backdrop_hidden = v,
                    ))
                    .child(check(
                        "Normalise brightness",
                        self.app.s.lighting.is_sky_normalized,
                        cx,
                        |a, v| a.s.lighting.is_sky_normalized = v,
                    ))
                    .child(
                        self.control(
                            Backdrop,
                            "Backdrop scale",
                            self.app.s.lighting.backdrop_scale,
                            [0.25, 3.],
                            w,
                            cx,
                        )
                        .child(setting_tip(LIGHT, "Sky", "Backdrop scale")),
                    )
                    .child(action("Reset scale").on_click(
                        cx.listener(|s, _, _, cx| s.edit(cx, |a| a.s.lighting.backdrop_scale = 1.)),
                    ));
            }
            body = body.child(
                action("Import HDR / EXR…")
                    .on_click(cx.listener(|s, _, _, cx| s.import(files::Import::Sky, cx))),
            );
            if let Some(image) = &self.app.s.lighting.environment.image {
                body = body.child(
                    row()
                        .child(div().flex_1().truncate().child(image.name.clone()))
                        .child(icon_button("trash", "Remove panorama", false).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.edit(cx, |a| {
                                    let env = &mut a.s.lighting.environment;
                                    env.image = None;
                                    if env.sky == picture::Sky::Imported {
                                        env.sky = picture::Sky::Desert;
                                    }
                                })
                            }),
                        )),
                );
            }
        }
        body
    }
}
fn section(name: &'static str, is_folded: bool) -> Button {
    Button::new(name)
        .ghost()
        .xsmall()
        .px_0()
        .w_full()
        .h(px(22.))
        .accessibility_label(name)
        .aria_expanded(!is_folded)
        .child(
            row()
                .w_full()
                .text_color(rgb(GOLD))
                .child(icon(
                    if is_folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    14.,
                ))
                .child(heading(name)),
        )
}
pub fn rgb_fields(
    s: &Studio,
    f: fn(usize) -> Field,
    rgb: [f32; 3],
    cx: &mut Context<Studio>,
) -> Div {
    s.fields(
        &[
            ("R", f(0), rgb[0], [0., 1.]),
            ("G", f(1), rgb[1], [0., 1.]),
            ("B", f(2), rgb[2], [0., 1.]),
        ],
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roll_and_detached_movement_preserve_aim() {
        for mut lamp in [Lamp::spot(), Lamp::area()] {
            let target = lamp.target;
            adjust_lamp(&mut lamp, Angles(2), 27.);
            assert_eq!(lamp.target, target);
            lamp.toggle_aim();
            let direction = lamp.target - lamp.position;
            adjust_lamp(&mut lamp, LightPos(0), -1.25);
            assert!((lamp.target - lamp.position).abs_diff_eq(direction, 1e-5));
            adjust_lamp(&mut lamp, Angles(0), 90.);
            adjust_lamp(&mut lamp, Angles(1), 38.);
            assert!(angles(&lamp).abs_diff_eq(Vec3::new(90., 38., 27.), 1e-4));
            let target = lamp.target;
            lamp.toggle_aim();
            adjust_lamp(&mut lamp, LightPos(1), 1.);
            assert_eq!(lamp.target, target);
        }
    }

    #[test]
    fn switching_colour_units_uses_the_latest_edit() {
        let mut app = App::new().unwrap();
        app.tab = Tab::Lights;
        app.lights.select(Inspect::Sun);
        app.adjust(Temperature, 3800.);
        let mut tint = app.s.lighting.sun.tint();
        tint.z = 0.67;
        app.adjust(Colour(2), tint.z);
        assert_eq!(app.s.lighting.sun.tint(), tint);
        app.adjust(Temperature, 6600.);
        let sun = app.s.lighting.sun;
        assert_eq!(sun.colour, Some(tint.to_array()));
        assert!(!sun.is_rgb());
        assert_ne!(sun.tint(), tint);
        app.choose(None, false);
        assert!(app.tab == Tab::Lights);
    }
}
