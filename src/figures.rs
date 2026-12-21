use crate::{App, editor, scene::Mannequin};
use eframe::egui::{self, Ui};

impl App {
    pub fn select_figure(&mut self, ui: &mut Ui) {
        if self.s.figures.len() < 2 {
            return;
        }
        let label = |i: usize| format!("{} · {}", i + 1, self.s.figures[i].model);
        egui::ComboBox::from_id_salt("figure")
            .width(203.)
            .selected_text(label(self.selected))
            .show_ui(ui, |ui| {
                for i in 0..self.s.figures.len() {
                    ui.selectable_value(&mut self.selected, i, label(i));
                }
            });
    }

    pub fn figure_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.s.is_figure_visible, "Mannequins");
            if ui
                .add_enabled(
                    self.s.figures.len() < self.r.capacity,
                    egui::Button::new("+ Add"),
                )
                .on_disabled_hover_text("Mannequin limit reached")
                .clicked()
            {
                let current = &self.s.figures[self.selected];
                let mut f = Mannequin::new(&current.model);
                f.position = current.position;
                f.scale = current.scale;
                let step = 1.05 * f.scale;
                f.position.z += 0.35 * f.scale;
                for i in 1..=self.s.figures.len() {
                    f.position.x = current.position.x
                        + step * i.div_ceil(2) as f32 * if i % 2 == 1 { 1. } else { -1. };
                    if self
                        .s
                        .figures
                        .iter()
                        .all(|other| (other.position.x - f.position.x).abs() > 0.1)
                    {
                        break;
                    }
                }
                self.selected = self.s.figures.len();
                self.s.figures.push(f);
                self.s.is_figure_visible = true;
                self.is_placing = true;
            }
        });
        if !self.s.is_figure_visible {
            return;
        }
        self.select_figure(ui);
        if self.s.figures.len() > 1 {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.s.figures[self.selected].is_visible, "Visible");
                if ui.button("Remove").clicked() {
                    self.s
                        .lighting
                        .target_removed(crate::lighting::AimTarget::Mannequin(self.selected));
                    self.s.figures.remove(self.selected);
                    self.selected = self.selected.min(self.s.figures.len() - 1);
                    if self.s.figures.len() == 1 {
                        self.s.figures[0].is_visible = true;
                    }
                }
            });
        }
        let f = &mut self.s.figures[self.selected];
        if !f.is_visible {
            return;
        }
        for pair in self.r.models.chunks(2) {
            ui.horizontal(|ui| {
                for (name, _) in pair {
                    if ui.selectable_label(&f.model == name, name).clicked() {
                        f.select(name);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Scale");
            ui.spacing_mut().slider_width = 96.;
            ui.add(
                egui::Slider::new(&mut f.scale, 0.1..=3.)
                    .fixed_decimals(2)
                    .clamping(egui::SliderClamping::Edits)
                    .suffix("×"),
            );
        });
        ui.horizontal(|ui| {
            let mut height = 2.12 * f.scale;
            ui.label("Standing height");
            if ui
                .add(
                    egui::DragValue::new(&mut height)
                        .speed(0.01)
                        .range(0.212..=6.36)
                        .fixed_decimals(2),
                )
                .changed()
            {
                f.scale = (height / 2.12).clamp(0.1, 3.);
            }
        });
        ui.checkbox(&mut self.is_placing, "Move mannequin");
        let rig = self.r.rig_for(&f.model);
        if self.is_placing {
            let bottom = rig.map_or(0., |rig| rig.posed_records(f.pose())[0][1]) * f.scale;
            ui.checkbox(&mut f.is_ground_ignored, "Ignore ground collision");
            editor::figure_controls(ui, &mut f.position, bottom);
            if !f.is_ground_ignored {
                f.position.y = f.position.y.max(-bottom);
            }
        } else if let Some(rig) = rig {
            rig.restore(f.pose());
            rig.controls(ui);
            *f.pose_mut() = rig.pose();
        } else {
            ui.small("Static · local CGTrader OBJ");
        }
    }
}
