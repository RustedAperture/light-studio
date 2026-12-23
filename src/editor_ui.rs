use crate::{
    App,
    editor::{SceneIcon, scene_row},
    selection::Item,
};
use eframe::egui::{self, Key, Ui};
impl App {
    pub fn object_list(&mut self, ui: &mut Ui, is_builder: bool) {
        ui.horizontal(|ui| {
            if is_builder {
                ui.label(format!("{} selected", self.selection.len()));
            } else {
                ui.strong("Objects");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("+", |ui| self.add_object_menu(ui, None))
                    .response
                    .on_hover_text("Add object");
                if crate::controls::delete_selection(ui, !self.selection.is_empty()) {
                    self.remove_selected();
                }
            });
        });
        crate::controls::list_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            let mut click = None;
            let mut row = |ui: &mut Ui, item, icon, name: String, visible: &mut bool| {
                ui.horizontal(|ui| {
                    crate::controls::switch(ui, visible, "").on_hover_text("Show or hide object");
                    let b = scene_row(ui, icon, &name, self.selection.contains(&item), None);
                    if b.clicked() || b.secondary_clicked() {
                        click = Some((item, b));
                    }
                });
            };
            if self.s.is_figure_visible {
                for (i, f) in self.s.figures.iter_mut().enumerate() {
                    row(
                        ui,
                        Item::Figure(i),
                        SceneIcon::Figure,
                        format!("{} {}", f.model, i + 1),
                        &mut f.is_visible,
                    );
                }
            }
            let ed = &mut self.editors[self.s.is_study as usize];
            for (i, s) in ed.objects.items.iter_mut().enumerate() {
                row(
                    ui,
                    Item::Shape(i),
                    SceneIcon::Shape(s.kind),
                    format!("{:?} {}", s.kind, i + 1),
                    &mut s.is_visible,
                );
            }
            if !self.s.is_figure_visible && ed.shapes().is_empty() {
                ui.weak("No objects");
            }
            if let Some((item, b)) = click {
                self.choose(Some(item), b.clicked() && ui.input(|i| i.modifiers.command));
                self.windows.show_object();
                if b.secondary_clicked() {
                    self.builder
                        .edit_at(b.interact_pointer_pos().unwrap_or(b.rect.center()));
                }
            }
        });
    }
    pub fn end_edit(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.finish_edit();
        }
    }
    pub fn history_buttons(&mut self, ui: &mut egui::Ui) {
        let shortcut = !self.files.is_busy()
            && !self.nav.is_looking
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.modifiers.command && !i.pointer.primary_down());
        let redo = shortcut
            && ui.input(|i| i.key_pressed(Key::Y) || i.key_pressed(Key::Z) && i.modifiers.shift);
        let undo = shortcut && ui.input(|i| i.key_pressed(Key::Z) && !i.modifiers.shift);
        ui.horizontal(|ui| {
            let undo = ui
                .add_enabled(self.history.can_undo(), egui::Button::new("Undo"))
                .on_hover_text("Ctrl+Z")
                .clicked()
                || undo;
            let redo = ui
                .add_enabled(self.history.can_redo(), egui::Button::new("Redo"))
                .on_hover_text("Ctrl+Shift+Z or Ctrl+Y")
                .clicked()
                || redo;
            if undo || redo {
                self.step_edit(redo);
                ui.ctx().request_repaint();
            }
        });
    }

    pub fn selection_changed(&mut self) {
        self.windows.pane = None;
    }
    pub fn reset_project_ui(&mut self) {
        self.selection_changed();
        self.is_placing = true;
        self.builder = Default::default();
        self.tab = crate::Tab::Stage;
        self.lights = crate::light_ui::LightEditor::for_scene(&self.s.lighting);
        self.export_message.clear();
    }
}
