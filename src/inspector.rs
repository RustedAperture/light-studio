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
    let (rect, button) = ui.allocate_exact_size(egui::vec2(17., 20.), egui::Sense::click());
    let button = button
        .on_hover_text(title)
        .on_hover_cursor(egui::CursorIcon::Help);
    let hot = button.hovered() || button.has_focus();
    let ink = if hot {
        crate::GOLD
    } else {
        egui::Color32::from_gray(184)
    };
    ui.painter().circle_stroke(rect.center(), 7.3, (1., ink));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        egui::FontId::proportional(12.),
        ink,
    );
    egui::Popup::from_toggle_button_response(&button).show(|ui| {
        ui.set_width(226.);
        ui.horizontal(|ui| {
            ui.colored_label(crate::GOLD, title);
            if ui.small_button("×").clicked() {
                ui.close();
            }
        });
        ui.label(text);
    });
}
pub fn inventory(ui: &mut Ui, doc: &str) {
    ui.collapsing(egui::RichText::new("Setting guide").strong(), |ui| {
        let mut section = "";
        for line in doc.lines() {
            if line.starts_with('[') && !line.starts_with("[ ]") {
                section = line.trim_matches(['[', ']']).split(" |").next().unwrap();
                ui.strong(section);
            } else if let Some((label, text)) = line.split_once(" — ")
                && label != "Light Studio"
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
        crate::controls::switch(ui, &mut d.is_auto, "Auto exposure");
        help(ui, CAMERA, "Auto exposure");
    });
    if !d.is_auto {
        let [min, max] = Display::SHUTTER_RANGE;
        ui.add(
            egui::Slider::new(&mut d.shutter_seconds, min..=max)
                .logarithmic(true)
                .suffix(" s")
                .text("Shutter speed"),
        );
        ui.add(
            egui::Slider::new(&mut d.iso, 25.0..=102400.)
                .logarithmic(true)
                .text("ISO"),
        );
    }
    let stops = if d.is_auto {
        &mut d.auto_stops
    } else {
        &mut d.stops
    };
    for (key, value, range, unit) in [
        ("Exposure compensation", stops, -20.0..=12., " stops"),
        ("White balance", &mut d.kelvin, 2000.0..=12000., " K"),
        ("White balance tint", &mut d.tint, -1.0..=1., ""),
    ] {
        let short = match key {
            "Exposure compensation" => "Compensation",
            "White balance tint" => "Tint",
            _ => key,
        };
        crate::controls::slider_row(
            ui,
            |ui| {
                ui.label(short);
                help(ui, CAMERA, key);
            },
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
        crate::controls::switch(ui, &mut d.is_clipping_visible, "Highlight clipping");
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

pub fn metres(value: f64, _: std::ops::RangeInclusive<usize>) -> String {
    format!("{:.2}", value * crate::scene::CM_PER_UNIT / 100.)
}
pub fn parse_metres(text: &str) -> Option<f64> {
    parse_cm(text.trim().trim_end_matches('m'))
        .filter(|n| n.is_finite())
        .map(|n| n * 100.)
}

#[test]
fn metre_fields_round_trip_physical_lengths() {
    for (text, units) in [
        ("1.90 m", 2.12),
        ("0.50 m", 50. / crate::scene::CM_PER_UNIT),
        ("2.35 m", 235. / crate::scene::CM_PER_UNIT),
    ] {
        assert!((parse_metres(text).unwrap() - units).abs() < 1e-6);
        assert_eq!(format!("{} m", metres(units, 0..=2)), text);
    }
}
