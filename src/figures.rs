use crate::{App, editor};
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
        let f = &mut self.s.figures[self.selected];
        ui.horizontal(|ui| {
            ui.label("Model");
            egui::ComboBox::from_id_salt("model")
                .selected_text(&f.model)
                .show_ui(ui, |ui| {
                    for (name, _) in &self.r.models {
                        if ui.selectable_label(&f.model == name, name).clicked() {
                            f.select(name);
                        }
                    }
                });
        });
        let mut scale = f.scale;
        ui.horizontal(|ui| {
            let mut height = crate::scene::STANDING_METRES * scale;
            ui.label("Height");
            if ui
                .add(
                    egui::DragValue::new(&mut height)
                        .speed(0.01)
                        .range(0.19..=5.7)
                        .suffix(" m")
                        .fixed_decimals(2),
                )
                .changed()
            {
                scale = height / crate::scene::STANDING_METRES;
            }
        });
        f.resize(scale, self.r.rig_for(&f.model));

        let rig = self.r.rig_for(&f.model);
        if rig.is_some() {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                for (value, name) in [(true, "Move"), (false, "Pose")] {
                    if ui
                        .add_sized(
                            [w, 26.],
                            egui::Button::selectable(self.is_placing == value, name),
                        )
                        .clicked()
                    {
                        self.is_placing = value;
                    }
                }
            });
        }
        if self.is_placing || rig.is_none() {
            let bottom = rig.map_or(0., |rig| rig.posed_records(f.pose())[0][1]) * f.scale;
            crate::controls::switch(ui, &mut f.is_ground_ignored, "Ignore ground collision");
            editor::figure_controls(ui, &mut f.position, bottom);
        } else if let Some(rig) = rig {
            rig.restore(f.pose());
            self.poses.controls(ui, rig);
            rig.controls(ui);
            *f.pose_mut() = rig.pose();
        }
    }
}
