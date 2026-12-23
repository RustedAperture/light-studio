use crate::{
    GOLD, Tab,
    camera::Camera,
    lighting::{AimTarget, Emitter, Lamp, Lighting, MAX_LAMPS, Source, Stencil},
};
use eframe::egui::{self, Color32, Rect, Ui, vec2};
use glam::Vec3;

pub use crate::light_state::LightEditor;
use crate::light_state::Selection;

fn row(
    ui: &mut Ui,
    is_selected: bool,
    name: &str,
    source: &mut Source,
    rename: Option<&mut String>,
) -> bool {
    ui.horizontal(|ui| {
        crate::controls::switch(ui, &mut source.is_enabled, "")
            .on_hover_text("Switch light on or off");
        let [r, g, b] = source.tint().sqrt().to_array().map(|c| (c * 255.) as u8);
        let (rect, _) = ui.allocate_exact_size(vec2(14., 14.), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 6., Color32::from_rgb(r, g, b));
        let id = ui.unique_id().with("rename");
        let is_editable = rename.is_some();
        if let Some(value) = rename {
            if let Some(mut draft) = ui.data_mut(|d| d.get_temp::<String>(id)) {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .id(id)
                        .desired_width(ui.available_width())
                        .char_limit(64),
                );
                if edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !draft.trim().is_empty() {
                        *value = draft.trim().into();
                    }
                    ui.data_mut(|d| d.remove::<String>(id));
                } else {
                    ui.data_mut(|d| d.insert_temp(id, draft));
                }
                return false;
            }
        }
        let response = ui.add_sized(
            [ui.available_width(), 21.],
            egui::Button::selectable(is_selected, name).truncate(),
        );
        if response.double_clicked() && is_editable {
            ui.data_mut(|d| d.insert_temp(id, name.to_string()));
            use egui::text::{CCursor, CCursorRange};
            let mut state = egui::text_edit::TextEditState::default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(name.chars().count()),
            )));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().request_repaint();
        }
        response.clicked()
    })
    .inner
}

fn slider(
    ui: &mut Ui,
    name: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) {
    let slider = egui::Slider::new(value, range.clone()).clamping(egui::SliderClamping::Edits);
    let slider = if matches!(
        name,
        "Distance" | "Source radius" | "Diameter" | "Width" | "Height"
    ) {
        slider
            .custom_formatter(crate::inspector::cm)
            .custom_parser(crate::inspector::parse_cm)
            .suffix(" cm")
    } else {
        slider
            .suffix(suffix)
            .fixed_decimals(if suffix.is_empty() || *range.end() < 20. {
                2
            } else {
                0
            })
    };
    crate::controls::slider_row(
        ui,
        |ui| {
            ui.label(name);
            crate::inspector::help(ui, crate::inspector::LIGHT, name);
        },
        slider,
    );
}

fn light_colour(ui: &mut Ui, source: &mut Source) {
    let id = ui.make_persistent_id("light_colour");
    let mut is_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
    let rgb = source.tint().to_array();
    let color = Color32::from(egui::Rgba::from_rgb(rgb[0], rgb[1], rgb[2]));
    let (rect, button) =
        ui.allocate_exact_size(vec2(ui.available_width(), 21.), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 5., crate::controls::WELL);
    p.rect_filled(
        Rect::from_center_size(rect.left_center() + vec2(19., 0.), vec2(28., 14.)),
        3.,
        color,
    );
    let font = egui::TextStyle::Button.resolve(ui.style());
    p.text(
        rect.left_center() + vec2(39., 0.),
        egui::Align2::LEFT_CENTER,
        "Light colour",
        font.clone(),
        crate::controls::TEXT,
    );
    let value = if source.is_rgb() {
        format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
    } else {
        format!("{:.0} K", source.kelvin)
    };
    p.text(
        rect.right_center() - vec2(18., 0.),
        egui::Align2::RIGHT_CENTER,
        value,
        font,
        crate::controls::TEXT,
    );
    let c = rect.right_center() - vec2(9., 0.);
    let d = if is_open { -2. } else { 2. };
    p.add(egui::Shape::convex_polygon(
        vec![c + vec2(-3., -d), c + vec2(3., -d), c + vec2(0., d)],
        crate::controls::TEXT,
        egui::Stroke::NONE,
    ));
    if button.clicked() {
        is_open = !is_open;
        ui.data_mut(|d| d.insert_temp(id, is_open));
    }
    if is_open {
        egui::Frame::new()
            .fill(crate::controls::WELL)
            .inner_margin(4)
            .show(ui, |ui| {
                use egui::ecolor::HsvaGamma;
                let mut hsv = HsvaGamma::from(color);
                let hue_id = id.with("hue");
                if hsv.s == 0. {
                    hsv.h = ui.data(|d| d.get_temp(hue_id)).unwrap_or(0.);
                }
                let mut is_changed = false;
                for is_hue in [false, true] {
                    let (r, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), if is_hue { 10. } else { 80. }),
                        egui::Sense::click_and_drag(),
                    );
                    if let Some(p) = response.interact_pointer_pos() {
                        let uv = (r.clamp(p) - r.min) / r.size();
                        if is_hue {
                            hsv.h = uv.x;
                        } else {
                            hsv.s = uv.x;
                            hsv.v = 1. - uv.y;
                        }
                        is_changed = true;
                    }
                    let mut mesh = egui::Mesh::default();
                    let steps = if is_hue { 6 } else { 16 };
                    for i in 0..=steps {
                        let x = i as f32 / steps as f32;
                        for y in [0., 1.] {
                            let sample = if is_hue {
                                HsvaGamma {
                                    h: x,
                                    s: 1.,
                                    v: 1.,
                                    a: 1.,
                                }
                            } else {
                                HsvaGamma {
                                    s: x,
                                    v: 1. - y,
                                    ..hsv
                                }
                            };
                            mesh.colored_vertex(r.min + r.size() * vec2(x, y), sample.into());
                        }
                        if i > 0 {
                            let k = i * 2;
                            mesh.add_triangle(k - 2, k - 1, k);
                            mesh.add_triangle(k, k - 1, k + 1);
                        }
                    }
                    ui.painter().add(mesh);
                    let uv = if is_hue {
                        vec2(hsv.h, 0.5)
                    } else {
                        vec2(hsv.s, 1. - hsv.v)
                    };
                    let marker = r.min + r.size() * uv;
                    ui.painter()
                        .circle_stroke(marker, 4., (2.5, Color32::BLACK));
                    ui.painter()
                        .circle_stroke(marker, 4., (1.4, Color32::WHITE));
                }
                if is_changed {
                    ui.data_mut(|d| d.insert_temp(hue_id, hsv.h));
                    let [r, g, b, _] = egui::Rgba::from(hsv).to_array();
                    source.colour = Some([r, g, b]);
                    source.is_temperature = false;
                }
                ui.horizontal(|ui| {
                    ui.label("Kelvin");
                    let (track, response) = ui.allocate_exact_size(
                        vec2((ui.available_width() - 76.).max(40.), 19.),
                        egui::Sense::click_and_drag(),
                    );
                    let track = track.shrink2(vec2(4., 5.));
                    if let Some(p) = response.interact_pointer_pos() {
                        source.kelvin =
                            egui::remap_clamp(p.x, track.x_range(), 2000.0..=12000.).round();
                        source.is_temperature = true;
                    }
                    let mut mesh = egui::Mesh::default();
                    for i in 0..=10 {
                        let t = i as f32 / 10.;
                        let [r, g, b] = Source::new(1., 2000. + 10000. * t).tint().to_array();
                        let color = Color32::from(egui::Rgba::from_rgb(r, g, b));
                        for y in [0., 1.] {
                            mesh.colored_vertex(track.min + track.size() * vec2(t, y), color);
                        }
                        if i > 0 {
                            let k = 2 * i;
                            mesh.add_triangle(k - 2, k - 1, k);
                            mesh.add_triangle(k, k - 1, k + 1);
                        }
                    }
                    ui.painter().add(mesh);
                    let marker = track.left_center()
                        + vec2(track.width() * (source.kelvin - 2000.) / 10000., 0.);
                    ui.painter()
                        .circle(marker, 5., Color32::WHITE, (1.4, Color32::BLACK));
                    if ui
                        .add_sized(
                            [70., 19.],
                            egui::DragValue::new(&mut source.kelvin)
                                .range(2000.0..=12000.)
                                .speed(10.)
                                .fixed_decimals(0)
                                .suffix(" K"),
                        )
                        .changed()
                    {
                        source.is_temperature = true;
                    }
                });
            });
    }
}

fn fields<const N: usize>(
    ui: &mut Ui,
    values: [(&str, &mut f32, std::ops::RangeInclusive<f32>, bool); N],
) {
    ui.horizontal(|ui| {
        let width =
            (ui.available_width() - ui.spacing().item_spacing.x * (N - 1) as f32) / N as f32;
        for (i, (label, value, range, is_angle)) in values.into_iter().enumerate() {
            let color = [
                Color32::from_rgb(255, 132, 117),
                Color32::from_rgb(136, 216, 151),
                Color32::from_rgb(124, 185, 255),
            ][i];
            let start = ui.cursor().left();
            ui.colored_label(color, label);
            let field = egui::DragValue::new(value)
                .range(range)
                .clamp_existing_to_range(false);
            let field = if is_angle {
                field.speed(0.5).fixed_decimals(1).suffix("°")
            } else {
                field
                    .custom_formatter(crate::inspector::metres)
                    .custom_parser(crate::inspector::parse_metres)
                    .speed(0.01 / crate::scene::METRES_PER_UNIT)
                    .suffix(" m")
            };
            ui.add_sized([(start + width - ui.cursor().left()).max(36.), 19.], field);
        }
    });
}
fn coordinates(ui: &mut Ui, v: &mut Vec3) {
    let [x, y, z] = v.as_mut();
    fields(
        ui,
        [
            ("X", x, f32::MIN..=f32::MAX, false),
            ("Y", y, f32::MIN..=f32::MAX, false),
            ("Z", z, f32::MIN..=f32::MAX, false),
        ],
    );
}

impl LightEditor {
    pub fn load(&mut self, lights: &mut Lighting, path: &std::path::Path) {
        let Selection::Lamp(i) = self.selected else {
            self.error = "Select a spotlight before dropping a PNG.".into();
            return;
        };
        let Emitter::Spot { stencil, .. } = &mut lights.lamps[i].emitter else {
            self.error = "Select a spotlight before dropping a PNG.".into();
            return;
        };
        match Stencil::import(path) {
            Ok(image) => {
                *stencil = Some(image);
                self.error.clear();
            }
            Err(message) => self.error = message,
        }
    }

    fn orbit_controls(&mut self, ui: &mut Ui, lamp: &mut Lamp) {
        // Keep the chosen azimuth directly overhead, where XYZ alone cannot recover it.
        let initial = self
            .orbit
            .filter(|o| o.position(lamp.target) == lamp.position)
            .unwrap_or_else(|| lamp.orbit());
        let mut orbit = initial;
        ui.label("Orbit adjustments");
        fields(
            ui,
            [
                ("Dist", &mut orbit.distance, 0.01..=10., false),
                ("Alt", &mut orbit.altitude, -90.0..=90., true),
                ("Az", &mut orbit.azimuth, -180.0..=180., true),
            ],
        );
        if orbit != initial {
            lamp.vertical_azimuth = orbit.azimuth;
            lamp.position = orbit.position(lamp.target);
        }
        self.orbit = Some(orbit);
    }

    pub fn list(&mut self, ui: &mut Ui, lights: &mut Lighting, is_active: bool) -> bool {
        let mut is_changed = false;
        ui.horizontal(|ui| {
            if is_active && !self.additional.is_empty() {
                ui.strong(format!("{} selected", 1 + self.additional.len()));
            } else {
                ui.strong("Sources");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(lights.lamps.len() < MAX_LAMPS, |ui| {
                    ui.menu_button("+", |ui| {
                        for (name, make) in [
                            ("Spot", Lamp::spot as fn() -> Lamp),
                            ("Area", Lamp::area),
                            ("Point", Lamp::point),
                        ] {
                            if ui.button(name).clicked() {
                                self.add(lights, make());
                                is_changed = true;
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Add light");
                })
                .response
                .on_disabled_hover_text("Maximum of eight local lights");
                if crate::controls::delete_selection(
                    ui,
                    is_active && matches!(self.selected, Selection::Lamp(_)),
                ) {
                    self.delete(lights);
                    is_changed = true;
                }
            });
        });
        crate::controls::list_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            let mut source_row =
                |ui: &mut Ui, id, name: &str, source: &mut Source, rename: Option<&mut String>| {
                    let is_selected = self.selected == id
                        || matches!(id, Selection::Lamp(i) if self.additional.contains(&i));
                    if row(
                        ui,
                        (is_active || is_changed) && is_selected,
                        name,
                        source,
                        rename,
                    ) {
                        self.choose(id, is_active && ui.input(|i| i.modifiers.command));
                        is_changed = true;
                    }
                };
            source_row(ui, Selection::Sun, "Sun", &mut lights.sun, None);
            source_row(ui, Selection::Sky, "Sky", &mut lights.sky, None);
            for (i, lamp) in lights.lamps.iter_mut().enumerate() {
                source_row(
                    ui,
                    Selection::Lamp(i),
                    &lamp.label(i),
                    &mut lamp.source,
                    Some(&mut lamp.name),
                );
            }
        });
        is_changed
    }
    pub fn controls(
        &mut self,
        ui: &mut Ui,
        scene: &mut crate::scene::Scene,
        stages: [&[crate::shapes::Shape]; 2],
        files: &mut crate::project_ui::Files,
    ) {
        let lights = &mut scene.lighting;
        ui.spacing_mut().slider_width = 104.;
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        if self.selected != Selection::Sky {
            egui::CollapsingHeader::new(egui::RichText::new("Properties").strong())
                .default_open(true)
                .show(ui, |ui| match self.selected {
                    Selection::Sun => {
                        slider(ui, "Azimuth", &mut lights.azimuth, -180.0..=180.0, "°");
                        slider(ui, "Elevation", &mut lights.elevation, 0.0..=90.0, "°");
                        slider(
                            ui,
                            "Angular diameter",
                            &mut lights.softness,
                            0.0..=15.0,
                            "°",
                        );
                        ui.small("A larger sun softens shadow edges.");
                    }
                    Selection::Sky => {}
                    Selection::Lamp(i) => {
                        let lamp = &mut lights.lamps[i];
                        match &mut lamp.emitter {
                            Emitter::Area {
                                size,
                                roll,
                                is_ring,
                                ring_width,
                                ..
                            } => {
                                if *is_ring {
                                    fields(ui, [("Diameter", &mut size.x, 0.05..=5., false)]);
                                    if *ring_width < 1. {
                                        let mut width = *ring_width * size.x * 0.5;
                                        let old = width;
                                        fields(
                                            ui,
                                            [(
                                                "Ring width",
                                                &mut width,
                                                size.x * 0.01..=size.x * 0.495,
                                                false,
                                            )],
                                        );
                                        if old != width {
                                            *ring_width = 2. * width / size.x;
                                        }
                                    }
                                } else {
                                    let [w, h] = size.as_mut();
                                    fields(
                                        ui,
                                        [("W", w, 0.05..=5., false), ("H", h, 0.05..=5., false)],
                                    );
                                    if !lamp.is_manual {
                                        fields(ui, [("Roll", roll, -180.0..=180., true)]);
                                    }
                                }
                            }
                            _ => fields(ui, [("Radius", &mut lamp.radius, 0.0..=1., false)]),
                        }
                        ui.strong("Position");
                        let mut pos = lamp.position;
                        coordinates(ui, &mut pos);
                        if pos != lamp.position {
                            lamp.move_to(pos);
                        }
                        if !matches!(lamp.emitter, Emitter::Point) {
                            ui.horizontal(|ui| {
                                ui.strong("Light Aim");
                                if ui
                                    .button(if lamp.is_manual { "Link aim" } else { "Detach" })
                                    .clicked()
                                {
                                    lamp.toggle_aim();
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Reset aim").clicked() {
                                            lamp.follow = None;
                                            lamp.target = Vec3::Y;
                                            lamp.is_manual = false;
                                            self.orbit = None;
                                        }
                                    },
                                );
                            });
                            if lamp.is_manual {
                                ui.strong("Rotation");
                                let orbit = lamp.orbit();
                                let roll = if let Emitter::Area { roll, .. } = lamp.emitter {
                                    roll
                                } else {
                                    lamp.spot_roll
                                };
                                let mut angles = [-orbit.altitude, orbit.azimuth, roll];
                                let old = angles;
                                let [x, y, z] = &mut angles;
                                fields(
                                    ui,
                                    [
                                        ("X", x, -90.0..=90., true),
                                        ("Y", y, -180.0..=180., true),
                                        ("Z", z, -180.0..=180., true),
                                    ],
                                );
                                if old != angles {
                                    lamp.rotate(angles.into());
                                }
                                return;
                            }
                            crate::controls::switch(ui, &mut self.is_aiming, "Show aim handle");
                            let label = |target| match target {
                                None => "Manual point".to_owned(),
                                Some(AimTarget::Mannequin(i)) => {
                                    format!("{} · {}", i + 1, scene.figures[i].model)
                                }
                                Some(AimTarget::Shape { is_study, index }) => {
                                    let suffix = if is_study == scene.is_study {
                                        ""
                                    } else {
                                        " · other stage"
                                    };
                                    format!(
                                        "{:?} {}{suffix}",
                                        stages[is_study as usize][index].kind,
                                        index + 1
                                    )
                                }
                            };
                            ui.horizontal(|ui| {
                                ui.label("Target");
                                egui::ComboBox::from_id_salt("light_target")
                                    .width(ui.available_width())
                                    .selected_text(label(lamp.follow))
                                    .show_ui(ui, |ui| {
                                        let mut option = |target| {
                                            ui.selectable_value(
                                                &mut lamp.follow,
                                                target,
                                                label(target),
                                            );
                                        };
                                        option(None);
                                        for (i, f) in scene.figures.iter().enumerate() {
                                            if scene.is_figure_visible && f.is_visible {
                                                option(Some(AimTarget::Mannequin(i)));
                                            }
                                        }
                                        let is_study = scene.is_study;
                                        for index in 0..stages[is_study as usize].len() {
                                            option(Some(AimTarget::Shape { is_study, index }));
                                        }
                                    });
                            });
                            if let Some(center) = lamp
                                .follow
                                .and_then(|target| target.center(&scene.figures, stages))
                            {
                                lamp.target = center;
                            }
                            if lamp.follow.is_none() {
                                ui.label("Target position");
                                coordinates(ui, &mut lamp.target);
                            }
                            if lamp.position.distance(lamp.target) < 0.001 {
                                ui.colored_label(GOLD, "Move the target away from the light.");
                            }
                            self.orbit_controls(ui, lamp);
                        }
                    }
                });
        }
        egui::CollapsingHeader::new(egui::RichText::new("Emission").strong())
            .default_open(true)
            .show(ui, |ui| self.emission(ui, lights, files));
        ui.collapsing(egui::RichText::new("Artistic override").strong(), |ui| {
            slider(ui, "AO intensity", &mut lights.ao_intensity, 0.0..=4.0, "");
        });
    }

    fn emission(
        &mut self,
        ui: &mut Ui,
        lights: &mut Lighting,
        files: &mut crate::project_ui::Files,
    ) {
        let (key, unit) = match self.selected {
            Selection::Sun => ("Illuminance", " lx"),
            Selection::Sky if lights.environment.sky != crate::picture::Sky::Studio => {
                ("Sky multiplier", "×")
            }
            Selection::Sky => ("Sky luminance", " cd/m²"),
            Selection::Lamp(i) => match lights.lamps[i].emitter {
                Emitter::Spot { .. } => ("Centre intensity", " cd"),
                Emitter::Area { .. } if lights.lamps[i].is_luminance => ("Luminance", " cd/m²"),
                _ => ("Luminous flux", " lm"),
            },
        };
        if let Selection::Lamp(i) = self.selected
            && let Emitter::Area {
                is_ring,
                ring_width,
                ..
            } = &mut lights.lamps[i].emitter
        {
            ui.horizontal(|ui| {
                if ui.selectable_label(!*is_ring, "Rectangle").clicked() {
                    *is_ring = false;
                }
                if ui
                    .selectable_label(*is_ring && *ring_width == 1., "Disc")
                    .clicked()
                {
                    *is_ring = true;
                    *ring_width = 1.;
                }
                if ui
                    .selectable_label(*is_ring && *ring_width < 1., "Ring")
                    .clicked()
                {
                    *is_ring = true;
                    if *ring_width == 1. {
                        *ring_width = 0.25;
                    }
                }
            });
        }
        let source = match self.selected {
            Selection::Sun => &mut lights.sun,
            Selection::Sky => &mut lights.sky,
            Selection::Lamp(i) => &mut lights.lamps[i].source,
        };
        light_colour(ui, source);
        crate::controls::slider_row(
            ui,
            |ui| {
                ui.label(key);
                crate::inspector::help(ui, crate::inspector::LIGHT, key);
            },
            egui::Slider::new(&mut source.intensity, 0.0..=1e8)
                .logarithmic(true)
                .suffix(unit),
        );
        if let Selection::Lamp(i) = self.selected {
            let lamp = &mut lights.lamps[i];
            if let Emitter::Area { falloff, .. } = &mut lamp.emitter {
                slider(ui, "Edge falloff", falloff, 0.0..=1., "");
            }
            slider(ui, "Sharpness", &mut lamp.sharpness, 0.0..=1., "");
        }
        let source = match self.selected {
            Selection::Sun => &mut lights.sun,
            Selection::Sky => &mut lights.sky,
            Selection::Lamp(i) => &mut lights.lamps[i].source,
        };
        let mut is_enabled = source.gel.is_some() && !source.is_gel_bypassed;
        ui.horizontal(|ui| {
            if crate::controls::switch(ui, &mut is_enabled, "Gel").changed() {
                source.is_gel_bypassed = !is_enabled;
                if is_enabled {
                    source.gel.get_or_insert([0.5, 0.75, 1.]);
                }
                if is_enabled && source.gel_strength == 0. {
                    source.gel_strength = 1.;
                }
            }
            crate::inspector::help(ui, crate::inspector::LIGHT, "Gel");
        });
        if is_enabled && let Some(gel) = &mut source.gel {
            ui.horizontal(|ui| {
                crate::material::colour_button(ui, gel);
                ui.label("Gel colour");
                crate::inspector::help(ui, crate::inspector::LIGHT, "Gel colour");
            });
            palette(ui, gel, "filter");
            slider(ui, "Gel strength", &mut source.gel_strength, 0.0..=1., "");
            let result = source.tint()
                * Vec3::ONE.lerp(Vec3::from_array(source.gel.unwrap()), source.gel_strength);
            ui.horizontal(|ui| {
                ui.label("Resulting colour");
                let (r, _) = ui.allocate_exact_size(egui::vec2(46., 16.), egui::Sense::hover());
                ui.painter()
                    .rect_filled(r, 4., egui::Rgba::from_rgb(result.x, result.y, result.z));
                if ui.button("Reset gel").clicked() {
                    source.gel = None;
                    source.is_gel_bypassed = false;
                    source.gel_strength = 0.;
                }
            });
        }

        match self.selected {
            Selection::Sun => {}
            Selection::Sky => files.sky_controls(ui, lights),
            Selection::Lamp(i) => {
                let lamp = &mut lights.lamps[i];
                crate::controls::switch(ui, &mut lamp.is_source_visible, "Show source")
                    .on_hover_text(
                        "Show the emitting face directly in the camera. Reflections stay lit.",
                    );

                match &mut lamp.emitter {
                    Emitter::Point => {}
                    Emitter::Area { .. } => {
                        crate::controls::switch(ui, &mut lamp.is_two_sided, "Two-sided emission");
                        crate::controls::switch(ui, &mut lamp.is_luminance, "Fixed luminance");
                    }
                    Emitter::Spot { spread, stencil } => {
                        slider(ui, "Beam angle", spread, 5.0..=150.0, "°");
                        if !lamp.is_manual {
                            ui.small(format!(
                                "Beam at target · {:.2} m across",
                                2. * crate::scene::METRES_PER_UNIT
                                    * lamp.position.distance(lamp.target)
                                    * (*spread * 0.5).to_radians().tan()
                            ));
                        }
                        ui.separator();
                        if let Some(mask) = stencil {
                            ui.horizontal(|ui| {
                                crate::controls::switch(ui, &mut mask.is_enabled, "Stencil");
                                ui.add(egui::Label::new(&mask.name).truncate())
                                    .on_hover_text(&mask.name);
                            });
                            slider(ui, "Left / right", &mut mask.offset.x, -1.0..=1.0, "");
                            slider(ui, "Down / up", &mut mask.offset.y, -1.0..=1.0, "");
                            slider(ui, "Scale", &mut mask.scale, 0.05..=4.0, "");
                            slider(ui, "Rotate", &mut mask.angle, -180.0..=180.0, "°");
                            if ui.button("Remove stencil").clicked() {
                                *stencil = None;
                            }
                        } else {
                            ui.strong("Stencil");
                            ui.small("Drop a PNG onto the window. Black blocks light, white lets it through.");
                        }
                    }
                }
            }
        }
    }
    pub fn overlay(
        &mut self,
        ui: &mut Ui,
        view: Rect,
        camera: Camera,
        lights: &mut Lighting,
        tab: &mut Tab,
        pane: &mut Option<crate::room::PaneId>,
    ) -> bool {
        let painter = ui.painter().with_clip_rect(view);
        let mut moving = false;
        for (i, lamp) in lights.lamps.iter_mut().enumerate() {
            let id = Selection::Lamp(i);
            let is_selected = pane.is_none() && self.selected == id;
            let color = if !lamp.source.is_enabled {
                Color32::GRAY
            } else if is_selected {
                GOLD
            } else {
                Color32::WHITE
            };
            let center = camera.project(view, lamp.position);
            if *tab == Tab::Lighting && is_selected {
                for points in lamp.panel_outlines(camera, view) {
                    painter.add(egui::Shape::closed_line(
                        points,
                        (1.5, color.gamma_multiply(0.8)),
                    ));
                }
            }
            if let Some((pos, scale)) = center {
                let handle = ui
                    .interact(
                        Rect::from_center_size(pos, vec2(36., 36.)).intersect(view),
                        ui.id().with(("lamp", i)),
                        egui::Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if handle.clicked() || handle.dragged() {
                    *pane = None;
                    *tab = Tab::Lighting;
                    self.select(id);
                    if handle.dragged() {
                        lamp.move_to(lamp.position + camera.drag(handle.drag_delta(), scale));
                        moving = true;
                    }
                }
                let fill = Color32::from_black_alpha(160);
                match lamp.emitter {
                    Emitter::Point => {
                        painter.circle(pos, 15., fill, (1.8, color));
                        painter.circle_stroke(pos, 19., (1., color));
                    }
                    Emitter::Spot { .. } => {
                        painter.circle(pos, 15., fill, (1.8, color));
                    }
                    Emitter::Area { .. } => {
                        painter.rect(
                            Rect::from_center_size(pos, vec2(34., 26.)),
                            4.,
                            fill,
                            (1.8, color),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                painter.text(
                    pos,
                    egui::Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    egui::FontId::proportional(14.),
                    color,
                );
            }
            if *tab == Tab::Lighting
                && is_selected
                && self.is_aiming
                && !lamp.is_manual
                && !matches!(lamp.emitter, Emitter::Point)
                && let Some((pos, scale)) = camera.project(view, lamp.target)
            {
                if let Some((start, _)) = center {
                    painter.line_segment([start, pos], (1., color.gamma_multiply(0.65)));
                }
                let handle = ui
                    .interact(
                        Rect::from_center_size(pos, vec2(32., 32.)).intersect(view),
                        ui.id().with(("aim", i)),
                        egui::Sense::drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if handle.dragged() {
                    lamp.follow = None;
                    lamp.target += camera.drag(handle.drag_delta(), scale);
                    moving = true;
                }
                painter.circle_stroke(pos, 10., (2., color));
                for d in [vec2(14., 0.), vec2(0., 14.)] {
                    painter.line_segment([pos - d, pos + d], (1.5, color));
                }
            }
        }
        moving
    }
}

#[test]
fn showing_orbit_controls_preserves_exact_light_positions() {
    let mut scene = crate::scene::Scene::default();
    let mut editor = LightEditor::default();
    editor.add(&mut scene.lighting, Lamp::area());
    let ctx = egui::Context::default();
    for (i, offset) in [(0, Vec3::new(0.12345, -2.56789, 12.)), (1, Vec3::ZERO)] {
        editor.select(Selection::Lamp(i));
        let lamp = &mut scene.lighting.lamps[i];
        lamp.position = lamp.target + offset;
        let original = lamp.position;
        let _ = ctx.run_ui(Default::default(), |ui| {
            editor.controls(ui, &mut scene, [&[], &[]], &mut Default::default())
        });
        assert_eq!(scene.lighting.lamps[i].position, original);
    }
}

#[test]
fn dragging_the_second_lamp_and_its_aim_keeps_the_first_fixed() {
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput};
    let ctx = Context::default();
    let view = Rect::from_min_size(Pos2::ZERO, vec2(1200., 650.));
    let camera = Camera::default();
    let mut lights = Lighting::default();
    let mut editor = LightEditor::default();
    let mut tab = Tab::Stage;
    editor.add(&mut lights, Lamp::area());
    lights.lamps[1].follow = Some(AimTarget::Mannequin(0));
    let position = lights.lamps[1].position;
    let target = lights.lamps[1].target;
    editor.select(Selection::Sun);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for (is_aiming, point) in [(false, position), (true, target)] {
        editor.is_aiming = is_aiming;
        let p = camera.project(view, point).unwrap().0;
        let q = p + vec2(40., -20.);
        for event in [
            Event::PointerMoved(p),
            button(p, true),
            Event::PointerMoved(q),
            button(q, false),
        ] {
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(view),
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    editor.overlay(ui, view, camera, &mut lights, &mut tab, &mut None);
                },
            );
        }
        assert!(tab == Tab::Lighting && editor.selected == Selection::Lamp(1));
        assert!(lights.lamps[0] == Lamp::spot());
        assert_eq!(lights.lamps[1].follow.is_none(), is_aiming);
        let changed = if is_aiming {
            lights.lamps[1].target
        } else {
            lights.lamps[1].position
        };
        assert!(camera.project(view, changed).unwrap().0.distance(q) < 0.01);
    }
}

fn palette(ui: &mut Ui, value: &mut [f32; 3], key: &str) {
    let rgb = Color32::from(egui::Rgba::from_rgb(value[0], value[1], value[2]));
    let id = ui.make_persistent_id((key, "hex"));
    let mut hex = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| format!("#{:02X}{:02X}{:02X}", rgb.r(), rgb.g(), rgb.b()));
    ui.horizontal(|ui| {
        let entry = ui.add(egui::TextEdit::singleline(&mut hex).desired_width(70.));
        if entry.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, hex.clone()));
        }
        if entry.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
            if let Ok(color) = Color32::from_hex(&hex)
                && hex.trim_start_matches('#').len() == 6
            {
                let [r, g, b, _] = egui::Rgba::from(color).to_array();
                *value = [r, g, b];
            }
        }
        for color in [
            Color32::WHITE,
            Color32::from_rgb(255, 193, 123),
            Color32::from_rgb(247, 115, 121),
            Color32::from_rgb(142, 191, 255),
            Color32::from_rgb(91, 219, 202),
        ] {
            if ui
                .add_sized([18., 18.], egui::Button::new("").fill(color))
                .clicked()
            {
                let [r, g, b, _] = egui::Rgba::from(color).to_array();
                *value = [r, g, b];
            }
        }
    });
}

#[test]
fn ctrl_select_lights_and_delete_together() {
    let mut lights = Lighting::default();
    let mut editor = LightEditor::for_scene(&lights);
    editor.add(&mut lights, Lamp::area());
    editor.add(&mut lights, Lamp::point());
    editor.choose(Selection::Lamp(1), true);
    editor.choose(Selection::Lamp(0), true);
    editor.choose(Selection::Lamp(1), true);
    editor.delete(&mut lights);
    assert_eq!(lights.lamps.len(), 1);
    assert!(matches!(lights.lamps[0].emitter, Emitter::Area { .. }));
    assert!(editor.selected == Selection::Sun);
}

#[test]
fn rename_only_the_double_clicked_light() {
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};
    let ctx = egui::Context::default();
    let mut lights = Lighting::default();
    lights.lamps.push(Lamp::area());
    let mut editor = LightEditor::for_scene(&lights);
    let mut frame = |events| {
        let mut pos = egui::Pos2::ZERO;
        let _ = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(205.);
                editor.list(ui, &mut lights, true);
                pos = ui.min_rect().center_bottom() - vec2(0., 12.);
            },
        );
        pos
    };
    let pos = frame(vec![]);
    for _ in 0..2 {
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
    }
    frame(vec![]);
    frame(vec![Event::Text("Key".into())]);
    frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(editor.title(&lights), "Key");
    assert_eq!(lights.lamps[0].label(0), "Spot 1");
}

#[test]
fn colour_and_kelvin_last_edit_wins() {
    use egui::{Event, Modifiers, PointerButton, RawInput};
    let ctx = egui::Context::default();
    let mut source = Source::new(1., 4200.);
    let mut frame = |events| {
        let mut pos = egui::Pos2::ZERO;
        let _ = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(280.);
                light_colour(ui, &mut source);
                pos = ui.min_rect().center_bottom() - vec2(0., 13.);
            },
        );
        (pos, source)
    };
    frame(vec![]);
    let mut click = |pos| {
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        frame(vec![])
    };
    let (bottom, _) = click(egui::pos2(70., 12.));
    let (_, custom) = click(egui::pos2(120., 65.));
    assert!(custom.is_rgb());
    let (_, temperature) = click(bottom);
    assert!(temperature.is_temperature && temperature.kelvin != 4200.);
    assert!(click(egui::pos2(100., 61.)).1.is_rgb());
}
