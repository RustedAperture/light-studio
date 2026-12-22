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
    let response = ui.color_edit_button_rgb(rgb);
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
        ui.horizontal(|ui| {
            self.colour_control(ui);
            if ui.button("White").clicked() {
                self.color = [1.; 3];
            }
        });
        ui.spacing_mut().item_spacing.y = 4.;
        fine_slider(ui, "Roughness", &mut self.roughness, 1.);
        ui.small("Lower roughness for clear glass or mirror reflections.");
        fine_slider(ui, "Reflectivity", &mut self.reflectivity, 1.);
        fine_slider(ui, "Specular strength", &mut self.specular, 1.);
        ui.small("Zero removes highlights and reflections.");
        fine_slider(ui, "Translucency", &mut self.translucency, 1.);
        fine_slider(ui, "Transmission tint", &mut self.tint_strength, 16.);
        ui.small("0 is clear · 1 is original · higher tints more");
        index_control(ui, &mut self.ior);
        fine_slider(ui, "Light absorption", &mut self.light_absorption, 1.);
        ui.small("Darkens the body. Surface highlights and clear coat stay bright.");
        ui.separator();
        ui.strong("Subsurface scattering");
        fine_slider(ui, "Intensity", &mut self.scatter_intensity, 1.);
        fine_slider(ui, "Depth", &mut self.scatter_depth, 0.5);
        ui.small("Zero depth or intensity turns scattering off.");
        ui.horizontal(|ui| {
            let mut colour = self.under_colour.unwrap_or(self.color);
            if colour_button(ui, &mut colour).changed() {
                self.under_colour = Some(colour);
            }
            ui.label("Underlayer");
            if ui
                .add_enabled(self.under_colour.is_some(), egui::Button::new("Match base"))
                .clicked()
            {
                self.under_colour = None;
            }
        });
        ui.separator();
        ui.strong("Clear coat");
        fine_slider(ui, "Coat strength", &mut self.coat, 1.);
        fine_slider(ui, "Coat roughness", &mut self.coat_roughness, 1.);
        ui.small("For glossy latex, try a dark base, full coat and low coat roughness.");
        if ui.button("Reset material").clicked() {
            *self = initial;
        }
    }
}

fn fine_slider(ui: &mut Ui, label: &str, value: &mut f32, max: f32) {
    ui.label(label);
    ui.horizontal(|ui| {
        // A cubic scale gives small values more travel while leaving the upper range usable.
        let mut position = (*value / max).cbrt();
        if ui
            .add(
                egui::Slider::new(&mut position, 0.0..=1.)
                    .smart_aim(false)
                    .show_value(false),
            )
            .changed()
        {
            *value = (max * position.powi(3) * 100_000.).round() / 100_000.;
        }
        ui.add(
            egui::DragValue::new(value)
                .range(0.0..=max)
                .speed(0.00001)
                .fixed_decimals(5)
                .custom_parser(|text| text.trim().parse::<f64>().ok().filter(|v| v.is_finite())),
        )
        .on_hover_text("Drag for fine adjustments or click to type.");
    });
}

pub fn index_control(ui: &mut Ui, ior: &mut f32) {
    ui.label("Index of refraction");
    ui.add(
        egui::Slider::new(ior, IOR_RANGE)
            .custom_parser(|text| text.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .smart_aim(false)
            .drag_value_speed(0.00001)
            .fixed_decimals(5)
            .clamping(egui::SliderClamping::Edits),
    );
    ui.small("Click the number to type · Water 1.333");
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
