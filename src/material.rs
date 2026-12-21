use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum Finish {
    #[default]
    Standard,
    Mirror,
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
        self.color
            .into_iter()
            .chain(self.tint)
            .chain([self.roughness, self.optical_roughness])
            .all(|v| (0.0..=1.).contains(&v))
    }

    pub fn record(self) -> [f32; 4] {
        let ([r, g, b], roughness) = match self.finish {
            Finish::Standard => (self.color, self.roughness),
            Finish::Mirror | Finish::Glass => (self.tint, self.optical_roughness),
        };
        [r, g, b, roughness]
    }

    pub fn kind(self) -> f32 {
        match self.finish {
            Finish::Standard => 0.,
            Finish::Mirror => 1.,
            Finish::Glass => 2.,
        }
    }

    pub fn colour_control(&mut self, ui: &mut Ui) {
        let (label, color) = match self.finish {
            Finish::Standard => ("Base colour", &mut self.color),
            _ => ("Tint", &mut self.tint),
        };
        ui.color_edit_button_rgb(color);
        ui.label(label);
    }

    pub fn controls(&mut self, ui: &mut Ui, initial: Self) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.finish, Finish::Standard, "Standard");
            ui.selectable_value(&mut self.finish, Finish::Mirror, "Mirror");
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
            Finish::Mirror => "Sharp at 0. Increase to blur reflections.",
            Finish::Glass => "Clear at 0. Increase for frosted glass.",
        });
        if ui.button("Reset material").clicked() {
            *self = initial;
        }
    }
}
