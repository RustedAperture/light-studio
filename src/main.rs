extern crate wgpu29 as wgpu;
mod albedo;
mod alignment;
mod light_state;
mod benchmark;
mod builder;
mod camera;
mod camera_model;
mod controls;
mod display;
mod editor;
mod editor_ui;
mod emitters;
mod figures;
mod focus;
mod history;
mod inspector;
mod light_ui;
mod lighting;
mod mask;
mod material;
mod models;
mod objects;
mod optix;
mod picture;
mod pose_ui;
mod poses;
mod project;
mod project_ui;
mod ray_query;
mod renderer;
mod resolution;
mod rig;
mod room;
mod scene;
mod selection;
mod shapes;
mod surface;
mod transport_check;
mod viewport;
mod window;
mod workspace;
use eframe::egui::{self, Color32, vec2};
use renderer::Renderer;
use scene::{Mannequin, Scene};
const GOLD: Color32 = Color32::from_rgb(255, 191, 104);
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Stage,
    Lighting,
    Materials,
    Camera,
}

#[derive(Default)]
struct FrameRate {
    start: Option<(u64, f64)>,
    fps: Option<u32>,
}

impl FrameRate {
    fn update(&mut self, frame: u64, time: f64, is_complete: bool) {
        let (first, start) = *self.start.get_or_insert((frame, time));
        let elapsed = time - start;
        let is_first_reading = is_complete && self.fps.is_none() && elapsed > 0.;
        if (elapsed >= 0.25 || is_first_reading) && frame > first {
            self.fps = Some(((frame - first) as f64 / elapsed).round() as u32);
            self.start = Some((frame, time));
        }
        if is_complete {
            // Keep the last active reading without counting time spent idle.
            self.start = None;
        }
    }
}

#[test]
fn frame_rate_excludes_idle_time_and_extra_ui_passes() {
    let mut rate = FrameRate::default();
    rate.update(10, 1., false);
    rate.update(10, 1., false);
    rate.update(25, 1.25, false);
    assert_eq!(rate.fps, Some(60));
    rate.update(26, 1.27, true);
    rate.update(27, 10., true);
    assert_eq!(rate.fps, Some(60));
    rate.update(28, 20., false);
    rate.update(43, 20.5, true);
    assert_eq!(rate.fps, Some(30));
}

struct App {
    is_fps_visible: bool,
    transport: renderer::Reuse,
    saved_bounces: u32,
    frame_rate: FrameRate,
    selected: usize,
    history: history::History,
    is_placing: bool,
    poses: poses::Library,
    selection: Vec<selection::Item>,
    tab: Tab,
    windows: workspace::Windows,
    builder: builder::Builder,
    files: project_ui::Files,
    r: viewport::Viewport,
    s: Scene,
    nav: camera::Navigation,
    export_message: String,
    editors: [editor::Editor; 2],
    lights: light_ui::LightEditor,
    capture: Option<String>,
    bench: Option<benchmark::Benchmark>,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let is_benchmark = args.iter().any(|a| a == "--benchmark");
    let is_enhanced_check = args.iter().any(|a| a == "--enhanced-check");
    let is_trace = args.iter().any(|a| a == "--trace-check");
    #[cfg(not(feature = "optix-trace"))]
    if is_trace {
        return Err("Rebuild with --features optix-trace".into());
    }
    let is_optix_check = args.iter().any(|a| a == "--optix-check");
    let is_headless =
        args.iter().any(|a| a == "--headless") || is_optix_check || is_trace || is_enhanced_check;
    let is_transport = args.iter().any(|a| a == "--transport-check");
    let is_reuse_check = args.iter().any(|a| a == "--reuse-check");
    if is_headless
        && ((!is_benchmark && !is_optix_check && !is_trace && !is_enhanced_check) || is_reuse_check)
    {
        return Err("Use --headless with --benchmark and without --reuse-check.".into());
    }
    let profile = args
        .iter()
        .position(|a| a == "--profile-still")
        .map(|i| match args.get(i + 1).map(String::as_str) {
            Some("32") => Ok(32),
            Some("64") => Ok(64),
            _ => Err("Use --profile-still 32 or --profile-still 64."),
        })
        .transpose()?;
    if profile.is_some()
        && (is_headless || is_benchmark || !args.windows(2).any(|a| a[0] == "--project"))
    {
        return Err("Stationary profiling requires --project FILE without --benchmark.".into());
    }
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_fullscreen(is_benchmark || profile.is_some())
            .with_inner_size([1240., 760.])
            .with_min_inner_size([760., 520.]),
        ..Default::default()
    };
    let is_ray_query = is_trace || args.iter().any(|a| a == "--ray-query");
    let is_hardware_preferred = is_ray_query || !args.iter().any(|a| a == "--compute");
    viewport::configure(&mut options, is_ray_query, profile.is_some());
    let is_enhanced = args.iter().any(|a| a == "--restir-pt-enhanced");
    let is_pt = args.iter().any(|a| a == "--restir-pt");
    let is_unified = args.iter().any(|a| a == "--unified");
    let is_bdpt = args.iter().any(|a| a == "--restir-bdpt");
    let create_renderer = move |gpu: eframe::egui_wgpu::RenderState| -> Result<Renderer, String> {
        let mut r = Renderer::new(
            renderer::RenderState {
                device: gpu.device,
                queue: gpu.queue,
                adapter: gpu.adapter,
            },
            is_hardware_preferred,
        );
        if is_ray_query && !r.is_hardware_available() {
            return Err(
                "Vulkan ray queries unavailable. Start without --ray-query for compute.".into(),
            );
        }
        if is_unified {
            r.set_reuse(renderer::Reuse::Unified);
        } else if is_enhanced {
            r.set_reuse(renderer::Reuse::Enhanced);
        } else if is_pt {
            r.set_reuse(renderer::Reuse::Path);
        }
        if is_bdpt {
            r.set_reuse(renderer::Reuse::Bidirectional);
        }
        Ok(r)
    };
    if is_headless || (is_benchmark && is_transport && !is_reuse_check) {
        let config = &options.wgpu_options;
        let gpu = pollster::block_on(async {
            let instance = config.wgpu_setup.new_instance().await;
            eframe::egui_wgpu::RenderState::create(config, &instance, None, Default::default())
                .await
        })?;
        let mut renderer = create_renderer(gpu)?;
        #[cfg(feature = "optix-trace")]
        if is_trace {
            return renderer::trace::check(&mut renderer);
        }
        if is_enhanced_check {
            return transport_check::enhanced(&mut renderer, is_optix_check);
        }
        if is_optix_check {
            return optix::check(&mut renderer);
        }
        for pass in 1..=3 {
            println!("Render-only pass {pass}/3");
            benchmark::Benchmark::default().measure(&mut renderer);
        }
        return Ok(());
    }
    options.wgpu_options.desired_maximum_frame_latency = Some(1);
    Ok(eframe::run_native(
        "Light Studio",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx.global_style_mut(controls::theme);
            cc.egui_ctx.set_zoom_factor(1.18);
            let ui_gpu = cc.wgpu_render_state.clone().unwrap();
            let is_direct = is_benchmark || profile.is_some() || is_transport || is_reuse_check;
            let mut r = create_renderer(ui_gpu.clone())?;
            if is_reuse_check {
                transport_check::reuse(&mut r).map_err(|e| e.to_string())?;
                std::process::exit(0);
            }
            if is_transport {
                transport_check::run(&mut r).map_err(|e| e.to_string())?;
                std::process::exit(0);
            }
            let bench = is_benchmark.then(benchmark::Benchmark::default);
            let capture = args
                .windows(2)
                .find(|w| w[0] == "--capture")
                .map(|w| w[1].clone());
            let mut s = Scene::new_studio();
            let requested = args.windows(2).find(|w| w[0] == "--model").map(|w| &w[1]);
            let (model, id) = match requested {
                Some(name) => r
                    .models
                    .iter()
                    .find(|(label, _)| label.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("Unknown or unavailable model {name}."))?,
                None => &r.models[0],
            };
            let mut figure = Mannequin::new(model);
            let preset = pose_ui::PRESETS.iter().find(|(name, _)| {
                args.iter().any(|a| {
                    a.strip_prefix("--")
                        .is_some_and(|flag| flag.eq_ignore_ascii_case(name))
                })
            });
            if capture.is_some() && preset.is_none_or(|(name, _)| *name == "Wave") {
                s.is_study = true;
            }
            if args.iter().any(|a| a == "--direct") {
                s.depth = 0;
            }
            if let Some(&(name, apply)) = preset {
                if let Some(rig) = r.rigs.get_mut(id) {
                    apply(rig);
                    *figure.pose_mut() = rig.pose();
                    rig.editing = name == "Wave";
                } else if name != "T-pose" {
                    return Err(format!("{name} requires a mannequin").into());
                }
            }
            s.figures.push(figure);
            let mut app = App {
                is_fps_visible: false,
                transport: r.reuse(),
                saved_bounces: Scene::default().depth,
                frame_rate: Default::default(),
                selected: 0,
                history: Default::default(),
                is_placing: true,
                poses: poses::Library::load(),
                selection: vec![selection::Item::Figure(0)],
                tab: Tab::Stage,
                windows: Default::default(),
                builder: Default::default(),
                files: Default::default(),
                nav: Default::default(),
                export_message: String::new(),
                editors: [
                    editor::Editor::default(),
                    if s.is_study {
                        editor::Editor::study()
                    } else {
                        editor::Editor::default()
                    },
                ],
                r: viewport::Viewport::new(r, ui_gpu, is_direct, cc.egui_ctx.clone()),
                s,
                capture,
                bench,
                lights: Default::default(),
            };
            app.remember(None);
            if let Some(pair) = args.windows(2).find(|w| w[0] == "--project") {
                app.open_project(pair[1].clone().into())?;
            }
            if let Some(pair) = args.windows(2).find(|w| w[0] == "--mask") {
                app.tab = Tab::Lighting;
                app.lights.load(&mut app.s.lighting, pair[1].as_ref());
            }
            if let Some(arg) = args.windows(2).find(|a| a[0] == "--workspace") {
                match arg[1].as_str() {
                    "build" => app.builder.is_open = true,
                    "pose" => app.is_placing = false,
                    "project" => app.windows.is_project_open = true,
                    "camera" => app.tab = Tab::Camera,
                    "lighting" => app.tab = Tab::Lighting,
                    "materials" => app.tab = Tab::Materials,
                    _ => {}
                }
            }
            if let Some(threads) = profile {
                if app.s.samples != 128 || app.builder.is_open {
                    return Err(
                        "Open a 128-sample project in the camera viewport for profiling.".into(),
                    );
                }
                app.r.direct().profile_still(threads)?;
            }
            Ok(Box::new(app))
        }),
    )?)
}
impl App {
    fn adjustments(&mut self, ui: &mut egui::Ui, tab: Tab) {
        match tab {
            Tab::Camera => {
                let selection = self.orbit_selection();
                self.nav.controls(ui, &mut self.s.camera, selection);
                inspector::exposure(ui, &mut self.s.display);
                ui.separator();
                crate::controls::switch(ui, &mut self.s.is_greyscale, "Greyscale");
                crate::controls::switch(ui, &mut self.nav.is_clean, "Hide guides");
                inspector::inventory(ui, inspector::CAMERA);
                return;
            }
            Tab::Stage => self.stage(ui),
            Tab::Lighting => self.lights.controls(
                ui,
                &mut self.s,
                self.editors.each_ref().map(editor::Editor::shapes),
                &mut self.files,
            ),
            Tab::Materials => {
                let f = self
                    .s
                    .figures
                    .get_mut(self.selected)
                    .filter(|f| f.is_visible);
                self.editors[self.s.is_study as usize].materials(
                    ui,
                    &mut self.s.floor,
                    f.map(|f| &mut f.pose_mut().material),
                );
            }
        }

        if tab != Tab::Lighting
            && self.editors[self.s.is_study as usize]
                .selected_plane()
                .is_some()
        {
            self.plane_image_controls(ui);
        }
        if tab == Tab::Lighting {
            inspector::inventory(ui, inspector::LIGHT);
        }
    }
    fn project_window(&mut self, ui: &mut egui::Ui) {
        self.project_controls(ui);
        self.r.export_size.control(ui, "Export", "Viewport");

        ui.separator();
        let export_scene = self.s.visible_scene();
        if let Some(done) = self.r.export_progress() {
            if ui
                .button(format!("Cancel export · {done} samples"))
                .clicked()
            {
                self.r.cancel_export();
            }
        } else if ui
            .add_enabled(
                self.r.can_export(&export_scene),
                egui::Button::new("Export PNG"),
            )
            .on_disabled_hover_text(format!("Wait for {} samples", self.s.samples))
            .clicked()
        {
            self.r.request_export(&export_scene);
            self.export_message.clear();
        }
        if !self.export_message.is_empty() {
            ui.small(&self.export_message);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Rendering");
            crate::controls::switch(ui, &mut self.is_fps_visible, "Show FPS").on_hover_text(
                "Viewport FPS beside the samples. Keeps the last reading when rendering stops.",
            );
        });
        self.r.viewport_limit.control(ui, "Viewport", "Native");
        self.r.denoise_control(ui);
        ui.add_enabled(self.transport == renderer::Reuse::Off || self.s.depth == 0,
            egui::Checkbox::new(&mut self.r.is_adaptive, "Adaptive sampling"))
            .on_hover_text("Spend fewer rays on stable pixels after 32 samples. Exports use the full sample count.")
            .on_disabled_hover_text("Requires path reuse off.");
        let mut is_hardware = self.r.is_hardware_enabled();
        if ui
            .add_enabled(
                self.r.is_hardware_available(),
                egui::Checkbox::new(&mut is_hardware, "Hardware ray tracing"),
            )
            .on_hover_text(
                "Vulkan ray queries for figure meshes and dense scenes. Switch off to use compute.",
            )
            .changed()
        {
            self.r.set_hardware(is_hardware);
        }
        if !self.r.is_hardware_available() {
            ui.small("Vulkan ray queries unavailable. Using compute.");
        }
        path_controls(
            ui,
            &mut self.s.depth,
            &mut self.saved_bounces,
            &mut self.transport,
        );
        ui.label("Floor caustics area");
        let area_label = |size| {
            let mib = renderer::caustic_bytes(size) as f64 / 1_048_576.;
            let metres = size as f32 * scene::METRES_PER_UNIT;
            format!("{metres:.2} × {metres:.2} m   ·   {mib:.1} MiB")
        };
        egui::ComboBox::from_id_salt("caustic_size")
            .selected_text(area_label(self.s.caustic_size))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for size in scene::CAUSTIC_SIZES {
                    ui.selectable_value(&mut self.s.caustic_size, size, area_label(size));
                }
            });
        ui.small("Centred on the floor origin. Larger areas use more GPU memory.");
        ui.label("Samples");
        let mut power = self.s.samples.ilog2();
        if ui
            .add(
                egui::Slider::new(&mut power, 0..=scene::MAX_SAMPLE_POWER)
                    .custom_formatter(|v, _| (1u32 << v as u32).to_string())
                    .custom_parser(|s| {
                        s.parse::<u32>()
                            .ok()
                            .filter(|v| v.is_power_of_two())
                            .map(|v| v.ilog2() as f64)
                    }),
            )
            .changed()
        {
            self.s.samples = 1 << power;
        }
    }
    fn stage(&mut self, ui: &mut egui::Ui) {
        match self.selection.last() {
            Some(selection::Item::Figure(_)) => self.figure_controls(ui),
            Some(selection::Item::Shape(_)) => self.editors[self.s.is_study as usize].controls(ui),
            None => {
                ui.label("Select an object to edit.");
            }
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(bench) = &mut self.bench {
            bench.show(ui, &mut self.r);
            return;
        }
        self.begin_edit();
        if self.capture.is_none() {
            self.file_events(&ctx);
        }
        if let Some(path) = &self.capture
            && let Some(img) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            })
        {
            image::save_buffer(
                path,
                bytemuck::cast_slice(&img.pixels),
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(message) = self.r.poll_export() {
            self.export_message = message;
        }
        self.workspace(&ctx);
        if self.tab == Tab::Stage
            && !self.building()
            && !ctx.egui_wants_keyboard_input()
            && !self.files.is_busy()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
            && !self.selection.is_empty()
        {
            self.remove_selected();
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                let rect = ui.max_rect();
                if self.building() {
                    let mut builder = std::mem::take(&mut self.builder);
                    builder.show(ui, self);
                    self.builder = builder;
                    if self.capture.is_some() {
                        ctx.request_repaint();
                    }
                    if self.capture.is_some() && ctx.cumulative_frame_nr() > 12 {
                        ctx.send_viewport_cmd(
                            egui::ViewportCommand::Screenshot(Default::default()),
                        );
                        ctx.request_repaint();
                    }
                    return;
                }
                let h = rect.height().min(rect.width() / 1.49);
                let view =
                    egui::Rect::from_center_size(rect.center(), vec2(rect.width().min(2.4 * h), h));
                let view = self.s.camera.frame(view);
                let mut moving =
                    !self.files.blocks_flight() && self.nav.input(&ctx, view, &mut self.s.camera);
                let camera = self.s.camera;
                let image_slot = ui.painter().add(egui::Shape::Noop);
                let selection = self.orbit_selection();
                let surface = ui.interact(
                    view,
                    ui.id().with("viewport"),
                    egui::Sense::click_and_drag(),
                );
                let is_editable =
                    !self.files.is_busy() && !ctx.input(|i| i.pointer.secondary_down());
                let is_focusing = is_editable
                    && !camera.is_ortho
                    && camera.lens.is_some()
                    && surface.clicked()
                    && ui.input(|i| i.modifiers.shift);
                if is_focusing
                    && let Some(p) = surface.interact_pointer_pos()
                    && let Some(depth) = self.focus_at(view, p)
                    && let Some(l) = &mut self.s.camera.lens
                {
                    l.focus_m = depth;
                }
                let is_editable = is_editable && !is_focusing;
                if is_editable && self.tab != Tab::Materials && !self.nav.is_clean {
                    if self.tab == Tab::Stage
                        && surface.clicked()
                        && let Some(pos) = surface.interact_pointer_pos()
                    {
                        let hit = self.pick_object(view, pos);
                        self.choose(hit, ui.input(|i| i.modifiers.command));
                    }
                    let editor = &mut self.editors[self.s.is_study as usize];
                    if self.tab == Tab::Stage {
                        let old = editor.objects.selected;
                        moving |= editor.overlay(ui, view, camera, &surface);
                        if old != editor.objects.selected
                            && let Some(i) = editor.objects.selected
                        {
                            self.selection = vec![selection::Item::Shape(i)];
                        }
                    }
                    if let Some(f) = self.s.figures.get_mut(self.selected) {
                        let is_visible =
                            matches!(self.selection.last(), Some(selection::Item::Figure(_)))
                                && self.s.is_figure_visible
                                && f.is_visible
                                && self.tab == Tab::Stage;
                        let rig = self.r.rig_for(&f.model);
                        if is_visible && (self.is_placing || rig.is_none()) {
                            let anchor = rig.map_or(glam::Vec3::Y, |r| {
                                r.restore(f.pose());
                                r.position(0)
                            });
                            moving |= editor::move_figure(
                                ui,
                                view,
                                camera,
                                &mut f.position,
                                anchor * f.scale,
                            );
                        } else if self.tab == Tab::Stage {
                            if is_visible && let Some(rig) = rig {
                                rig.restore(f.pose());
                                rig.editing = true;
                                moving |=
                                    rig.overlay(ui, view, camera.relative_to(f.position, f.scale));
                                *f.pose_mut() = rig.pose();
                            }
                        }
                    }
                    moving |= self.lights.overlay(
                        ui,
                        view,
                        camera,
                        &mut self.s.lighting,
                        &mut self.tab,
                        &mut self.windows.pane,
                    );
                }
                if self.tab == Tab::Stage
                    && let Some(f) = self.s.figures.get_mut(self.selected)
                {
                    f.constrain_ground(self.r.rig_for(&f.model));
                }
                if is_editable && !self.files.blocks_flight() {
                    if !self.nav.is_clean {
                        self.nav.point_handle(ui, view, &mut self.s.camera);
                    }
                    if !moving {
                        moving = self.nav.orbit_drag(&mut self.s.camera, selection, &surface);
                    }
                }
                let size = view.size() * ctx.pixels_per_point();
                if is_editable
                    && matches!(self.tab, Tab::Materials | Tab::Lighting)
                    && surface.clicked()
                    && let Some(pos) = surface.interact_pointer_pos()
                {
                    let geometry = self
                        .s
                        .room
                        .geometry(self.editors[self.s.is_study as usize].shapes());
                    if let Some(id) = self.s.room.pick_pane(&geometry, camera.ray(view, pos)) {
                        self.windows.select_pane(id);
                    } else if self.tab == Tab::Materials {
                        self.windows.pane = None;
                        self.editors[self.s.is_study as usize]
                            .pick_material(&surface, view, camera);
                        if let Some(i) = self.editors[self.s.is_study as usize].objects.selected {
                            self.selection = vec![selection::Item::Shape(i)];
                        }
                    }
                }
                let stages = self.editors.each_ref().map(editor::Editor::shapes);
                self.s.lighting.follow_targets(&self.s.figures, stages);
                moving |= ctx.dragged_id().is_some()
                    && ctx.input(|i| i.pointer.primary_down())
                    && self.history.changes_render(&self.s, &self.editors);
                let geometry = self.s.room.geometry(stages[self.s.is_study as usize]);
                self.r
                    .set_reuse(if self.s.depth == 0 || camera.pupil_radius() > 0. {
                        renderer::Reuse::Off
                    } else {
                        self.transport
                    });
                let was_complete = self.r.samples == self.s.samples;
                let mut visible;
                let scene = if !self.nav.is_sharp_preview
                    && self.s.is_figure_visible
                    && self.s.figures.iter().all(|f| f.is_visible)
                {
                    &self.s
                } else {
                    visible = self.s.visible_scene();
                    if self.nav.is_sharp_preview
                        && let Some(l) = &mut visible.camera.lens
                    {
                        l.is_enabled = false;
                    }
                    &visible
                };
                let id = self.r.render(scene, &geometry, size, moving);
                if !was_complete && self.r.samples == self.s.samples {
                    ctx.request_repaint();
                }
                let p = ui.painter();
                if let Some(id) = id {
                    p.set(
                        image_slot,
                        egui::Shape::image(
                            id,
                            view,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                            Color32::WHITE,
                        ),
                    );
                }
                self.frame_rate.update(
                    self.r.frames,
                    ctx.input(|i| i.time),
                    !moving && self.r.samples == self.s.samples,
                );
                if !self.nav.is_clean {
                    let mut label = if moving {
                        "Preview".into()
                    } else {
                        let unit = if self.r.is_adaptive
                            && (self.transport == renderer::Reuse::Off || self.s.depth == 0)
                        {
                            "passes"
                        } else {
                            "samples"
                        };
                        format!("{} / {} {unit}", self.r.samples, self.s.samples)
                    };
                    if self.is_fps_visible {
                        let fps = self
                            .frame_rate
                            .fps
                            .map_or_else(|| "–".into(), |v| v.to_string());
                        label.push_str(&format!("    ·    {fps} FPS"));
                    }
                    let layout =
                        |s| p.layout_no_wrap(s, egui::FontId::proportional(13.), Color32::WHITE);
                    let mut text = layout(format!(
                        "Hold right-click to look · WASD to fly  /  {label}"
                    ));
                    if text.size().x + 76. > view.width() {
                        text = layout(label);
                    }
                    let foot = view.left_bottom() + vec2(52., -text.size().y - 18.);
                    p.rect_filled(
                        egui::Rect::from_min_size(foot, text.size() + vec2(12., 6.)),
                        6.,
                        Color32::from_black_alpha(175),
                    );
                    p.galley(foot + vec2(6., 3.), text, Color32::WHITE);
                }
                if moving || (self.r.is_direct() && self.r.samples < self.s.samples) {
                    ctx.request_repaint();
                } else if self.capture.is_some() && self.r.samples == self.s.samples {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                    ctx.request_repaint();
                }
            });
        self.end_edit(&ctx);
    }
}

fn path_controls(
    ui: &mut egui::Ui,
    depth: &mut u32,
    saved: &mut u32,
    method: &mut renderer::Reuse,
) {
    use renderer::Reuse;
    let mut enabled = *depth > 0;
    ui.horizontal(|ui| {
        if controls::switch(ui, &mut enabled, "Path tracing").changed() {
            if enabled {
                *depth = *saved;
            } else {
                *saved = *depth;
                *depth = 0;
            }
        }
        inspector::popup(
            ui,
            "Path tracing",
            "Switch off for direct light, reflections and glass. Switch on to restore diffuse bounces. ReSTIR PT reuses nearby paths. Enhanced reconnects diffuse paths unless the scene has picture planes. ReSTIR BDPT also traces light through glass onto visible surfaces.",
        );
    });
    if !enabled {
        ui.small("Direct light, reflections and glass");
        return;
    }
    let methods = [
        (Reuse::Off, "Standard"),
        (Reuse::Path, "ReSTIR PT"),
        (Reuse::Bidirectional, "ReSTIR BDPT"),
        (Reuse::Enhanced, "ReSTIR PT Enhanced"),
        (Reuse::Unified, "Unified"),
    ];
    egui::ComboBox::from_id_salt("transport")
        .selected_text(
            methods
                .iter()
                .find(|(m, _)| m == method)
                .expect("Editor method")
                .1,
        )
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (mode, name) in methods {
                ui.selectable_value(method, mode, name);
            }
        });
    if *method != Reuse::Off {
        ui.small(match method {
            Reuse::Enhanced => "Experimental · Reconnects diffuse paths",
            Reuse::Unified => "Fresh paths and glass caustics",
            Reuse::Path => "Experimental · Reuses nearby paths",
            _ => "Experimental · Traces glass caustics",
        })
        .on_hover_text("Uses more GPU memory and may take longer to render.");
    }
    ui.label("Diffuse bounces");
    controls::slider(ui, egui::Slider::new(depth, 1..=8));
}

#[test]
fn path_tracing_switch_restores_bounces_and_reuse() {
    use egui::{Context, Event, PointerButton, RawInput};
    let ctx = Context::default();
    ctx.global_style_mut(controls::theme);
    let mut depth = 5;
    let mut saved = 2;
    let mut method = renderer::Reuse::Bidirectional;
    let mut frame = |events| {
        let mut pos = egui::Pos2::ZERO;
        let _ = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                pos = ui.cursor().min + egui::vec2(10., 10.);
                path_controls(ui, &mut depth, &mut saved, &mut method);
            },
        );
        assert!(method == renderer::Reuse::Bidirectional);
        (pos, depth)
    };
    let (pos, _) = frame(vec![]);
    for expected in [0, 5] {
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), click(true)]);
        assert_eq!(frame(vec![click(false)]).1, expected);
    }
}

// wgpu 29 returns the view directly. The native binary uses the fallible wgpu 30 API.
fn mapped_range(buffer: &wgpu::Buffer) -> Result<wgpu::BufferView, Box<dyn std::error::Error>> {
    Ok(buffer.slice(..).get_mapped_range())
}
