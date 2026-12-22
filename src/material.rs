use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(from = "StoredMaterial")]
pub struct Material {
    pub color: [f32; 3],
    pub emission_colour: [f32; 3],
    pub luminance: f32,
    pub is_two_sided: bool,
    pub roughness: f32,
    pub diffuse_roughness: Option<f32>,
    pub reflectivity: f32,
    pub translucency: f32,
    pub tint_strength: f32,
    pub specular: f32,
    pub ior: f32,
    pub scatter_depth: f32,
    pub scatter_intensity: f32,
    pub light_absorption: f32,
    pub under_colour: Option<[f32; 3]>,
    pub coat: f32,
    pub coat_roughness: f32,
    pub coat_ior: f32,
    pub coat_colour: [f32; 3],
}

#[derive(Deserialize, Default)]
enum LegacyFinish {
    #[default]
    Standard,
    #[serde(alias = "Mirror")]
    Reflective,
    Glass,
}

#[derive(Deserialize)]
struct StoredMaterial {
    emission_colour: Option<[f32; 3]>,
    luminance: Option<f32>,
    is_two_sided: Option<bool>,
    color: [f32; 3],
    #[serde(default)]
    finish: LegacyFinish,
    tint: Option<[f32; 3]>,
    optical_roughness: Option<f32>,
    roughness: Option<f32>,
    diffuse_roughness: Option<f32>,
    reflectivity: Option<f32>,
    translucency: Option<f32>,
    tint_strength: Option<f32>,
    specular: Option<f32>,
    ior: Option<f32>,
    scatter_depth: Option<f32>,
    scatter_intensity: Option<f32>,
    light_absorption: Option<f32>,
    under_colour: Option<[f32; 3]>,
    coat: Option<f32>,
    coat_roughness: Option<f32>,
    coat_ior: Option<f32>,
    coat_colour: Option<[f32; 3]>,
}

impl From<StoredMaterial> for Material {
    fn from(old: StoredMaterial) -> Self {
        let mut m = Self::new(old.color);
        m.emission_colour = old.emission_colour.unwrap_or([1.; 3]);
        m.luminance = old.luminance.unwrap_or(0.);
        m.is_two_sided = old.is_two_sided.unwrap_or(false);
        m.diffuse_roughness = old.diffuse_roughness;
        m.roughness = old.roughness.unwrap_or(m.roughness);
        m.ior = old.ior.unwrap_or(m.ior);
        m.tint_strength = old.tint_strength.unwrap_or(1.);
        m.under_colour = old.under_colour;
        m.light_absorption = old.light_absorption.unwrap_or(0.);
        m.scatter_depth = old.scatter_depth.unwrap_or(0.);
        m.scatter_intensity = old.scatter_intensity.unwrap_or(m.scatter_intensity);
        m.specular = old.specular.unwrap_or(m.specular);
        m.coat = old.coat.unwrap_or(0.);
        m.coat_ior = old.coat_ior.unwrap_or(m.ior);
        m.coat_colour = old.coat_colour.unwrap_or([1.; 3]);
        m.coat_roughness = old.coat_roughness.unwrap_or(m.coat_roughness);
        m.reflectivity = old.reflectivity.unwrap_or(0.);
        m.translucency = old.translucency.unwrap_or(0.);
        if !matches!(old.finish, LegacyFinish::Standard) {
            m.color = old.tint.unwrap_or([1.; 3]);
            m.roughness = old.optical_roughness.unwrap_or(0.);
            if matches!(old.finish, LegacyFinish::Glass) {
                m.translucency = 1.;
                m.scatter_depth = 0.;
            } else {
                m.reflectivity = 1.;
                m.scatter_intensity = 0.65 * (m.scatter_depth / 0.02).min(1.);
                if m.scatter_depth == 0. {
                    m.scatter_intensity = 0.65;
                }
            }
        }
        m
    }
}

pub fn colour_button(ui: &mut Ui, rgb: &mut [f32; 3]) -> egui::Response {
    // egui 0.34 paints the picker markers centred on the edges at 0 and 1.
    // Adjust only the popup artwork so the full range stays selectable.
    let popup = ui.auto_id_with("popup");
    // The colour picker converts through HSV even on untouched frames.
    let mut edited = *rgb;
    let response = ui.color_edit_button_rgb(&mut edited);
    if response.changed() {
        *rgb = edited;
    }
    if egui::Popup::is_id_open(ui.ctx(), popup) {
        let layer = egui::LayerId::new(egui::Order::Foreground, popup);
        ui.ctx().graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(layer) else {
                return;
            };
            let mut bounds = egui::Rect::NOTHING;
            for index in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(index), |item| {
                    match &mut item.shape {
                        egui::Shape::Rect(r) => bounds = r.rect,
                        egui::Shape::Circle(c)
                            if bounds.width() == bounds.height() && bounds.width() > 20. =>
                        {
                            c.radius = 7.;
                            c.center = bounds.shrink(c.radius + c.stroke.width).clamp(c.center);
                        }
                        egui::Shape::Path(p) if p.points.len() == 3 && bounds.is_positive() => {
                            let rect = egui::Rect::from_points(&p.points);
                            let shift = bounds
                                .shrink2(rect.size() * 0.5 + egui::Vec2::splat(1.))
                                .clamp(rect.center())
                                - rect.center();
                            for point in &mut p.points {
                                *point += shift;
                            }
                        }
                        _ => {}
                    }
                });
            }
        });
    }
    response
}

pub const IOR_RANGE: std::ops::RangeInclusive<f32> = 1.0..=4.;
pub const fn glass_index() -> f32 {
    1.5
}

impl Material {
    pub const OBJECT: Self = Self::new([0.72; 3]);
    pub const FIGURE: Self = Self::new([0.64; 3]);
    pub const FLOOR: Self = Self::new([0.48; 3]);

    pub const fn new(color: [f32; 3]) -> Self {
        Self {
            color,
            emission_colour: [1.; 3],
            luminance: 0.,
            is_two_sided: false,
            ior: glass_index(),
            scatter_depth: 0.,
            light_absorption: 0.,
            under_colour: None,
            roughness: 1.,
            diffuse_roughness: None,
            reflectivity: 0.,
            translucency: 0.,
            tint_strength: 1.,
            specular: 1.,
            scatter_intensity: 0.65,
            coat: 0.,
            coat_roughness: 0.12,
            coat_ior: 1.5,
            coat_colour: [1.; 3],
        }
    }
    pub fn original_figure() -> Self {
        Self::new([0.39, 0.58, 0.74])
    }
    pub fn original_floor() -> Self {
        Self::new([0.46, 0.48, 0.52])
    }

    pub fn is_valid(self) -> bool {
        (0.0..=1e8).contains(&self.luminance)
            && (0.0..=0.5).contains(&self.scatter_depth)
            && (0.0..=16.).contains(&self.tint_strength)
            && IOR_RANGE.contains(&self.ior)
            && IOR_RANGE.contains(&self.coat_ior)
            && self
                .color
                .into_iter()
                .chain(self.under_colour.into_iter().flatten())
                .chain(self.emission_colour)
                .chain(self.coat_colour)
                .chain(self.diffuse_roughness)
                .chain([
                    self.roughness,
                    self.reflectivity,
                    self.translucency,
                    self.specular,
                    self.scatter_intensity,
                    self.light_absorption,
                    self.coat,
                    self.coat_roughness,
                ])
                .all(|v| (0.0..=1.).contains(&v))
    }

    pub fn emission(self) -> glam::Vec3 {
        let rgb = glam::Vec3::from_array(self.emission_colour);
        let y = rgb.dot(crate::lighting::LUMA);
        if y > 0. {
            rgb / y * self.luminance
        } else {
            glam::Vec3::ZERO
        }
    }
    pub fn layers(self) -> [[f32; 4]; 6] {
        let [r, g, b] = self.under_colour.unwrap_or(self.color);
        [
            [r, g, b, self.light_absorption],
            [
                self.reflectivity,
                self.translucency,
                self.specular,
                self.scatter_intensity,
            ],
            [
                self.scatter_depth,
                self.coat,
                self.coat_roughness,
                self.tint_strength,
            ],
            self.emission().extend(self.is_two_sided.into()).to_array(),
            glam::Vec3::from_array(self.coat_colour)
                .extend(self.coat_ior)
                .to_array(),
            [self.diffuse_roughness.unwrap_or(self.roughness), 0., 0., 0.],
        ]
    }

    pub fn record(self) -> [f32; 4] {
        let [r, g, b] = self.color;
        [r, g, b, self.roughness]
    }

    pub fn kind(self) -> f32 {
        if self.translucency > 0. { 2. } else { 0. }
    }

    pub fn colour_control(&mut self, ui: &mut Ui) {
        let mut colour = self.color;
        if colour_button(ui, &mut colour).changed() {
            self.color = colour;
        }
        ui.label("Base colour");
    }

    pub fn controls(&mut self, ui: &mut Ui, initial: Self) {
        use crate::inspector::{MATERIAL, help};
        static PRESETS: std::sync::LazyLock<std::collections::BTreeMap<String, Material>> =
            std::sync::LazyLock::new(|| {
                let data: serde_json::Value =
                    serde_json::from_str(include_str!("../docs/material-presets.json")).unwrap();
                serde_json::from_value(data["presets"].clone()).unwrap()
            });
        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
        ui.horizontal(|ui| {
            ui.label("Preset");
            egui::ComboBox::from_id_salt("preset")
                .width(ui.available_width() - 36.)
                .selected_text(
                    PRESETS
                        .iter()
                        .find(|(_, m)| *m == self)
                        .map_or("Custom", |(n, _)| n.as_str()),
                )
                .show_ui(ui, |ui| {
                    for (name, m) in PRESETS.iter() {
                        ui.selectable_value(self, *m, name);
                    }
                });
            if ui
                .add(egui::Button::new("↺").frame(false))
                .on_hover_text("Reset material")
                .clicked()
            {
                *self = initial;
            }
        });
        ui.separator();
        swatch(ui, "Base colour", &mut self.color, |ui| {
            crate::inspector::material_help(ui, "Base", "Base colour")
        });
        fine_slider(ui, "Metalness", &mut self.reflectivity, 1.);
        fine_slider(ui, "Surface roughness", &mut self.roughness, 1.);
        if self.reflectivity < 1. {
            index_control(ui, &mut self.ior);
        }
        ui.collapsing("Advanced", |ui| {
            let mut separate = self.diffuse_roughness.is_some();
            crate::controls::switch(ui, &mut separate, "Separate diffuse roughness");
            if separate {
                let roughness = self.diffuse_roughness.get_or_insert(self.roughness);
                fine_slider(ui, "Diffuse roughness", roughness, 1.);
            } else {
                self.diffuse_roughness = None;
            }
            fine_slider(ui, "Specular weight", &mut self.specular, 1.);
            fine_slider(ui, "Light absorption", &mut self.light_absorption, 1.);
        });
        if effect(ui, "Transmission", &mut self.translucency, 0.5) {
            fine_slider(ui, "Transmission weight", &mut self.translucency, 1.);
            fine_slider(ui, "Transmission tint", &mut self.tint_strength, 16.);
        }
        if effect(
            ui,
            "Subsurface scattering",
            &mut self.scatter_intensity,
            0.65,
        ) {
            fine_slider(ui, "Weight", &mut self.scatter_intensity, 1.);
            let mut colour = self.under_colour.unwrap_or(self.color);
            if swatch(ui, "Colour", &mut colour, |ui| {
                crate::inspector::material_help(ui, "Subsurface", "Colour")
            }) {
                self.under_colour = Some(colour);
            }
            fine_slider(ui, "Radius", &mut self.scatter_depth, 0.5);
            if self.under_colour.is_some() && ui.small_button("Match base").clicked() {
                self.under_colour = None;
            }
        }
        if effect(ui, "Clear coat", &mut self.coat, 0.5) {
            fine_slider(ui, "Coat strength", &mut self.coat, 1.);
            fine_slider(ui, "Coat roughness", &mut self.coat_roughness, 1.);
            swatch(ui, "Colour", &mut self.coat_colour, |ui| {
                crate::inspector::material_help(ui, "Clear coat", "Colour")
            });
            crate::controls::row(
                ui,
                |ui| {
                    ui.label("IOR");
                    crate::inspector::material_help(ui, "Clear coat", "IOR");
                },
                |ui| field(ui, &mut self.coat_ior, IOR_RANGE),
            );
        }
        if effect(ui, "Emission", &mut self.luminance, 1.) {
            swatch(ui, "Colour", &mut self.emission_colour, |ui| {
                help(ui, crate::inspector::LIGHT, "Emission colour")
            });
            crate::controls::slider_row(
                ui,
                |ui| {
                    ui.label("Luminance");
                    help(ui, crate::inspector::LIGHT, "Emission luminance");
                },
                egui::Slider::new(&mut self.luminance, 0.0..=1e8)
                    .logarithmic(true)
                    .suffix(" cd/m²"),
            );
            ui.horizontal(|ui| {
                crate::controls::switch(ui, &mut self.is_two_sided, "Two-sided");
                crate::inspector::popup(
                    ui,
                    "Two-sided",
                    "Emit from the back of the surface as well as the front.",
                );
            });
        }
        ui.separator();
        crate::inspector::inventory(ui, MATERIAL);
    }
}

fn swatch(ui: &mut Ui, label: &str, rgb: &mut [f32; 3], help: impl FnOnce(&mut Ui)) -> bool {
    let mut changed = false;
    crate::controls::row(
        ui,
        |ui| {
            ui.label(label);
            help(ui);
        },
        |ui| {
            ui.scope(|ui| {
                ui.spacing_mut().interact_size = egui::vec2(ui.available_width(), 22.);
                changed = colour_button(ui, rgb).changed();
            });
        },
    );
    changed
}

fn effect(ui: &mut Ui, name: &str, value: &mut f32, initial: f32) -> bool {
    let id = ui.make_persistent_id(name);
    let active = *value > 0.;
    let enabled = crate::controls::section(ui, name, active);
    if enabled != active {
        if enabled {
            *value = ui.data(|d| d.get_temp(id)).unwrap_or(initial);
        } else {
            ui.data_mut(|d| d.insert_temp(id, *value));
            *value = 0.;
        }
    }
    enabled
}

fn fine_slider(ui: &mut Ui, label: &str, value: &mut f32, max: f32) {
    let short = match label {
        "Surface roughness" | "Coat roughness" => "Roughness",
        "Coat strength" | "Transmission weight" => "Weight",
        "Transmission tint" => "Tint",
        other => other,
    };
    crate::controls::row(
        ui,
        |ui| {
            ui.label(short);
            use crate::inspector::{material_help, popup};
            match label {
                "Coat strength" => material_help(ui, "Clear coat", "Weight"),
                "Coat roughness" => material_help(ui, "Clear coat", "Roughness"),
                "Surface roughness" => material_help(ui, "Surface", "Surface roughness (specular)"),
                "Metalness" | "Diffuse roughness" => material_help(ui, "Base", label),
                "Transmission weight" => material_help(ui, "Transmission", label),
                "Weight" | "Radius" => material_help(ui, "Subsurface", label),
                "Light absorption" => popup(
                    ui,
                    label,
                    "Darkens light travelling inside the material, especially along longer paths.",
                ),
                "Transmission tint" => popup(
                    ui,
                    label,
                    "Controls how strongly the base colour filters transmitted light. Zero leaves it untinted.",
                ),
                _ => material_help(ui, "Surface", label),
            }
        },
        |ui| field(ui, value, 0.0..=max),
    );
}

fn field(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.spacing_mut().slider_width = (ui.available_width() - 62.).max(50.);
    let min = *range.start();
    let span = range.end() - min;
    // A cubic scale gives small material weights more travel. IOR stays linear.
    let mut position = ((*value - min) / span).clamp(0., 1.);
    if min == 0. {
        position = position.cbrt();
    }
    let response = crate::controls::slider(
        ui,
        egui::Slider::new(&mut position, 0.0..=1.)
            .show_value(false)
            .smart_aim(false)
            .max_decimals(7),
    );
    if response.changed() {
        let t = if min == 0. {
            position.powi(3)
        } else {
            position
        };
        *value = ((min + span * t) * 100000.).round() / 100000.;
    }
    ui.add_sized(
        [56., 22.],
        egui::DragValue::new(value)
            .speed(0.00001)
            .custom_formatter(|v, _| {
                let precise = format!("{v:.5}");
                let len = precise
                    .trim_end_matches('0')
                    .len()
                    .max(precise.find('.').unwrap_or(0) + 3);
                precise[..len.min(precise.len())].to_owned()
            })
            .max_decimals(5)
            .range(range)
            .clamp_existing_to_range(false)
            .custom_parser(|text| text.trim().parse::<f64>().ok().filter(|v| v.is_finite())),
    );
}

pub fn index_control(ui: &mut Ui, ior: &mut f32) {
    crate::controls::row(
        ui,
        |ui| {
            ui.label("IOR");
            crate::inspector::material_help(ui, "Surface", "Index of refraction");
        },
        |ui| field(ui, ior, IOR_RANGE),
    );
}

#[test]
fn legacy_optical_surfaces_keep_the_active_colour_and_roughness() {
    for (name, mirror, glass) in [
        ("Mirror", 1., 0.),
        ("Reflective", 1., 0.),
        ("Glass", 0., 1.),
    ] {
        let m: Material=serde_json::from_value(serde_json::json!({
            "finish":name,"color":[0,0,0],"tint":[0.2,0.8,1],"optical_roughness":0.22,"roughness":0.6
        })).unwrap();
        assert_eq!(m.record(), [0.2, 0.8, 1., 0.22]);
        assert_eq!(m.layers()[2][3], 1.);
        assert_eq!((m.reflectivity, m.translucency), (mirror, glass));
    }
}

#[test]
fn picker_markers_stay_within_the_colour_field_at_extremes() {
    use egui::Shape;
    for rgb in [[1., 0., 0.], [0., 0., 0.], [1., 1., 1.]] {
        let ctx = egui::Context::default();
        let mut colour = rgb;
        let mut show = || {
            ctx.run_ui(Default::default(), |ui| {
                egui::Popup::open_id(ui.ctx(), ui.auto_id_with("popup"));
                colour_button(ui, &mut colour);
            })
        };
        show();
        let output = show();
        let mut field = egui::Rect::NOTHING;
        let mut markers = 0;
        for item in output.shapes {
            match item.shape {
                Shape::Rect(r) => field = r.rect,
                Shape::Circle(_) | Shape::Path(_) => {
                    assert!(field.contains_rect(item.shape.visual_bounding_rect()));
                    markers += 1;
                }
                _ => {}
            }
        }
        assert_eq!(markers, 2);
        assert_eq!(colour, rgb);
    }
}

#[test]
fn showing_material_controls_preserves_precise_values() {
    let saved = Material {
        roughness: 0.1123,
        diffuse_roughness: Some(0.53321),
        coat: 0.5,
        coat_colour: [0.3421, 0.542, 1.],
        coat_ior: 1.4378,
        light_absorption: 0.00003,
        scatter_depth: 0.00007,
        under_colour: Some([0.075, 0.7, 0.33]),
        ior: 1.5204,
        ..Material::OBJECT
    };
    let mut material = saved;
    let _ = egui::Context::default().run_ui(Default::default(), |ui| {
        material.controls(ui, Material::OBJECT)
    });
    assert_eq!(material, saved);
}

#[test]
fn layer_optics_round_trip_and_validate_independently() {
    let src = serde_json::json!({"color":[0.5,0.6,0.7],"ior":1.2,"diffuse_roughness":0.25,"coat":0.8,"coat_ior":1.75,"coat_colour":[0.125,0.5,1.]});
    let m: Material = serde_json::from_value(src.clone()).unwrap();
    let stored = serde_json::to_value(m).unwrap();
    for key in ["coat_ior", "coat_colour", "diffuse_roughness"] {
        assert_eq!(stored[key], src[key]);
    }
    assert!(m.is_valid());
    for (key, bad) in [
        ("diffuse_roughness", serde_json::json!(1.01)),
        ("coat_ior", serde_json::json!(0.9)),
        ("coat_colour", serde_json::json!([0., -0.1, 1.])),
    ] {
        let mut input = src.clone();
        input[key] = bad;
        assert!(
            !serde_json::from_value::<Material>(input)
                .unwrap()
                .is_valid()
        );
    }
}

#[test]
fn material_switch_restores_strength_without_reordering_sections() {
    use egui::{Context, Event, PointerButton, RawInput, Shape};
    let ctx = Context::default();
    ctx.global_style_mut(crate::controls::theme);
    let mut material = Material {
        coat: 0.37219,
        ..Material::OBJECT
    };
    let mut frame = |events| {
        let out = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(320.);
                material.controls(ui, Material::OBJECT);
            },
        );
        let sections: Vec<_> = out
            .shapes
            .into_iter()
            .filter_map(|shape| {
                if let Shape::Text(text) = shape.shape {
                    match text.galley.text() {
                        "Transmission" | "Subsurface scattering" | "Clear coat" | "Emission" => {
                            Some((text.galley.text().to_owned(), text.pos + egui::vec2(8., 6.)))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            sections
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            [
                "Transmission",
                "Subsurface scattering",
                "Clear coat",
                "Emission"
            ]
        );
        (sections[2].1, material.coat)
    };
    let (pos, _) = frame(vec![]);
    for expected in [0., 0.37219] {
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), click(true)]);
        assert_eq!(frame(vec![click(false)]).1, expected);
    }
}
