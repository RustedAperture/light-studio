use crate::{App, camera::Camera, editor::Editor, light_ui::LightEditor, scene::Scene};
use eframe::egui::{self, Key};

struct Edit {
    scene: Scene,
    editors: [Editor; 2],
    selected: usize,
    selection: Vec<crate::selection::Item>,
    lights: LightEditor,
    views: Vec<(String, Camera)>,
}

impl Edit {
    fn capture(app: &App) -> Self {
        Self {
            scene: app.s.clone(),
            editors: app.editors.clone(),
            selected: app.selected,
            selection: app.selection.clone(),
            lights: app.lights.clone(),
            views: app.nav.views.clone(),
        }
    }
    fn is_changed(&self, next: &Self) -> bool {
        let mut previous = self.scene.clone();
        previous.camera = next.scene.camera;
        previous.is_greyscale = next.scene.is_greyscale;
        previous.is_study = next.scene.is_study;
        previous != next.scene
            || self.views != next.views
            || self
                .editors
                .iter()
                .zip(&next.editors)
                .any(|(a, b)| a.shapes() != b.shapes())
    }
    fn apply(mut self, app: &mut App) {
        self.scene.camera = app.s.camera;
        self.scene.is_greyscale = app.s.is_greyscale;
        app.s = self.scene;
        app.editors = self.editors;
        app.selected = self.selected;
        app.selection = self.selection;
        app.lights = self.lights;
        app.nav.views = self.views;
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    before: Option<Edit>,
}

impl History {
    pub fn changes_render(&self, scene: &Scene, editors: &[Editor; 2]) -> bool {
        let Some(before) = &self.before else {
            return false;
        };
        let stage = scene.is_study as usize;
        !before.scene.same_render(scene)
            || !crate::shapes::same_geometry(
                before.editors[stage].shapes(),
                editors[stage].shapes(),
            )
    }

    fn finish(&mut self, after: &Edit) {
        if let Some(before) = self.before.take()
            && before.is_changed(after)
        {
            if self.undo.len() == 100 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
    fn step(&mut self, current: Edit, is_redo: bool) -> Option<Edit> {
        let (from, to) = if is_redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let state = from.pop()?;
        to.push(current);
        self.before = None;
        Some(state)
    }
}
impl App {
    pub fn begin_edit(&mut self) {
        if self.history.before.is_none() {
            self.history.before = Some(Edit::capture(self));
        }
    }
    pub fn end_edit(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.primary_down()) {
            let after = Edit::capture(self);
            self.history.finish(&after);
        }
    }
    pub fn undo(&mut self) {
        if let Some(state) = self.history.step(Edit::capture(self), false) {
            state.apply(self);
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
                .add_enabled(!self.history.undo.is_empty(), egui::Button::new("Undo"))
                .on_hover_text("Ctrl+Z")
                .clicked()
                || undo;
            let redo = ui
                .add_enabled(!self.history.redo.is_empty(), egui::Button::new("Redo"))
                .on_hover_text("Ctrl+Shift+Z or Ctrl+Y")
                .clicked()
                || redo;
            if (undo || redo)
                && let Some(state) = self.history.step(Edit::capture(self), redo)
            {
                state.apply(self);
                ui.ctx().request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scene::Mannequin,
        shapes::{Kind, Shape},
    };
    fn edit() -> Edit {
        Edit {
            scene: Scene {
                figures: vec![Mannequin::new("BodyKun")],
                ..Default::default()
            },
            editors: Default::default(),
            selected: 0,
            selection: vec![],
            lights: Default::default(),
            views: vec![],
        }
    }
    #[test]
    fn preview_requires_a_change_to_rendered_content() {
        let h = History {
            before: Some(edit()),
            ..Default::default()
        };
        let mut after = edit();
        assert!(!h.changes_render(&after.scene, &after.editors));
        after.scene.display.stops = 1.;
        after.scene.is_greyscale = true;
        assert!(!h.changes_render(&after.scene, &after.editors));
        after.scene.lighting.lamps[0].position.x += 1.;
        assert!(h.changes_render(&after.scene, &after.editors));

        let mut after = edit();
        let stage = after.scene.is_study as usize;
        after.editors[stage] = Editor::from_shapes(vec![Shape::new(Kind::Sphere, 0)]);
        assert!(h.changes_render(&after.scene, &after.editors));
    }

    #[test]
    fn exposure_and_gel_undo_together_without_camera_movement() {
        let mut h = History {
            before: Some(edit()),
            ..Default::default()
        };
        let mut after = edit();
        after.scene.display.stops = 1.;
        after.scene.lighting.lamps[0].source.gel = Some([0.3, 1., 0.9]);
        h.finish(&after);
        let before = h.step(after, false).unwrap();
        assert_eq!(before.scene.display.stops, 0.);
        let restored = h.step(before, true).unwrap();
        assert_eq!(restored.scene.display.stops, 1.);
        assert_eq!(
            restored.scene.lighting.lamps[0].source.gel,
            Some([0.3, 1., 0.9])
        );
    }

    #[test]
    fn one_step_per_drag_across_tools_excludes_camera_and_branches() {
        let mut h = History {
            before: Some(edit()),
            ..Default::default()
        };
        let mut after = edit();
        for x in [1., 2., 3.] {
            after.scene.lighting.lamps[0].position.x = x;
        }
        h.finish(&after);
        assert_eq!(h.undo.len(), 1);
        h.before = Some(after);
        let mut posed = edit();
        posed.scene.lighting.lamps[0].position.x = 3.;
        posed.scene.figures[0].pose_mut().angles[2].x = 12.;
        h.finish(&posed);
        let prev = h.step(posed, false).unwrap();
        assert_eq!(prev.scene.lighting.lamps[0].position.x, 3.);
        assert_eq!(prev.scene.figures[0].pose().angles[2].x, 0.);
        let next = h.step(prev, true).unwrap();
        assert_eq!(next.scene.figures[0].pose().angles[2].x, 12.);
        h.before = h.step(next, false);
        let mut branch = edit();
        branch.editors[1] = Editor::from_shapes(vec![Shape::new(Kind::Sphere, 0)]);
        h.finish(&branch);
        assert!(h.redo.is_empty());
        let mut camera = edit();
        camera.scene.camera = camera.scene.camera.relative_to(glam::Vec3::X, 1.);
        assert!(!edit().is_changed(&camera));
    }
}
