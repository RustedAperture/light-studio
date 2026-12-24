use crate::{App, camera::Camera, editor::Editor, light_ui::LightEditor, scene::Scene};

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
        let lens = previous.camera.lens;
        previous.camera = next.scene.camera;
        previous.camera.lens = lens;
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
        let lens = self.scene.camera.lens;
        self.scene.camera = app.s.camera;
        self.scene.camera.lens = lens;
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
    undo: Vec<(Edit, bool)>,
    redo: Vec<(Edit, bool)>,
    before: Option<Edit>,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    #[cfg(any(feature = "legacy", test))]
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
            let is_lens_edit = before.scene.camera.lens != after.scene.camera.lens;
            self.undo.push((before, is_lens_edit));
            self.redo.clear();
        }
    }
    fn step(&mut self, current: Edit, is_redo: bool) -> Option<Edit> {
        let (from, to) = if is_redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let (mut state, is_lens_edit) = from.pop()?;
        if !is_lens_edit {
            state.scene.camera.lens = current.scene.camera.lens;
        }
        to.push((current, is_lens_edit));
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
    #[cfg(feature = "native")]
    pub fn cancel_edit(&mut self) {
        if let Some(before) = self.history.before.take() {
            before.apply(self);
        }
    }
    pub fn finish_edit(&mut self) {
        if self.history.before.is_some() {
            self.history.finish(&Edit::capture(self));
        }
    }
    #[cfg(any(feature = "legacy", test))]
    pub fn undo(&mut self) {
        self.step_edit(false);
    }
    pub fn step_edit(&mut self, is_redo: bool) {
        if let Some(state) = self.history.step(Edit::capture(self), is_redo) {
            state.apply(self);
        }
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
