use crate::{App, GOLD, models::Models, project::Project, scene::Scene};
use eframe::egui::{self, Key, ViewportCommand};
use egui_file_dialog::{DialogMode, DialogState, FileDialog};
use std::path::{Path, PathBuf};

use crate::picture::{Picture, Sky};

#[derive(Clone, Copy)]
enum Import {
    Sky,
    Plane,
}

const EXT: &str = "lightstudy";

enum Action {
    New,
    Open(PathBuf),
    Close,
}

#[derive(Default)]
pub struct Files {
    path: Option<PathBuf>,
    saved: Option<Project>,
    dialog: Option<FileDialog>,
    import: Option<Import>,
    pending: Option<Action>,
    error: String,
    is_shortcut: bool,
}

fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXT))
}

impl Files {
    pub fn is_busy(&self) -> bool {
        self.dialog.is_some() || self.pending.is_some()
    }
    pub fn blocks_flight(&self) -> bool {
        self.is_busy() || self.is_shortcut
    }

    fn browse_image(&mut self, kind: Import) {
        let (title, extensions) = match kind {
            Import::Sky => ("HDR panorama", vec!["hdr", "exr"]),
            Import::Plane => ("Image", vec!["png", "jpeg", "jpg", "hdr", "exr"]),
        };
        let mut dialog = FileDialog::new()
            .as_modal(true)
            .default_size([640., 400.])
            .add_file_filter_extensions(title, extensions)
            .default_file_filter(title);
        dialog.pick_file();
        self.dialog = Some(dialog);
        self.import = Some(kind);
    }

    fn browse(&mut self, mode: DialogMode) {
        let mut dialog = FileDialog::new()
            .as_modal(true)
            .default_size([640., 400.])
            .min_size([400., 280.])
            .allow_file_overwrite(true)
            .add_file_filter_extensions("Light Studio", vec![EXT])
            .default_file_filter("Light Studio")
            .add_save_extension("Light Studio", EXT)
            .default_save_extension("Light Studio")
            .default_file_name(
                self.path
                    .as_deref()
                    .and_then(Path::file_stem)
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled"),
            );
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            dialog = dialog.initial_directory(dir.to_path_buf());
        }
        if mode == DialogMode::SaveFile {
            dialog.save_file();
        } else {
            dialog.pick_file();
        }
        self.dialog = Some(dialog);
    }
}

impl App {
    pub fn sky_controls(&mut self, ui: &mut egui::Ui) {
        let lighting = &mut self.s.lighting;
        let environment = &mut lighting.environment;
        ui.strong("Skybox");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut environment.sky, Sky::Studio, "Studio");
            ui.selectable_value(&mut environment.sky, Sky::Desert, "Desert");
            if environment.image.is_some() {
                ui.selectable_value(&mut environment.sky, Sky::Imported, "Imported");
            }
        });
        if environment.sky != Sky::Studio {
            crate::controls::slider(
                ui,
                egui::Slider::new(&mut lighting.sky_stops, -16.0..=16.)
                    .text("Exposure")
                    .clamping(egui::SliderClamping::Edits),
            );
            crate::controls::switch(ui, &mut lighting.is_sky_normalized, "Normalise brightness");
            crate::controls::switch(ui, &mut lighting.is_backdrop_hidden, "Hide backdrop");
            ui.label("Rotation");
            crate::controls::slider(
                ui,
                egui::Slider::new(&mut environment.rotation, -180.0..=180.).suffix("°"),
            );
            ui.horizontal(|ui| {
                ui.label("Backdrop scale");
                if ui.button("Reset").clicked() {
                    lighting.backdrop_scale = 1.;
                }
            });
            crate::controls::slider(
                ui,
                egui::Slider::new(&mut lighting.backdrop_scale, 0.25..=3.)
                    .logarithmic(true)
                    .fixed_decimals(2)
                    .suffix("×"),
            );
            ui.small("Lower for a smaller backdrop. Reflections and lighting stay fixed.");
        }
        if ui.button("Import HDR / EXR…").clicked() {
            self.files.browse_image(Import::Sky);
        }
        if let Some(image) = &environment.image {
            ui.add(egui::Label::new(&image.name).truncate());
            if ui.button("Remove panorama").clicked() {
                environment.image = None;
                if environment.sky == Sky::Imported {
                    environment.sky = Sky::Desert;
                }
            }
        }
    }
    pub fn plane_image_controls(&mut self, ui: &mut egui::Ui) {
        let Some(plane) = self.editors[self.s.is_study as usize].selected_plane() else {
            return;
        };
        ui.strong("Plane image");
        if ui.button("Import PNG / JPEG / HDR / EXR…").clicked() {
            self.files.browse_image(Import::Plane);
        }
        if let Some(image) = &plane.image {
            ui.add(egui::Label::new(&image.name).truncate());
            if ui.button("Remove image").clicked() {
                plane.image = None;
            }
        }
    }
    fn load_picture(&mut self, kind: Import, path: &Path) {
        let result = Picture::import(path, matches!(kind, Import::Sky)).and_then(|image| {
            match kind {
                Import::Sky => {
                    let e = &mut self.s.lighting.environment;
                    e.image = Some(image);
                    e.sky = Sky::Imported;
                    e.rotation = 0.;
                    self.s.lighting.backdrop_scale = 1.;
                    self.lights.select_sky();
                    self.tab = crate::Tab::Lighting;
                }
                Import::Plane => {
                    let bytes: usize = self
                        .editors
                        .iter()
                        .flat_map(|e| e.shapes())
                        .filter_map(|s| s.image.as_ref())
                        .map(Picture::bytes)
                        .sum();
                    let plane = self.editors[self.s.is_study as usize]
                        .selected_plane()
                        .ok_or("Select a plane first.")?;
                    if bytes - plane.image.as_ref().map_or(0, Picture::bytes) + image.bytes()
                        > crate::picture::PLANE_BUDGET
                    {
                        return Err(
                            "Plane images would exceed 32 MiB. Use a smaller image.".to_owned()
                        );
                    }
                    let height = 2. * plane.half_height();
                    let aspect = image.aspect();
                    let width = plane.size.x.min(5. * aspect);
                    plane.size.x = width.max(0.02);
                    plane.size.y = (width / aspect).clamp(0.02, 5.);
                    plane.resize_from_base(height);
                    plane.material.color = [1.; 3];
                    plane.image = Some(image);
                }
            }
            Ok(())
        });
        self.files.error = result.err().unwrap_or_default();
    }

    pub fn remember(&mut self, path: Option<PathBuf>) {
        self.files.path = path;
        self.files.saved = Some(Project::capture(self));
        self.files.error.clear();
    }

    fn is_modified(&self) -> bool {
        self.files
            .saved
            .as_ref()
            .is_some_and(|saved| *saved != Project::capture(self))
    }

    pub fn open_project(&mut self, path: PathBuf) -> Result<(), String> {
        if !is_project(&path) {
            return Err("Choose a .lightstudy file.".into());
        }
        Project::read(&path)?.apply(self)?;
        self.remember(Some(path));
        Ok(())
    }

    fn execute(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Open(path) => {
                if let Err(e) = self.open_project(path) {
                    self.files.error = format!("Open failed: {e}");
                }
            }
            Action::New => {
                let limit = self.r.model_limit;
                let models =
                    Models::build(None, limit).expect("Cannot load bundled drawing figures");
                self.s = Scene::new_studio();
                self.s
                    .figures
                    .push(crate::scene::Mannequin::new(&models.labels[0].0));
                self.selected = 0;
                self.selection = vec![crate::selection::Item::Figure(0)];
                self.history = Default::default();
                self.r.install(models);
                self.editors = Default::default();
                self.nav = Default::default();
                self.is_placing = true;
                self.builder = Default::default();
                self.tab = crate::Tab::Stage;
                self.lights = Default::default();
                self.export_message.clear();
                self.remember(None);
            }
            Action::Close => {
                self.files.saved = None;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        ctx.request_repaint();
    }

    fn request(&mut self, ctx: &egui::Context, action: Action) {
        if self.is_modified() {
            self.files.pending = Some(action);
        } else {
            self.execute(ctx, action);
        }
    }

    fn save(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        let Some(path) = path else {
            self.files.browse(DialogMode::SaveFile);
            return;
        };
        let is_bare_name = path.extension().is_none();
        let path = if is_bare_name {
            path.with_extension(EXT)
        } else {
            path
        };
        // The overwrite prompt only covered the exact name from the picker.
        let result = if is_bare_name && path.exists() {
            Err("That project already exists. Choose its full name to confirm replacement.".into())
        } else if is_project(&path) {
            Project::capture(self).write(&path)
        } else {
            Err("Use the .lightstudy extension.".into())
        };
        if let Err(e) = result {
            self.files.error = format!("Save failed: {e}");
            self.files.pending = None;
            return;
        }
        self.remember(Some(path));
        if let Some(action) = self.files.pending.take() {
            self.execute(ctx, action);
        }
    }

    pub fn project_controls(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let name = self
            .files
            .path
            .as_deref()
            .and_then(Path::file_name)
            .unwrap_or("Untitled".as_ref())
            .to_string_lossy();
        let suffix = if self.is_modified() {
            "  •  Unsaved"
        } else if self.files.path.is_some() {
            "  •  Saved"
        } else {
            ""
        };
        ui.add(egui::Label::new(format!("{name}{suffix}")).truncate())
            .on_hover_text(
                self.files
                    .path
                    .as_deref()
                    .unwrap_or(Path::new("New project"))
                    .display()
                    .to_string(),
            );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if ui.button("New").on_hover_text("Ctrl+N").clicked() {
                self.request(&ctx, Action::New);
            }
            if ui.button("Open").on_hover_text("Ctrl+O").clicked() {
                self.files.browse(DialogMode::PickFile);
            }
            if ui.button("Save").on_hover_text("Ctrl+S").clicked() {
                self.save(&ctx, self.files.path.clone());
            }
            if ui.button("Save as").on_hover_text("Ctrl+Shift+S").clicked() {
                self.files.browse(DialogMode::SaveFile);
            }
        });
        if self.s.is_study || !self.editors[1].shapes().is_empty() {
            let count = self.editors[(!self.s.is_study) as usize].shapes().len();
            if ui
                .button(format!("Switch to other object list ({count})"))
                .on_hover_text(
                    "Older projects stored two object lists. Switching keeps both lists intact.",
                )
                .clicked()
            {
                self.s.is_study = !self.s.is_study;
                self.choose(None, false);
                self.builder = Default::default();
                self.windows.pane = None;
            }
        }
        if !self.files.error.is_empty() {
            ui.colored_label(GOLD, &self.files.error);
        }
    }

    pub fn file_events(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.is_modified() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.files.is_busy() {
                self.files.pending = Some(Action::Close);
            }
        }
        if !ctx.input(|i| i.modifiers.command || i.key_down(Key::S)) {
            self.files.is_shortcut = false;
        }
        if ctx.input(|i| i.modifiers.command && (i.key_pressed(Key::Z) || i.key_pressed(Key::Y))) {
            self.files.is_shortcut = true;
        }
        if !self.files.is_busy() {
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                if is_project(&path) {
                    self.request(ctx, Action::Open(path));
                } else if self.tab != crate::Tab::Lighting
                    && self.editors[self.s.is_study as usize]
                        .selected_plane()
                        .is_some()
                {
                    self.load_picture(Import::Plane, &path);
                } else if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("hdr") || e.eq_ignore_ascii_case("exr"))
                {
                    self.load_picture(Import::Sky, &path);
                } else {
                    self.tab = crate::Tab::Lighting;
                    self.lights.load(&mut self.s.lighting, &path);
                }
            } else if !self.files.is_shortcut
                && !self.nav.is_looking
                && let Some(key) = ctx.input(|i| {
                    [Key::S, Key::O, Key::N]
                        .into_iter()
                        .find(|k| i.modifiers.command && i.key_pressed(*k))
                })
            {
                self.files.is_shortcut = true;
                match key {
                    Key::S if ctx.input(|i| i.modifiers.shift) => {
                        self.files.browse(DialogMode::SaveFile)
                    }
                    Key::S => self.save(ctx, self.files.path.clone()),
                    Key::O => self.files.browse(DialogMode::PickFile),
                    _ => self.request(ctx, Action::New),
                }
            }
        }
        if let Some(dialog) = &mut self.files.dialog {
            dialog.update(ctx);
            let mode = dialog.mode();
            if let Some(path) = dialog.take_picked() {
                self.files.dialog = None;
                if let Some(kind) = self.files.import.take() {
                    self.load_picture(kind, &path);
                } else if mode == DialogMode::SaveFile {
                    self.save(ctx, Some(path));
                } else {
                    self.request(ctx, Action::Open(path));
                }
            } else if matches!(dialog.state(), DialogState::Cancelled | DialogState::Closed) {
                self.files.dialog = None;
                self.files.import = None;
                self.files.pending = None;
            }
        } else if self.files.pending.is_some() {
            let mut discard = false;
            let mut save = false;
            let mut cancel = false;
            let modal = egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
                ui.heading("Save your changes?");
                ui.label("Discarding loses edits made since your last save.");
                ui.horizontal(|ui| {
                    save = ui.button("Save").clicked();
                    discard = ui.button("Discard").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if save {
                self.save(ctx, self.files.path.clone());
            } else if discard {
                let action = self.files.pending.take().unwrap();
                self.execute(ctx, action);
            } else if cancel || modal.should_close() {
                self.files.pending = None;
            }
        }
    }
}
