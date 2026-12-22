use crate::{
    GOLD, Tab,
    camera::Camera,
    lighting::{AimTarget, Emitter, Lamp, LampOrbit, Lighting, MAX_LAMPS, Source, Stencil},
};
use eframe::egui::{self, Color32, Rect, Ui, vec2};
use glam::Vec3;

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Sun,
    Sky,
    Lamp(usize),
}

#[derive(Clone)]
pub struct LightEditor {
    selected: Selection,
    is_aiming: bool,
    orbit: Option<LampOrbit>,
    error: String,
}

impl Default for LightEditor {
    fn default() -> Self {
        Self {
            selected: Selection::Lamp(0),
            is_aiming: false,
            orbit: None,
            error: String::new(),
        }
    }
}

fn row(
    ui: &mut Ui,
    selected: &mut Option<Selection>,
    id: Selection,
    name: &str,
    source: &mut Source,
) {
    ui.horizontal(|ui| {
        crate::controls::switch(ui, &mut source.is_enabled, "")
            .on_hover_text("Switch light on or off");
        let [r, g, b] = source.tint().sqrt().to_array().map(|c| (c * 255.) as u8);
        let (rect, _) = ui.allocate_exact_size(vec2(14., 14.), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 6., Color32::from_rgb(r, g, b));
        let button = egui::Button::selectable(*selected == Some(id), name);
        if ui.add_sized([95., 23.], button).clicked() {
            *selected = Some(id);
        }
        if source.is_rgb() {
            ui.small("RGB");
        } else {
            ui.small(format!("{:.0} K", source.kelvin));
        }
    });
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

fn coordinates(ui: &mut Ui, v: &mut Vec3) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, c) in ["X", "Y", "Z"].into_iter().enumerate() {
            ui.add(
                egui::DragValue::new(&mut v[i])
                    .custom_formatter(crate::inspector::cm)
                    .custom_parser(crate::inspector::parse_cm)
                    .prefix(format!("{c} "))
                    .speed(0.01)
                    .fixed_decimals(2),
            );
        }
    });
}

impl LightEditor {
    pub fn select_sky(&mut self) {
        self.select(Selection::Sky);
    }
    pub fn is_sky_selected(&self) -> bool {
        self.selected == Selection::Sky
    }
    pub fn for_scene(lights: &Lighting) -> Self {
        let mut ui = Self::default();
        if lights.lamps.is_empty() {
            ui.selected = Selection::Sun;
        }
        ui
    }

    fn select(&mut self, selection: Selection) {
        if self.selected != selection {
            self.selected = selection;
            self.orbit = None;
            self.is_aiming = false;
            self.error.clear();
        }
    }

    pub fn load(&mut self, lights: &mut Lighting, path: &std::path::Path) {
        let Selection::Lamp(i) = self.selected else {
            self.error = "Select a spotlight before dropping a PNG.".into();
            return;
        };
        let Emitter::Spot { stencil, .. } = &mut lights.lamps[i].emitter else {
            self.error = "Select a spotlight before dropping a PNG.".into();
            return;
        };
        let mut values = Vec::new();
        match std::fs::read(path)
            .map_err(image::ImageError::IoError)
            .and_then(|b| crate::mask::import(&mut values, b))
        {
            Ok(()) => {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into();
                *stencil = Some(Stencil::new(name, values));
                self.error.clear();
            }
            Err(_) => self.error = "Choose a valid PNG image.".into(),
        }
    }

    fn add(&mut self, lights: &mut Lighting, mut lamp: Lamp) {
        let i = lights.lamps.len();
        if i >= MAX_LAMPS {
            return;
        }
        let step = if lamp.position.x > 0. { -0.42 } else { 0.42 };
        while lights
            .lamps
            .iter()
            .any(|l| l.position.distance(lamp.position) < 0.15)
        {
            lamp.position.x += step;
        }
        lights.lamps.push(lamp);
        self.select(Selection::Lamp(i));
    }

    fn orbit_controls(&mut self, ui: &mut Ui, lamp: &mut Lamp) {
        // Keep the chosen azimuth directly overhead, where XYZ alone cannot recover it.
        let initial = self
            .orbit
            .filter(|o| o.position(lamp.target) == lamp.position)
            .unwrap_or_else(|| lamp.orbit());
        let mut orbit = initial;
        ui.strong("Orbit around aim target");
        slider(ui, "Distance", &mut orbit.distance, 0.01..=10., "");
        slider(ui, "Altitude", &mut orbit.altitude, -90.0..=90., "°");
        slider(ui, "Azimuth", &mut orbit.azimuth, -180.0..=180., "°");
        if orbit != initial {
            lamp.position = orbit.position(lamp.target);
        }
        self.orbit = Some(orbit);
    }

    pub fn list(&mut self, ui: &mut Ui, lights: &mut Lighting, is_active: bool) {
        ui.horizontal(|ui| {
            ui.add_enabled_ui(lights.lamps.len() < MAX_LAMPS, |ui| {
                if ui.button("+ Spot").clicked() {
                    self.add(lights, Lamp::spot());
                }
                if ui.button("+ Area").clicked() {
                    self.add(lights, Lamp::area());
                }
                if ui.button("+ Point").clicked() {
                    self.add(lights, Lamp::point());
                }
            });
        });
        if lights.lamps.len() == MAX_LAMPS {
            ui.small("8 local lights in use");
        }
        let mut selected = is_active.then_some(self.selected);
        row(ui, &mut selected, Selection::Sun, "Sun", &mut lights.sun);
        row(ui, &mut selected, Selection::Sky, "Sky", &mut lights.sky);
        for (i, lamp) in lights.lamps.iter_mut().enumerate() {
            let kind = match lamp.emitter {
                Emitter::Spot { .. } => "Spot",
                Emitter::Area { .. } => "Area",
                Emitter::Point => "Point",
            };
            row(
                ui,
                &mut selected,
                Selection::Lamp(i),
                &format!("{kind} {}", i + 1),
                &mut lamp.source,
            );
        }
        if let Some(id) = selected {
            self.select(id);
        }
    }
    pub fn controls(
        &mut self,
        ui: &mut Ui,
        scene: &mut crate::scene::Scene,
        stages: [&[crate::shapes::Shape]; 2],
    ) {
        let lights = &mut scene.lighting;
        ui.spacing_mut().item_spacing = vec2(6., 7.);
        ui.spacing_mut().slider_width = 104.;
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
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
        let source = match self.selected {
            Selection::Sun => &mut lights.sun,
            Selection::Sky => &mut lights.sky,
            Selection::Lamp(i) => &mut lights.lamps[i].source,
        };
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
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!source.is_rgb(), "Temperature")
                .clicked()
            {
                source.is_temperature = true;
            }
            if ui.selectable_label(source.is_rgb(), "Custom").clicked() {
                source.is_temperature = false;
                source.colour = Some(source.tint().to_array());
            }
            let mut rgb = source.tint().to_array();
            if crate::material::colour_button(ui, &mut rgb).changed() {
                source.is_temperature = false;
                source.colour = Some(rgb);
            }
        });
        if !source.is_rgb() {
            slider(
                ui,
                "Temperature",
                &mut source.kelvin,
                2000.0..=12000.0,
                " K",
            );
        }
        if source.is_rgb()
            && let Some(colour) = &mut source.colour
        {
            palette(ui, colour, "source");
        }
        let mut enabled = source.gel.is_some() && !source.is_gel_bypassed;
        ui.horizontal(|ui| {
            if crate::controls::switch(ui, &mut enabled, "Gel").changed() {
                source.is_gel_bypassed = !enabled;
                if enabled {
                    source.gel.get_or_insert([0.5, 0.75, 1.]);
                }
                if enabled && source.gel_strength == 0. {
                    source.gel_strength = 1.;
                }
            }
            crate::inspector::help(ui, crate::inspector::LIGHT, "Gel");
        });
        if enabled && let Some(gel) = &mut source.gel {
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
            Selection::Sky => {
                ui.small("Soft fill from all directions, blocked by the scene.");
            }
            Selection::Lamp(i) => {
                let lamp = &mut lights.lamps[i];
                ui.separator();
                ui.strong("Position · cm");
                coordinates(ui, &mut lamp.position);
                if !matches!(lamp.emitter, Emitter::Point) {
                    ui.horizontal(|ui| {
                        ui.strong("Aim target · cm");
                        if ui.button("Reset aim").clicked() {
                            lamp.follow = None;
                            lamp.target = Vec3::Y;
                        }
                    });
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
                    egui::ComboBox::from_id_salt("light_target")
                        .width(203.)
                        .selected_text(label(lamp.follow))
                        .show_ui(ui, |ui| {
                            let mut option = |target| {
                                ui.selectable_value(&mut lamp.follow, target, label(target));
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
                    if let Some(center) = lamp
                        .follow
                        .and_then(|target| target.center(&scene.figures, stages))
                    {
                        lamp.target = center;
                    }
                    let aim = lamp.target;
                    coordinates(ui, &mut lamp.target);
                    if lamp.target != aim {
                        lamp.follow = None;
                    }
                    crate::controls::switch(ui, &mut self.is_aiming, "Show aim handle");
                    if lamp.position.distance(lamp.target) < 0.001 {
                        ui.colored_label(GOLD, "Move the target away from the light.");
                    }
                    self.orbit_controls(ui, lamp);
                }
                ui.separator();
                crate::controls::switch(ui, &mut lamp.is_source_visible, "Show source")
                    .on_hover_text(
                        "Show the emitting face directly in the camera. Reflections stay lit.",
                    );
                slider(ui, "Sharpness", &mut lamp.sharpness, 0.0..=1., "");
                match &mut lamp.emitter {
                    Emitter::Point => {
                        slider(ui, "Source radius", &mut lamp.radius, 0.0..=1., "");
                        ui.small("Emits in all directions. Sharpness concentrates the glow at the centre for harder shadows.");
                    }
                    Emitter::Area {
                        size,
                        roll,
                        is_ring,
                        ring_width,
                        falloff,
                    } => {
                        ui.small("Higher sharpness narrows the beam.");
                        crate::controls::switch(ui, &mut lamp.is_two_sided, "Two-sided emission");
                        crate::controls::switch(ui, &mut lamp.is_luminance, "Fixed luminance");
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
                        if *is_ring {
                            slider(ui, "Diameter", &mut size.x, 0.05..=5., "");
                            if *ring_width < 1. {
                                slider(ui, "Ring width", ring_width, 0.02..=0.99, "");
                            }
                        } else {
                            slider(ui, "Width", &mut size.x, 0.05..=5., "");
                            slider(ui, "Height", &mut size.y, 0.05..=5., "");
                            slider(ui, "Roll", roll, -180.0..=180.0, "°");
                        }
                        slider(ui, "Edge falloff", falloff, 0.0..=1., "");
                    }
                    Emitter::Spot { spread, stencil } => {
                        slider(ui, "Beam angle", spread, 5.0..=150.0, "°");
                        slider(ui, "Source radius", &mut lamp.radius, 0.0..=1., "");
                        ui.small(format!(
                            "Beam at target · {:.2} units across",
                            2. * lamp.position.distance(lamp.target)
                                * (*spread * 0.5).to_radians().tan()
                        ));
                        ui.small("Source radius sets visible size and softens shadows.");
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
                ui.add_space(4.);
                if ui.button("Remove light").clicked() {
                    lights.lamps.remove(i);
                    self.select(Selection::Sun);
                }
            }
        }
        ui.collapsing("Artistic override", |ui| {
            slider(ui, "AO intensity", &mut lights.ao_intensity, 0.0..=4.0, "");
        });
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
            if *tab == Tab::Lighting && is_selected && matches!(lamp.emitter, Emitter::Area { .. })
            {
                let (u, v) = lamp.panel_axes();
                if let Emitter::Area {
                    is_ring: true,
                    ring_width,
                    ..
                } = lamp.emitter
                {
                    for radius in [0.5, 0.5 * (1. - ring_width)] {
                        let points: Option<Vec<_>> = (0..64)
                            .map(|j| {
                                let (s, c) = (std::f32::consts::TAU * j as f32 / 64.).sin_cos();
                                camera
                                    .project(view, lamp.position + radius * (u * c + v * s))
                                    .map(|(p, _)| p)
                            })
                            .collect();
                        if let Some(points) = points {
                            painter.add(egui::Shape::closed_line(
                                points,
                                (1.5, color.gamma_multiply(0.8)),
                            ));
                        }
                    }
                } else {
                    let corners = [-u - v, u - v, u + v, -u + v]
                        .map(|d| camera.project(view, lamp.position + d * 0.5));
                    if let [Some((a, _)), Some((b, _)), Some((c, _)), Some((d, _))] = corners {
                        painter.add(egui::Shape::closed_line(
                            vec![a, b, c, d],
                            (1.5, color.gamma_multiply(0.8)),
                        ));
                    }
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
                        lamp.position += camera.drag(handle.drag_delta(), scale);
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
            editor.controls(ui, &mut scene, [&[], &[]])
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
