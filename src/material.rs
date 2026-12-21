use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum Finish {
    #[default]
    Standard,
    #[serde(alias = "Mirror")]
    Reflective,
    Glass,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct Material {
    pub color: [f32; 3],
    #[serde(default)]
    pub finish: Finish,
    #[serde(default = "matte")]
    pub roughness: f32,
    #[serde(default = "white")]
    pub tint: [f32; 3],
    #[serde(default)]
    pub optical_roughness: f32,
    #[serde(default = "glass_index")]
    pub ior: f32,
    #[serde(default)]
    pub scatter_depth: f32,
}

pub const IOR_RANGE: std::ops::RangeInclusive<f32> = 1.0..=4.;
pub const fn glass_index() -> f32 {
    1.5
}
const fn matte() -> f32 {
    1.
}
const fn white() -> [f32; 3] {
    [1.; 3]
}

impl Material {
    pub const OBJECT: Self = Self::new([0.72; 3]);
    pub const FIGURE: Self = Self::new([0.64; 3]);
    pub const FLOOR: Self = Self::new([0.48; 3]);

    pub const fn new(color: [f32; 3]) -> Self {
        Self {
            color,
            ior: glass_index(),
            scatter_depth: 0.,
            finish: Finish::Standard,
            roughness: matte(),
            tint: white(),
            optical_roughness: 0.,
        }
    }
    pub fn original_figure() -> Self {
        Self::new([0.39, 0.58, 0.74])
    }
    pub fn original_floor() -> Self {
        Self::new([0.46, 0.48, 0.52])
    }

    pub fn is_valid(self) -> bool {
        (0.0..=0.5).contains(&self.scatter_depth)
            && IOR_RANGE.contains(&self.ior)
            && self
                .color
                .into_iter()
                .chain(self.tint)
                .chain([self.roughness, self.optical_roughness])
                .all(|v| (0.0..=1.).contains(&v))
    }

    pub fn record(self) -> [f32; 4] {
        let ([r, g, b], roughness) = match self.finish {
            Finish::Standard => (self.color, self.roughness),
            Finish::Reflective | Finish::Glass => (self.tint, self.optical_roughness),
        };
        [r, g, b, roughness]
    }

    // Reflective surfaces reuse the glass IOR slot for mean scattering distance.
    pub fn optical_parameter(self) -> f32 {
        if self.finish == Finish::Reflective {
            self.scatter_depth
        } else {
            self.ior
        }
    }

    pub fn kind(self) -> f32 {
        match self.finish {
            Finish::Standard => 0.,
            Finish::Reflective => 1.,
            Finish::Glass => 2.,
        }
    }

    pub fn colour_control(&mut self, ui: &mut Ui) {
        let (label, color) = match self.finish {
            Finish::Standard => ("Base colour", &mut self.color),
            _ => ("Tint", &mut self.tint),
        };
        let mut picked = *color;
        if ui.color_edit_button_rgb(&mut picked).changed() {
            *color = picked;
        }
        ui.label(label);
    }

    pub fn controls(&mut self, ui: &mut Ui, initial: Self) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.selectable_value(&mut self.finish, Finish::Standard, "Standard");
            ui.selectable_value(&mut self.finish, Finish::Reflective, "Reflective");
            ui.selectable_value(&mut self.finish, Finish::Glass, "Glass");
        });
        ui.horizontal(|ui| {
            self.colour_control(ui);
            if ui.button("White").clicked() {
                match self.finish {
                    Finish::Standard => self.color = white(),
                    _ => self.tint = white(),
                }
            }
        });
        if self.finish == Finish::Glass {
            index_control(ui, &mut self.ior);
        }
        if self.finish == Finish::Reflective {
            ui.label("Subsurface scattering");
            ui.add(egui::Slider::new(&mut self.scatter_depth, 0.0..=0.5).fixed_decimals(3));
            ui.small("Depth in scene units · 0 for surface only");
        }
        let roughness = match self.finish {
            Finish::Standard => &mut self.roughness,
            _ => &mut self.optical_roughness,
        };
        ui.label("Roughness");
        ui.add(
            egui::Slider::new(roughness, 0.0..=1.)
                .clamping(egui::SliderClamping::Edits)
                .fixed_decimals(2),
        );
        ui.small(match self.finish {
            Finish::Standard => "Sharp highlights at 0, matte at 1.",
            Finish::Reflective => "Sharp at 0. Increase to blur reflections.",
            Finish::Glass => "Clear at 0. Increase for frosted glass.",
        });
        if ui.button("Reset material").clicked() {
            *self = initial;
        }
    }
}

pub fn index_control(ui: &mut Ui, ior: &mut f32) {
    ui.label("Index of refraction");
    ui.add(
        egui::Slider::new(ior, IOR_RANGE)
            .custom_parser(|text| text.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .fixed_decimals(3)
            .clamping(egui::SliderClamping::Edits),
    );
    ui.small("Click the number to type · Water 1.333");
}

#[test]
fn showing_glass_controls_preserves_saved_tint_and_index() {
    let saved = Material {
        finish: Finish::Glass,
        tint: [0.38, 0.89, 0.98],
        ior: 1.5204,
        optical_roughness: 0.1123,
        ..Material::OBJECT
    };
    let mut material = saved;
    let _ = egui::Context::default().run_ui(Default::default(), |ui| {
        material.controls(ui, Material::OBJECT)
    });
    assert_eq!(material, saved);
}
