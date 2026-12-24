use super::*;
use gpui::PathPromptOptions;
use gpui::component::{
    WindowExt,
    button::{Button, ButtonVariants},
};

pub enum Action {
    New,
    Open(PathBuf),
    Close,
}

pub enum Job {
    Loading,
    Saving {
        is_repeating: bool,
        after_save: Option<Action>,
    },
}

impl Studio {
    fn can_start_file_job(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_prompting {
            return false;
        }
        if self.file_job.is_some() {
            self.notice = Some(Notice::Error(
                "Wait for the current project operation to finish.".into(),
            ));
            cx.notify();
            return false;
        }
        true
    }
    fn defer_close(&mut self) -> bool {
        if let Some(Job::Saving { after_save, .. }) = &mut self.file_job {
            *after_save = Some(Action::Close);
            return true;
        }
        false
    }

    pub fn project(&self) -> Project {
        let mut project = Project::capture(&self.app);
        if let Some(camera) = self.desk.camera {
            project.scene.camera = camera;
        }
        project
    }
    pub fn should_close(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_prompting || self.defer_close() {
            return false;
        }
        if self.project() == self.saved {
            self.worker.close();
            return true;
        }
        self.request(Action::Close, w, cx);
        false
    }
    pub fn request(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(action, Action::Close) && self.defer_close() {
            return;
        }
        if !self.can_start_file_job(cx) {
            return;
        }
        if self.project() == self.saved {
            self.perform(action, w, cx);
            return;
        }
        self.is_prompting = true;
        #[derive(Clone, Copy)]
        enum Choice {
            Save,
            Discard,
            Cancel,
        }
        let (tx, rx) = async_channel::bounded(1);
        w.open_dialog(cx, move |dialog, _, _| {
            let button = |label: &'static str, choice: Choice| {
                let tx = tx.clone();
                Button::new(label)
                    .label(label)
                    .when(matches!(choice, Choice::Save), |b| b.primary())
                    .on_click(move |_, w, cx| {
                        let _ = tx.try_send(choice);
                        w.close_dialog(cx);
                    })
            };
            let cancel = tx.clone();
            dialog
                .title("Save changes?")
                .close_button(false)
                .overlay_closable(false)
                .child("Discarding removes your unsaved edits.")
                .footer(
                    gpui::div()
                        .flex()
                        .gap_2()
                        .justify_end()
                        .child(button("Cancel", Choice::Cancel))
                        .child(button("Discard", Choice::Discard))
                        .child(button("Save", Choice::Save)),
                )
                .on_close(move |_, _, _| {
                    let _ = cancel.try_send(Choice::Cancel);
                })
        });
        cx.spawn_in(w, async move |this, cx| {
            let choice = rx.recv().await.unwrap_or(Choice::Cancel);
            let _ = cx.update(|w, cx| {
                this.update(cx, |s, cx| {
                    s.is_prompting = false;
                    match choice {
                        Choice::Save => s.save_then(false, Some(action), w, cx),
                        Choice::Discard => s.perform(action, w, cx),
                        Choice::Cancel => s.focus.focus(w, cx),
                    }
                })
            });
        })
        .detach();
    }
    fn perform(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let path = match action {
            Action::Close => {
                self.worker.close();
                w.remove_window();
                return;
            }
            Action::New => None,
            Action::Open(path) => Some(path),
        };
        let before = self.project();
        self.file_job = Some(Job::Loading);
        self.notice = Some(Notice::Info(
            if path.is_some() {
                "Opening project…"
            } else {
                "Creating project…"
            }
            .into(),
        ));
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { App::load(path.as_deref()).map(|a| (a, path)) });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|w, cx| {
                this.update(cx, |s, cx| {
                    s.file_job = None;
                    match result {
                        Err(e) => s.notice = Some(Notice::Error(e)),
                        Ok(_)
                            if s.drag.is_some()
                                || s.desk.text.is_some()
                                || before != s.project() =>
                        {
                            s.notice = Some(Notice::Error(
                                "Current project changed. Kept your edits and cancelled loading."
                                    .into(),
                            ));
                        }
                        Ok((mut app, path)) => {
                            app.settings = s.app.settings;
                            app.saved_bounces = s.app.saved_bounces;
                            app.follow_targets();
                            s.app = app;
                            s.path = path;
                            s.desk = Desk::load();
                            s.poses.selected = None;
                            s.sliders.clear();
                            s.keys.clear();
                            s.notice = Some(Notice::Dismiss);
                            s.saved = s.project();
                            s.focus.focus(w, cx);
                            s.submit(false);
                        }
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    pub fn open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_start_file_job(cx) {
            return;
        }
        self.is_prompting = true;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Light Studio project".into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = paths.await;
            let _ = cx.update(|w, cx| {
                this.update(cx, |s, cx| {
                    s.is_prompting = false;
                    match result {
                        Ok(Ok(Some(mut paths))) => {
                            if let Some(path) = paths.pop() {
                                s.request(Action::Open(path), w, cx)
                            }
                        }
                        Ok(Err(e)) => {
                            s.notice = Some(Notice::Error(e.to_string()));
                            cx.notify()
                        }
                        _ => {}
                    }
                })
            });
        })
        .detach();
    }
    pub fn save(&mut self, is_copy: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.save_then(is_copy, None, w, cx);
    }
    fn save_then(
        &mut self,
        is_copy: bool,
        after_save: Option<Action>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !is_copy && let Some(Job::Saving { is_repeating, .. }) = &mut self.file_job {
            *is_repeating = true;
            return;
        }
        if !self.can_start_file_job(cx) {
            return;
        }
        if !is_copy && let Some(path) = self.path.clone() {
            self.write(path, after_save, w, cx);
            return;
        }
        self.is_prompting = true;
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let result = cx.prompt_for_new_path(&dir, Some("Studio.lightstudy"));
        cx.spawn_in(w, async move |this, cx| {
            let result = result.await;
            let _ = cx.update(|w, cx| {
                this.update(cx, |s, cx| {
                    s.is_prompting = false;
                    match result {
                        Ok(Ok(Some(path))) => s.write(path, after_save, w, cx),
                        Ok(Err(e)) => {
                            s.notice = Some(Notice::Error(e.to_string()));
                            cx.notify()
                        }
                        _ => {}
                    }
                })
            });
        })
        .detach();
    }
    fn write(
        &mut self,
        mut path: PathBuf,
        after_save: Option<Action>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if path.extension().is_none() {
            path.set_extension("lightstudy");
            if path.exists() {
                self.notice = Some(Notice::Error(
                    "File exists. Choose it explicitly in Save as.".into(),
                ));
                cx.notify();
                return;
            }
        }
        if path.extension().is_none_or(|e| e != "lightstudy") {
            self.notice = Some(Notice::Error("Use the .lightstudy extension.".into()));
            cx.notify();
            return;
        }
        let project = self.project();
        self.file_job = Some(Job::Saving {
            is_repeating: false,
            after_save,
        });
        self.notice = Some(Notice::Dismiss);
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { project.write(&path).map(|_| (project, path)) });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|w, cx| {
                this.update(cx, |s, cx| {
                    let Some(Job::Saving {
                        is_repeating,
                        after_save,
                    }) = s.file_job.take()
                    else {
                        return;
                    };
                    match result {
                        Err(e) => s.notice = Some(Notice::Error(e)),
                        Ok((project, path)) => {
                            // Edits made after the snapshot stay dirty until another save.
                            s.saved = project;
                            s.path = Some(path.clone());
                            let is_changed = s.project() != s.saved;
                            if is_repeating && is_changed {
                                s.write(path, after_save, w, cx);
                            } else {
                                s.notice = Some(Notice::Info(
                                    if is_changed {
                                        "Saved earlier edits. New changes remain unsaved."
                                    } else {
                                        "Saved"
                                    }
                                    .into(),
                                ));
                                if let Some(action) = after_save {
                                    s.request(action, w, cx);
                                }
                            }
                        }
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
}

#[derive(Clone, Copy)]
pub enum Import {
    Object,
    Plane,
    Sky,
    Stencil,
}

impl App {
    pub fn import_stencil(&mut self, path: &std::path::Path) -> Result<(), String> {
        Asset::load(Import::Stencil, path)?.apply(self)
    }
}
enum Asset {
    Object(String, Box<Models>),
    Plane(picture::Picture),
    Sky(picture::Picture),
    Stencil(lighting::Stencil),
}
impl Asset {
    fn load(kind: Import, path: &std::path::Path) -> Result<Self, String> {
        match kind {
            Import::Object => Err("Object import requires a project.".into()),
            Import::Sky => picture::Picture::import(path, true).map(Self::Sky),
            Import::Plane => picture::Picture::import(path, false).map(Self::Plane),
            Import::Stencil => lighting::Stencil::import(path).map(Self::Stencil),
        }
    }
    fn apply(self, app: &mut App) -> Result<(), String> {
        match self {
            Self::Object(name, models) => {
                app.r.install(*models);
                app.add_object(&name, None, None);
            }
            Self::Plane(img) => picture::set_plane_image(&mut app.editors, app.s.is_study, img)?,
            Self::Sky(img) => {
                let lights = &mut app.s.lighting;
                lights.environment.image = Some(img);
                lights.environment.sky = picture::Sky::Imported;
                lights.environment.rotation = 0.;
                lights.backdrop_scale = 1.;
                app.lights.select_sky();
            }
            Self::Stencil(image) => {
                let Inspect::Lamp(i) = app.lights.selected else {
                    return Err("Select a spotlight first.".into());
                };
                let lighting::Emitter::Spot { stencil, .. } = &mut app.s.lighting.lamps[i].emitter
                else {
                    return Err("Select a spotlight first.".into());
                };
                *stencil = Some(image);
            }
        }
        Ok(())
    }
}
impl Studio {
    pub fn drop_files(
        &mut self,
        files: &gpui::ExternalPaths,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_start_file_job(cx) {
            return;
        }
        let Some(path) = files.paths().first().cloned() else {
            return;
        };
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if ext == "lightstudy" {
            self.request(Action::Open(path), w, cx);
            return;
        }
        let kind = if matches!(ext.as_str(), "fbx" | "obj") {
            Import::Object
        } else if self.app.tab != Tab::Lights && self.app.editor_mut().selected_plane().is_some() {
            Import::Plane
        } else if matches!(ext.as_str(), "hdr" | "exr") {
            Import::Sky
        } else {
            Import::Stencil
        };
        self.load_asset(kind, path, cx);
    }
    pub fn import(&mut self, kind: Import, cx: &mut Context<Self>) {
        if !self.can_start_file_job(cx) {
            return;
        }
        self.is_prompting = true;
        let prompt = match kind {
            Import::Object => "Import OBJ or FBX",
            Import::Plane => "Import plane image",
            Import::Sky => "Import HDR or EXR panorama",
            Import::Stencil => "Import PNG stencil",
        };
        let result = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = result.await;
            let _ = this.update(cx, |s, cx| {
                s.is_prompting = false;
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            s.load_asset(kind, path, cx)
                        }
                    }
                    Ok(Err(e)) => s.notice = Some(Notice::Error(e.to_string())),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn load_asset(&mut self, kind: Import, path: PathBuf, cx: &mut Context<Self>) {
        let target = (
            self.app.selection.last().copied(),
            self.app.lights.selected,
            self.revision,
        );
        let project = matches!(kind, Import::Object).then(|| Project::capture(&self.app));
        let limit = self.app.r.model_limit;
        let task = cx.background_executor().spawn(async move {
            if let Some(project) = project {
                project
                    .with_object(&path, limit)
                    .map(|(name, models)| Asset::Object(name, Box::new(models)))
            } else {
                Asset::load(kind, &path)
            }
        });
        self.notice = Some(Notice::Info("Importing…".into()));
        self.is_prompting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |s, cx| {
                s.is_prompting = false;
                let current = (
                    s.app.selection.last().copied(),
                    s.app.lights.selected,
                    s.revision,
                );
                if target != current {
                    s.notice = Some(Notice::Error(
                        "Scene changed during import. Choose the file again.".into(),
                    ));
                    cx.notify();
                    return;
                }
                s.app.begin_edit();
                let result = result.and_then(|asset| asset.apply(&mut s.app));
                s.app.finish_edit();
                match result {
                    Ok(()) => {
                        s.notice = Some(Notice::Dismiss);
                        if matches!(kind, Import::Object) {
                            s.switch_tab(Tab::Scene, cx);
                            s.desk.is_posing = s
                                .app
                                .s
                                .figures
                                .last()
                                .is_some_and(|f| s.app.r.rig_for(&f.model).is_some());
                            s.desk.folds.insert("transform", false);
                        } else if !matches!(kind, Import::Plane) {
                            s.switch_tab(Tab::Lights, cx);
                        }
                        s.submit(false);
                    }
                    Err(e) => s.notice = Some(Notice::Error(e)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
#[test]
fn plane_import_preserves_base_and_can_be_undone() {
    let mut app = App::new().unwrap();
    app.editor_mut().add(shapes::Kind::Plane, None);
    app.choose(Some(Item::Shape(0)), false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    image::RgbImage::new(8, 4).save(&path).unwrap();
    let original = app.editor().shapes()[0].clone();
    app.begin_edit();
    Asset::load(Import::Plane, &path)
        .unwrap()
        .apply(&mut app)
        .unwrap();
    app.finish_edit();
    let shape = &app.editor().shapes()[0];
    assert_eq!(shape.size.x / shape.size.y, 2.);
    assert!(
        (shape.center.y - shape.half_height() - (original.center.y - original.half_height())).abs()
            < 1e-5
    );
    assert_eq!(shape.image.as_ref().unwrap().name, "test.png");
    app.undo();
    assert!(app.editor().shapes()[0] == original);
}

#[test]
#[ignore = "requires the external male.fbx sample in LIGHT_FBX"]
fn fbx_mannequin_round_trip() {
    let source = PathBuf::from(std::env::var_os("LIGHT_FBX").unwrap());
    let mut app = App::new().unwrap();
    app.s.figures.clear();
    app.selection.clear();
    let (name, models) = Project::capture(&app)
        .with_object(&source, app.r.model_limit)
        .unwrap();
    Asset::Object(name.clone(), Box::new(models))
        .apply(&mut app)
        .unwrap();
    let r = app.r.rig_for(&name).unwrap();
    let names = r.joint_names(true);
    assert_eq!(names.len(), 34);
    assert_eq!(r.joint_names(false).len(), 22);
    assert_eq!(r.segments().len(), 40);
    for (i, _) in &names {
        r.selected = *i;
        r.axis = 1;
        r.set_angle(10.);
        assert_eq!(r.pose().angle(*i).y, 10.);
        assert!(r.rotation_axes().iter().all(|v| v.is_normalized()));
        r.reset_joint(*i);
    }
    let joint = |suffix: &str| names.iter().find(|(_, n)| n.ends_with(suffix)).unwrap().0;
    let hand = joint("LeftHand");
    let elbow = joint("LeftForeArm");
    let finger = joint("LeftHandIndex1");
    let original = r.position(hand);
    assert!(original.y < r.position(elbow).y);
    assert!(original.x > 0. && original.x < 1.);
    r.selected = elbow;
    assert!(r.rotation_axes().iter().all(|v| v.is_normalized()));
    app.edit_pose(|r| {
        r.selected = elbow;
        r.axis = 0;
        r.set_angle(-60.);
        r.selected = finger;
        r.set_angle(32.);
    });
    let moved = app.r.rig_for(&name).unwrap().position(hand);
    assert!(moved.distance(original) > 0.1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("male.lightstudy");
    Project::capture(&app).write(&path).unwrap();
    Project::read(&path).unwrap().apply(&mut app).unwrap();
    let r = app.r.rig_for(&name).unwrap();
    assert!(r.position(hand).distance(moved) < 1e-5);
    assert_eq!(r.pose().angle(finger).x, 32.);
    use base64::{Engine, prelude::BASE64_STANDARD};
    assert!(
        BASE64_STANDARD
            .decode(r.snapshot().human.as_bytes())
            .unwrap()
            == std::fs::read(source).unwrap()
    );
}

#[test]
fn static_objects_keep_parts_transforms_and_materials_after_reopening() {
    let obj =
        "o panel\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\no back\nv 0 0 3\nv 1 0 3\nv 0 1 3\nf 4 5 6\n";
    let fbx = r#"; FBX 7.4.0 project file
Objects: {
    Geometry: 1, "Geometry::Panel", "Mesh" {
        Vertices: *9 { a: 0,0,0,1,0,0,0,1,0 }
        PolygonVertexIndex: *3 { a: 0,1,-3 }
    }
    Model: 2, "Model::Front", "Mesh" {}
    Model: 3, "Model::Back", "Mesh" {
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",0,0,3
        }
    }
}
Connections: {
    C: "OO",1,2
    C: "OO",1,3
    C: "OO",2,0
    C: "OO",3,0
}
"#;
    let mut app = App::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (file, source) in [("chair.OBJ", obj), ("table.fbx", fbx)] {
        let path = dir.path().join(file);
        std::fs::write(&path, source).unwrap();
        let (name, models) = Project::capture(&app)
            .with_object(&path, app.r.model_limit)
            .unwrap();
        Asset::Object(name, Box::new(models))
            .apply(&mut app)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        let f = app.s.figures.last_mut().unwrap();
        assert!((f.scale * scene::STANDING_METRES - 1.).abs() < 1e-5);
        f.pose_mut().angles[0].y = 35.;
        f.pose_mut().material.roughness = 0.55;
        f.scale = 0.75;
    }
    let path = dir.path().join("furniture.lightstudy");
    Project::capture(&app).write(&path).unwrap();
    let mut reopened = App::new().unwrap();
    Project::read(&path).unwrap().apply(&mut reopened).unwrap();
    assert_eq!(reopened.s.figures.len(), 3);
    for f in &reopened.s.figures[1..] {
        let (_, id) = reopened
            .r
            .models
            .iter()
            .find(|(n, _)| n == &f.model)
            .unwrap();
        let mesh = &reopened.r.static_meshes[id];
        assert_eq!(mesh[1][3], 2.);
        assert!((mesh[1][2] - mesh[0][2] - 3. * 2.12).abs() < 1e-4);
        assert_eq!(f.pose().angles[0].y, 35.);
        assert_eq!(f.pose().material.roughness, 0.55);
        assert_eq!(f.scale, 0.75);
    }
}
