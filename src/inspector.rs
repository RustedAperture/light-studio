use crate::display::{Display, ToneCurve};
use eframe::egui::{self, Ui};
pub const CAMERA: &str = include_str!("../docs/camera-tooltips.txt");
pub const LIGHT: &str = include_str!("../docs/light-tooltips.txt");
pub const MATERIAL: &str = include_str!("../docs/material-tooltips.txt");

pub fn help(ui: &mut Ui, doc: &str, key: &str) {
    let Some((title, text)) =
        doc.lines()
            .filter_map(|line| line.split_once(" — "))
            .find(|(label, _)| {
                *label == key
                    || label
                        .strip_prefix(key)
                        .is_some_and(|end| end.starts_with(" ("))
            })
    else {
        return;
    };
    popup(ui, title, text);
}
pub fn material_help(ui: &mut Ui, section: &str, key: &str) {
    let body = MATERIAL
        .split_once(&format!("[{section}]"))
        .expect("material section")
        .1
        .split("\n[")
        .next()
        .unwrap();
    let (_, text) = body
        .lines()
        .filter_map(|line| line.split_once(" — "))
        .find(|(name, _)| *name == key)
        .expect("material property");
    popup(ui, &format!("{section} · {key}"), text);
}
pub fn popup(ui: &mut Ui, title: &str, text: &str) {
    let button = ui
        .add(
            egui::Button::new("?")
                .corner_radius(10)
                .min_size(egui::vec2(18., 18.)),
        )
        .on_hover_text(title);
    egui::Popup::from_toggle_button_response(&button).show(|ui| {
        ui.set_width(226.);
        ui.horizontal(|ui| {
            ui.strong(title);
            if ui.small_button("×").clicked() {
                ui.close();
            }
        });
        ui.label(text);
    });
}
pub fn inventory(ui: &mut Ui, doc: &str) {
    ui.collapsing("Setting guide", |ui| {
        let mut section = "";
        for line in doc.lines() {
            if line.starts_with('[') && !line.starts_with("[ ]") {
                section = line.trim_matches(['[', ']']).split(" |").next().unwrap();
                ui.strong(section);
            } else if let Some((label, text)) = line.split_once(" — ")
                && label != "Light Study"
            {
                ui.horizontal(|ui| {
                    popup(ui, &format!("{section} · {label}"), text);
                    ui.label(label);
                });
            }
        }
    });
}
pub fn exposure(ui: &mut Ui, d: &mut Display) {
    ui.separator();
    ui.strong("Exposure and colour");
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.is_auto, "Auto exposure");
        help(ui, CAMERA, "Auto exposure");
    });
    for (key, value, range, unit) in [
        ("Exposure compensation", &mut d.stops, -12.0..=12., " stops"),
        ("White balance", &mut d.kelvin, 2000.0..=12000., " K"),
        ("White balance tint", &mut d.tint, -1.0..=1., ""),
    ] {
        ui.horizontal(|ui| {
            ui.label(key);
            help(ui, CAMERA, key);
        });
        ui.add(
            egui::Slider::new(value, range)
                .clamping(egui::SliderClamping::Edits)
                .suffix(unit),
        );
    }
    ui.horizontal(|ui| {
        for (mode, name) in [
            (ToneCurve::Reinhard, "Reinhard"),
            (ToneCurve::Linear, "Linear"),
            (ToneCurve::Filmic, "Filmic"),
        ] {
            ui.selectable_value(&mut d.curve, mode, name);
        }
        help(ui, CAMERA, "Tone mapping");
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.is_clipping_visible, "Highlight clipping");
        help(ui, CAMERA, "Highlight clipping");
    });
    if ui.button("Reset exposure and colour").clicked() {
        *d = Display::default();
    }
}

pub fn cm(value: f64, _: std::ops::RangeInclusive<usize>) -> String {
    format!("{:.1}", value * crate::scene::CM_PER_UNIT)
}
pub fn parse_cm(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .map(|n| n / crate::scene::CM_PER_UNIT)
}
