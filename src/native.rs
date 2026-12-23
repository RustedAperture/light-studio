extern crate gpui_kit as gpui;
extern crate wgpu30 as wgpu;

mod albedo;
mod alignment;
mod benchmark;
#[path = "camera_model.rs"]
mod camera;
mod display;
#[path = "objects.rs"]
mod editor;
mod emitters;
#[path = "native/files.rs"]
mod files;
mod focus;
mod history;
#[path = "native/input.rs"]
mod input;
#[path = "native/launch.rs"]
mod launch;
mod light_state;
mod lighting;
mod mask;
#[path = "surface.rs"]
mod material;
mod models;
mod optix;
mod picture;
#[cfg(target_os = "linux")]
#[path = "native/wayland.rs"]
mod platform;
#[cfg(windows)]
#[path = "native/windows.rs"]
mod platform;
mod poses;
#[path = "native/present.rs"]
mod present;
mod project;
mod ray_query;
mod renderer;
mod resolution;
mod rig;
mod room;
mod scene;
mod selection;
mod shapes;
mod transport_check;
#[path = "native/ui.rs"]
mod ui;
#[path = "native/worker.rs"]
mod worker;

use crate::{
    editor::Editor,
    lighting::Source,
    models::Models,
    project::Project,
    scene::{Figure, Mannequin, Scene},
    selection::Item,
};
use gpui::{
    Bounds, Context, Entity, FocusHandle, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions,
    component::{Theme, ThemeMode, slider::SliderState},
    prelude::*,
    px, rgb, size,
};
use input::Drag;
use std::{collections::HashMap, path::PathBuf};
use ui::Field;
use worker::{Progress, Worker};

use light_state as light_ui;
use light_state::{LightEditor, Selection as Inspect};
use ui::{Desk, Tab};

struct Assets {
    rigs: HashMap<Figure, rig::Rig>,
    static_meshes: models::StaticMeshes,
    models: Vec<(String, Figure)>,
    model_limit: usize,
    capacity: usize,
    pending: Option<Models>,
}
impl Assets {
    fn install(&mut self, models: Models) {
        self.capacity = models.capacity(self.model_limit);
        self.rigs = models.rigs.clone();
        self.static_meshes = models.static_meshes.clone();
        self.models = models.labels.clone();
        self.pending = Some(models);
    }
    fn rig_for(&mut self, name: &str) -> Option<&mut rig::Rig> {
        let (_, id) = self.models.iter().find(|(n, _)| n == name)?;
        self.rigs.get_mut(id)
    }
}

struct App {
    r: Assets,
    s: Scene,
    editors: [Editor; 2],
    nav: camera::Navigation,
    pane: Option<room::PaneId>,
    settings: worker::Settings,
    saved_bounces: u32,
    selected: usize,
    selection: Vec<Item>,
    lights: LightEditor,
    tab: Tab,
    history: history::History,
}
impl App {
    fn new() -> Result<Self, String> {
        Self::load(None)
    }
    fn load(path: Option<&std::path::Path>) -> Result<Self, String> {
        let model_limit = wgpu::Limits::default().max_storage_buffer_binding_size as usize;
        let r = Assets {
            model_limit,
            capacity: 0,
            models: vec![],
            rigs: HashMap::new(),
            static_meshes: Default::default(),
            pending: None,
        };
        let mut app = Self {
            r,
            s: Scene {
                figures: vec![Mannequin::new("BodyChan")],
                ..Scene::new_studio()
            },
            editors: Default::default(),
            nav: Default::default(),
            pane: None,
            settings: Default::default(),
            saved_bounces: Scene::default().depth.max(1),
            selected: 0,
            selection: vec![Item::Figure(0)],
            lights: Default::default(),
            tab: Tab::Scene,
            history: Default::default(),
        };
        if let Some(path) = path {
            Project::read(path)?.apply(&mut app)?;
        } else {
            app.r.install(Models::build(None, model_limit)?);
        }
        Ok(app)
    }
    fn selection_changed(&mut self) {
        self.pane = None;
        if !self.selection.is_empty() && self.tab != Tab::Materials && self.tab != Tab::Builder {
            self.tab = Tab::Scene;
        }
    }
    fn reset_project_ui(&mut self) {
        self.pane = None;
        self.lights = LightEditor::for_scene(&self.s.lighting);
        self.tab = Tab::Scene;
    }
    fn editor(&self) -> &Editor {
        &self.editors[self.s.is_study as usize]
    }
    fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editors[self.s.is_study as usize]
    }
    fn source(&mut self, which: Inspect) -> Option<&mut Source> {
        let l = &mut self.s.lighting;
        match which {
            Inspect::Sun => Some(&mut l.sun),
            Inspect::Sky => Some(&mut l.sky),
            Inspect::Lamp(i) => l.lamps.get_mut(i).map(|l| &mut l.source),
        }
    }
    fn follow_targets(&mut self) {
        self.s
            .lighting
            .follow_targets(&self.s.figures, self.editors.each_ref().map(Editor::shapes));
    }
    fn preview_frame(&mut self, size: [u32; 2], is_moving: bool, revision: u64) -> worker::Frame {
        let mut frame = self.frame(size, is_moving, revision);
        if self.nav.is_sharp_preview
            && let Some(lens) = &mut frame.scene.camera.lens
        {
            lens.is_enabled = false;
        }
        frame
    }
    fn frame(&mut self, size: [u32; 2], is_moving: bool, revision: u64) -> worker::Frame {
        self.follow_targets();
        let mut scene = self.s.visible_scene();
        if self.tab == Tab::Builder {
            scene.is_builder_view = true;
            scene.room.has_ceiling = false;
            scene.lighting.is_backdrop_hidden = true;
        }
        worker::Frame {
            scene,
            settings: self.settings,
            export: None,
            objects: self.editor().shapes().to_vec(),
            size,
            is_moving,
            revision,
        }
    }
}

enum Notice {
    Info(String),
    Error(String),
    Dismiss,
}

struct Studio {
    worker: Worker,
    layer: platform::Layer,
    app: App,
    focus: FocusHandle,
    desk: Desk,
    poses: poses::Library,
    drag: Option<Drag>,
    sliders: HashMap<Field, Entity<SliderState>>,
    revision: u64,
    size: [u32; 2],
    progress: Option<Progress>,
    mode: launch::Mode,
    export_samples: Option<u32>,
    export_size: resolution::Resolution,
    is_fps_visible: bool,
    is_moving: bool,
    path: Option<PathBuf>,
    saved: Project,
    notice: Option<Notice>,
    is_prompting: bool,
    file_job: Option<files::Job>,
    keys: std::collections::HashSet<String>,
    last_move: Option<std::time::Instant>,
    wheel_revision: u64,
    logical_size: [i32; 2],
}

impl Studio {
    fn new(
        launch: launch::Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Self> {
        let launch::Launch {
            mut app,
            preset,
            path,
            saved,
            desk,
            is_ray_required,
            mode,
            capture,
        } = launch;
        let layer = platform::Layer::attach(window)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = layer.surface(&instance)?;
        let (updates, rx) = async_channel::bounded(1);
        let mut capture = capture;
        if capture.is_some() {
            window.set_window_title(&platform::capture_title());
        }
        let worker = Worker::start(
            instance,
            surface,
            app.r.pending.take().unwrap(),
            app.settings,
            mode,
            is_ray_required,
            updates,
        )?;
        cx.spawn(async move |this, cx| {
            while let Ok(update) = rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        match update {
                            Ok(None) => cx.quit(),
                            Ok(Some(progress))
                                if progress.revision == s.revision || s.progress.is_none() =>
                            {
                                if progress.revision == s.revision
                                    && progress.samples >= s.app.s.samples
                                    && !s.is_moving
                                    && let Some(path) = capture.take()
                                {
                                    s.capture(path, cx);
                                }
                                if let Some(error) = &progress.filter_error {
                                    s.app.settings.denoiser = display::Denoiser::Spatial;
                                    s.submit(false);
                                    s.notice =
                                        Some(Notice::Error(format!("OptiX disabled: {error}")));
                                }
                                s.progress = Some(progress)
                            }
                            Ok(_) => return,
                            Err(error) if mode != launch::Mode::Editor || capture.is_some() => {
                                eprintln!("Vulkan job failed: {error:#}");
                                std::process::exit(1);
                            }
                            Err(error) => s.notice = Some(Notice::Error(format!("{error:#}"))),
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Kit can remove a focused control when switching workspaces or folding a layer.
        cx.on_focus_lost(window, |s, w, cx| {
            if !s.is_prompting {
                s.focus.focus(w, cx);
                w.defer(cx, |w, _| w.refresh());
            }
        })
        .detach();
        cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() {
                s.keys.clear();
                s.release(cx);
            }
        })
        .detach();
        let mut poses = poses::Library::load();
        if let Some(name) = preset {
            poses.selected = poses
                .entries
                .iter()
                .position(|(_, data)| matches!(data,poses::Data::Preset(id) if id==name));
        }
        Ok(Self {
            worker,
            layer,
            app,
            focus,
            desk,
            poses,
            drag: None,
            sliders: HashMap::new(),
            revision: 0,
            size: [0; 2],
            progress: None,
            mode,
            export_samples: None,
            export_size: Default::default(),
            is_fps_visible: false,
            is_moving: false,
            path,
            saved,
            notice: None,
            is_prompting: false,
            file_job: None,
            keys: Default::default(),
            last_move: None,
            wheel_revision: 0,
            logical_size: [0; 2],
        })
    }
    fn capture(&self, path: PathBuf, cx: &mut Context<Self>) {
        let revision = self.revision;
        cx.spawn(async move |this, cx| {
            // The parent surface commits the controls after the worker presents the final sample.
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let result = if this
                .read_with(cx, |s, _| s.revision == revision)
                .unwrap_or(false)
            {
                cx.background_spawn(async move { platform::capture(&path) })
                    .await
            } else {
                Err(anyhow::anyhow!("Viewport changed during capture"))
            };
            if let Err(error) = result {
                eprintln!("Capture failed: {error:#}");
                std::process::exit(1);
            }
            let _ = this.update(cx, |s, cx| {
                s.worker.close();
                cx.quit()
            });
        })
        .detach();
    }
    fn submit(&mut self, is_moving: bool) {
        if self.size.contains(&0) {
            return;
        }
        self.revision += 1;
        self.is_moving = is_moving;
        let frame = self.app.preview_frame(self.size, is_moving, self.revision);
        self.worker.submit(frame, self.app.r.pending.take());
    }
    fn edit(&mut self, cx: &mut Context<Self>, apply: impl FnOnce(&mut App)) {
        self.app.begin_edit();
        apply(&mut self.app);
        self.app.follow_targets();
        self.app.finish_edit();
        self.submit(false);
        cx.notify();
    }
}

fn main() -> anyhow::Result<()> {
    let mut launch = launch::Launch::load(std::env::args_os().skip(1))?;
    if !matches!(
        launch.mode,
        launch::Mode::Editor | launch::Mode::Benchmark | launch::Mode::Profile(_)
    ) {
        return worker::run_check(&mut launch);
    }
    #[cfg(target_os = "linux")]
    anyhow::ensure!(
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var_os("WAYLAND_SOCKET").is_some(),
        "The native viewport requires Wayland. Use light-studio-legacy on X11."
    );
    gpui::application()
        .with_assets(gpui::assets::AllAssets)
        .run(move |cx| {
            gpui::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            let theme = Theme::global_mut(cx);
            theme.tokens.button_primary = gpui::Hsla::from(rgb(0xffc374)).into();
            theme.tokens.button_primary_hover = gpui::Hsla::from(rgb(0xffd294)).into();
            theme.tokens.button_primary_active = gpui::Hsla::from(rgb(0xf0ad56)).into();
            theme.tokens.button_primary_foreground = gpui::Hsla::from(rgb(0x281b10)).into();
            theme.tokens.slider_bar = gpui::Hsla::from(rgb(0xffc374)).into();
            theme.tokens.slider_thumb = gpui::Hsla::from(rgb(0xffc374)).into();
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let bounds = Bounds::centered(None, size(px(1240.), px(760.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(if launch.mode == launch::Mode::Editor {
                        WindowBounds::Windowed(bounds)
                    } else {
                        WindowBounds::Fullscreen(bounds)
                    }),
                    window_min_size: Some(size(px(760.), px(520.))),
                    app_id: Some("light-studio-gpui".into()),
                    window_background: WindowBackgroundAppearance::Transparent,
                    ..Default::default()
                },
                move |w, cx| {
                    w.set_window_title("Light Studio");
                    let view = cx.new(|cx| {
                        Studio::new(launch, w, cx).expect("Cannot create the Vulkan viewport")
                    });
                    let weak = view.downgrade();
                    w.on_window_should_close(cx, move |w, cx| {
                        weak.update(cx, |s, cx| s.should_close(w, cx))
                            .unwrap_or(true)
                    });
                    cx.new(|cx| gpui::base::Root::new(view, w, cx).bg(gpui::transparent_black()))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}

fn mapped_range(buffer: &wgpu::Buffer) -> Result<wgpu::BufferView, Box<dyn std::error::Error>> {
    Ok(buffer.slice(..).get_mapped_range()?)
}
