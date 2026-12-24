use crate::{
    models::Models,
    renderer::{Renderer, Reuse},
    rig::Rig,
    scene::{Figure, Scene},
    shapes::Shape,
};
use eframe::{egui, egui_wgpu::RenderState, wgpu::*};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    thread,
};

pub fn configure(
    options: &mut eframe::NativeOptions,
    is_vulkan_required: bool,
    is_profiling: bool,
) {
    use eframe::egui_wgpu::WgpuSetup;
    let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup else {
        return;
    };
    if is_vulkan_required || is_profiling {
        setup.instance_descriptor.backends = Backends::VULKAN;
    }
    let default = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut desc = default(adapter);
        if is_profiling {
            desc.required_features |= adapter.features() & Features::TIMESTAMP_QUERY;
        }
        if adapter
            .features()
            .contains(Features::EXPERIMENTAL_RAY_QUERY)
        {
            desc.required_features |= Features::EXPERIMENTAL_RAY_QUERY;
            // Hardware traversal binds the mesh index buffer alongside the walk queue.
            if adapter.limits().max_storage_buffers_per_shader_stage >= 9 {
                desc.required_limits.max_storage_buffers_per_shader_stage = desc
                    .required_limits
                    .max_storage_buffers_per_shader_stage
                    .max(9);
            }
            desc.required_limits = desc
                .required_limits
                .using_acceleration_structure_values(adapter.limits());
            // wgpu features are fixed at device creation. Only the hardware
            // renderer builds acceleration structures from validated meshes.
            desc.experimental_features = unsafe { ExperimentalFeatures::enabled() };
        }
        desc
    });
}

use crate::resolution::Resolution;
impl Resolution {
    pub fn control(&mut self, ui: &mut egui::Ui, label: &str, automatic: &str) {
        let choices = [
            (Self::Automatic, automatic),
            (Self::Hd, "720p"),
            (Self::FullHd, "1080p"),
            (Self::Qhd, "1440p"),
            (Self::Uhd, "4K"),
        ];
        ui.horizontal(|ui| {
            ui.label(label);
            egui::ComboBox::from_id_salt(label)
                .selected_text(choices[*self as usize].1)
                .show_ui(ui, |ui| {
                    for (value, name) in choices {
                        ui.selectable_value(self, value, name);
                    }
                });
        });
    }


}

#[derive(Clone, Copy, PartialEq)]
struct View {
    size: [u32; 2],
    is_moving: bool,
    is_adaptive: bool,
    is_hardware: bool,
    reuse: Reuse,
}

#[derive(Clone)]
struct Request {
    scene: Scene,
    shapes: Vec<Shape>,
    view: View,
}

#[derive(Debug, PartialEq)]
enum Match {
    Current,
    Preview,
    Obsolete,
}

impl Request {
    fn classify(&self, view: View, scene: &Scene, shapes: &[Shape]) -> Match {
        if self.view != view {
            return Match::Obsolete;
        }
        if self.scene.same_render(scene) && crate::shapes::same_geometry(&self.shapes, shapes) {
            return Match::Current;
        }
        // A continuous drag can outpace every render. Display the latest preview
        // in that drag without crediting its samples to the current scene.
        if view.is_moving {
            Match::Preview
        } else {
            Match::Obsolete
        }
    }
}

use crate::display::Denoiser;

enum Job {
    Filter(Buffer, [u32; 2]),
    Render(Arc<Request>, Option<Models>, Option<Buffer>),
    Export(Arc<Request>, [u32; 2], mpsc::Sender<String>),
}
enum Image {
    Sample([u32; 2], Buffer, TextureView, u32),
    Filtered(Result<Buffer, String>),
}

struct Worker {
    sender: Option<mpsc::SyncSender<Job>>,
    receiver: mpsc::Receiver<Image>,
    thread: Option<thread::JoinHandle<()>>,
    is_export_cancelled: Arc<AtomicBool>,
    exported_samples: Arc<AtomicU32>,
}

impl Worker {
    fn new(mut renderer: Renderer, ctx: egui::Context) -> Self {
        let (sender, jobs) = mpsc::sync_channel(1);
        let (results, receiver) = mpsc::sync_channel(1);
        let is_export_cancelled = Arc::new(AtomicBool::new(false));
        let stop = is_export_cancelled.clone();
        let exported_samples = Arc::new(AtomicU32::new(0));
        let progress = exported_samples.clone();
        let thread = thread::spawn(move || {
            const MAX_BANDS: u32 = 16;
            let bands = |elapsed: std::time::Duration| {
                (elapsed.as_millis() / 12).clamp(1, MAX_BANDS as u128) as u32
            };
            renderer.camera_bands = MAX_BANDS;
            for job in jobs {
                match job {
                    Job::Render(req, models, spare) => {
                        if let Some(models) = models {
                            renderer.install(models);
                        }
                        renderer.set_hardware(req.view.is_hardware);
                        renderer.set_reuse(req.view.reuse);
                        renderer.set_adaptive(req.view.is_adaptive);
                        let start = std::time::Instant::now();
                        let (size, pixels, hits) = renderer.render_snapshot(
                            &req.scene,
                            &req.shapes,
                            req.view.size,
                            req.view.is_moving,
                            spare,
                        );
                        renderer.camera_bands = bands(start.elapsed());
                        if results
                            .send(Image::Sample(size, pixels, hits, renderer.samples))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Job::Filter(input, size) => {
                        let result = crate::optix::filter(&renderer, &input, size);
                        if results.send(Image::Filtered(result)).is_err() {
                            break;
                        }
                    }
                    Job::Export(req, size, reply) => {
                        renderer.set_adaptive(false);
                        let viewport_bands = renderer.camera_bands;
                        if size != req.view.size {
                            renderer.camera_bands = MAX_BANDS;
                        }
                        let message = loop {
                            if stop.load(Ordering::Relaxed) {
                                break "Export cancelled".into();
                            }
                            let start = std::time::Instant::now();
                            renderer.render_export_sample(&req.scene, &req.shapes, size);
                            renderer.camera_bands = bands(start.elapsed());
                            progress.store(renderer.samples, Ordering::Relaxed);
                            if renderer.samples >= req.scene.samples {
                                break match renderer.export_scene(&req.scene) {
                                    Ok(path) => format!("Saved {}", path.display()),
                                    Err(e) => format!("Export failed: {e}"),
                                };
                            }
                            ctx.request_repaint();
                        };
                        renderer.camera_bands = viewport_bands;
                        let _ = reply.send(message);
                    }
                }
                ctx.request_repaint();
            }
        });
        Self {
            sender: Some(sender),
            receiver,
            thread: Some(thread),
            is_export_cancelled,
            exported_samples,
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.is_export_cancelled.store(true, Ordering::Relaxed);
        self.sender.take();
        let _ = self.thread.take().unwrap().join();
    }
}

pub struct Viewport {
    pub model_limit: usize,
    ui: RenderState,
    pub capacity: usize,
    pub static_meshes: crate::models::StaticMeshes,
    pub rigs: HashMap<Figure, Rig>,
    pub models: Vec<(String, Figure)>,
    pending_models: Option<Models>,
    is_available: bool,
    is_hardware: bool,
    reuse: Reuse,
    direct: Option<Renderer>,
    registered: Option<(Texture, egui::TextureId)>,
    worker: Option<Worker>,
    request: Option<Arc<Request>>,
    is_busy: bool,
    native_size: egui::Vec2,
    pub viewport_limit: Resolution,
    pub export_size: Resolution,
    pub is_adaptive: bool,
    denoiser: Denoiser,
    is_optix_available: bool,
    filtered: Option<Buffer>,
    filter_error: Option<String>,
    spare: Option<Buffer>,
    image: Option<(egui::TextureId, Texture, Buffer)>,
    mapping: crate::display::Mapping,
    displayed: Option<(crate::display::Display, bool, Denoiser, f32)>,
    pub samples: u32,
    pub frames: u64,
    export_result: Option<mpsc::Receiver<String>>,
}

impl Viewport {
    pub fn new(r: Renderer, ui: RenderState, is_direct: bool, ctx: egui::Context) -> Self {
        let mut view = Self {
            model_limit: r.gpu.device.limits().max_storage_buffer_binding_size as usize,
            ui: ui.clone(),
            capacity: r.capacity,
            static_meshes: r.static_meshes.clone(),
            rigs: r.rigs.clone(),
            models: r.models.clone(),
            pending_models: None,
            is_available: r.is_hardware_available(),
            is_hardware: r.is_hardware_enabled(),
            reuse: r.reuse(),
            direct: None,
            registered: None,
            worker: None,
            request: None,
            is_busy: false,
            native_size: egui::Vec2::ZERO,
            viewport_limit: Resolution::Automatic,
            export_size: Resolution::Automatic,
            is_adaptive: false,
            denoiser: Denoiser::Off,
            is_optix_available: crate::optix::available(&r),
            filtered: None,
            filter_error: None,
            spare: None,
            image: None,
            mapping: crate::display::Mapping::new(&ui.device, false),
            displayed: None,
            samples: 0,
            frames: 0,
            export_result: None,
        };
        if is_direct {
            view.direct = Some(r);
        } else {
            view.worker = Some(Worker::new(r, ctx));
        }
        view
    }
    pub fn register(&mut self, texture: Texture) -> egui::TextureId {
        if let Some((previous, id)) = &self.registered
            && previous == &texture
        {
            return *id;
        }
        let mut ui = self.ui.renderer.write();
        if let Some((_, id)) = self.registered.take() {
            ui.free_texture(&id);
        }
        let view = texture.create_view(&Default::default());
        let id = ui.register_native_texture(&self.ui.device, &view, FilterMode::Linear);
        self.registered = Some((texture, id));
        id
    }
    pub fn direct(&mut self) -> &mut Renderer {
        self.direct.as_mut().unwrap()
    }
    pub fn is_direct(&self) -> bool {
        self.direct.is_some()
    }
    pub fn rig_for(&mut self, name: &str) -> Option<&mut Rig> {
        let (_, id) = self.models.iter().find(|(label, _)| label == name)?;
        self.rigs.get_mut(id)
    }
    pub fn install(&mut self, models: Models) {
        self.capacity = models.capacity(self.model_limit);
        self.static_meshes = models.static_meshes.clone();
        self.rigs = models.rigs.clone();
        self.models = models.labels.clone();
        self.samples = 0;
        self.request = None;
        if let Some((id, _, _)) = self.image.take() {
            self.ui.renderer.write().free_texture(&id);
        }
        if let Some(r) = &mut self.direct {
            r.install(models);
        } else {
            self.pending_models = Some(models);
        }
    }
    pub fn is_hardware_available(&self) -> bool {
        self.is_available
    }
    pub fn is_hardware_enabled(&self) -> bool {
        self.is_hardware
    }
    pub fn set_hardware(&mut self, is_enabled: bool) {
        self.is_hardware = is_enabled;
    }
    pub fn set_reuse(&mut self, reuse: Reuse) {
        self.reuse = reuse;
    }
    pub fn can_export(&self, s: &Scene) -> bool {
        !self.is_busy
            && self.export_result.is_none()
            && self.samples == s.samples
            && self.request.as_ref().is_some_and(|r| {
                !r.view.is_moving
                    && r.view.is_hardware == self.is_hardware
                    && r.view.reuse == self.reuse
                    && {
                        let mut expected = s.visible_scene();
                        if let (Some(a), Some(b)) = (&mut expected.camera.lens, r.scene.camera.lens)
                        {
                            a.is_enabled = b.is_enabled;
                        }
                        r.scene.same_render(&expected)
                    }
            })
    }
    pub fn export_progress(&self) -> Option<u32> {
        self.export_result.as_ref()?;
        Some(
            self.worker
                .as_ref()?
                .exported_samples
                .load(Ordering::Relaxed),
        )
    }
    pub fn cancel_export(&self) {
        if let Some(worker) = &self.worker {
            worker.is_export_cancelled.store(true, Ordering::Relaxed);
        }
    }
    pub fn request_export(&mut self, s: &Scene) {
        let worker = self.worker.as_ref().unwrap();
        worker.is_export_cancelled.store(false, Ordering::Relaxed);
        worker.exported_samples.store(0, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let mut req = self.request.as_ref().unwrap().clone();
        Arc::make_mut(&mut req).scene = s.clone();
        let size = match self.export_size {
            Resolution::Automatic => req.view.size,
            preset => preset.extent(self.native_size, true),
        };
        self.send(Job::Export(req, size, tx));
        self.export_result = Some(rx);
    }
    pub fn poll_export(&mut self) -> Option<String> {
        let message = match self.export_result.as_ref()?.try_recv() {
            Ok(message) => message,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => "Export failed: worker stopped".into(),
        };
        self.export_result = None;
        Some(message)
    }
    fn send(&mut self, job: Job) {
        assert!(!self.is_busy && self.export_result.is_none());
        self.worker
            .as_ref()
            .unwrap()
            .sender
            .as_ref()
            .unwrap()
            .try_send(job)
            .unwrap();
    }
    fn accept(&mut self, [width, height]: [u32; 2], pixels: Buffer) {
        let gpu = &self.ui;
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if self.image.as_ref().is_none_or(|(_, t, _)| t.size() != size) {
            let texture = gpu.device.create_texture(&TextureDescriptor {
                label: Some("Completed scene"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let mut renderer = gpu.renderer.write();
            if let Some((id, _, _)) = self.image.take() {
                renderer.free_texture(&id);
            }
            let id = renderer.register_native_texture(
                &gpu.device,
                &texture.create_view(&Default::default()),
                FilterMode::Linear,
            );
            self.image = Some((id, texture, pixels));
        } else {
            let previous = &mut self.image.as_mut().unwrap().2;
            self.spare = Some(std::mem::replace(previous, pixels));
        }
        self.filtered = None;
        self.displayed = None;
    }

    pub fn denoise_control(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Denoise");
            let names = ["Off", "Spatial", "OptiX AI"];
            egui::ComboBox::from_id_salt("denoiser").selected_text(names[self.denoiser as usize])
                .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.denoiser, Denoiser::Off, names[0]);
                ui.selectable_value(&mut self.denoiser, Denoiser::Spatial, names[1]).on_hover_text("Smooth nearby colours during rendering.");
                ui.add_enabled_ui(self.is_optix_available, |ui| {
                    ui.selectable_value(&mut self.denoiser, Denoiser::Optix, names[2]).on_hover_text("Denoise the completed viewport on NVIDIA. PNG exports stay unfiltered.");
                }).response.on_disabled_hover_text("Requires an NVIDIA GPU and the Windows OptiX build.");
            });
        });
        if let Some(error) = &self.filter_error {
            ui.small(error);
        }
    }
    fn present(&mut self, s: &Scene) -> Option<egui::TextureId> {
        let (id, texture, linear) = self.image.as_ref()?;
        let settings = (
            s.display,
            s.is_greyscale,
            self.denoiser,
            s.camera.lens.map_or(4., |l| l.aperture),
        );
        if self.displayed != Some(settings) {
            self.mapping.is_denoised = self.denoiser == Denoiser::Spatial;
            let source = if self.denoiser == Denoiser::Optix {
                self.filtered.as_ref().unwrap_or(linear)
            } else {
                linear
            };
            self.mapping.bind(
                &self.ui.device,
                &texture.create_view(&Default::default()),
                source,
            );
            let mut encoder = self.ui.device.create_command_encoder(&Default::default());
            self.mapping.encode(
                &self.ui.queue,
                &mut encoder,
                s,
                [texture.width(), texture.height()],
                false,
                None,
            );
            self.ui.queue.submit([encoder.finish()]);
            self.displayed = Some(settings);
        }
        Some(*id)
    }
    pub fn render(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        native_size: egui::Vec2,
        is_moving: bool,
    ) -> Option<egui::TextureId> {
        self.native_size = native_size;
        let size = self.viewport_limit.extent(native_size, false);
        if let Some(r) = &mut self.direct {
            r.set_hardware(self.is_hardware);
            r.set_reuse(self.reuse);
            let texture = r.render(s, shapes, size, is_moving).clone();
            self.samples = r.samples;
            self.frames += 1;
            return Some(self.register(texture));
        }
        let view = View {
            size,
            is_moving,
            is_adaptive: self.is_adaptive && !is_moving && self.reuse == Reuse::Off,
            is_hardware: self.is_hardware,
            reuse: self.reuse,
        };
        let state = self
            .request
            .as_ref()
            .map_or(Match::Obsolete, |req| req.classify(view, s, shapes));
        if state == Match::Obsolete {
            self.request = None;
        }
        let is_current = state == Match::Current;
        if !is_current {
            self.samples = 0;
        }
        if self.export_result.is_some() {
            return self.present(s);
        }
        if self.is_busy {
            match self.worker.as_ref().unwrap().receiver.try_recv() {
                Ok(Image::Sample(extent, pixels, hits, samples)) => {
                    self.frames += 1;
                    if state != Match::Obsolete {
                        self.mapping.meter_hits = hits;
                        self.accept(extent, pixels);
                    }
                    if is_current {
                        self.samples = samples;
                    }
                }
                Ok(Image::Filtered(result)) => {
                    if is_current {
                        match result {
                            Ok(buffer) => {
                                self.filtered = Some(buffer);
                                self.displayed = None;
                            }
                            Err(error) => {
                                self.is_optix_available = false;
                                if self.denoiser == Denoiser::Optix {
                                    self.denoiser = Denoiser::Spatial;
                                }
                                self.filter_error = Some(error);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return self.present(s),
                Err(mpsc::TryRecvError::Disconnected) => panic!("Scene worker stopped"),
            }
            self.is_busy = false;
        }
        // Leave edits in the editor until the worker is idle. No pending frame can age in a queue.
        if !is_current {
            self.request = Some(Arc::new(Request {
                scene: s.clone(),
                shapes: shapes.to_vec(),
                view,
            }));
        }
        if self.samples > s.samples {
            self.samples = 0;
        }
        if self.samples < s.samples {
            let req = self.request.as_mut().unwrap();
            if req.scene.samples != s.samples {
                Arc::make_mut(req).scene.samples = s.samples;
            }
            let models = self.pending_models.take();
            let spare = self.spare.take();
            self.send(Job::Render(self.request.clone().unwrap(), models, spare));
            self.is_busy = true;
        } else if !is_moving
            && self.denoiser == Denoiser::Optix
            && self.filtered.is_none()
            && let Some((_, _, linear)) = &self.image
        {
            self.send(Job::Filter(linear.clone(), size));
            self.is_busy = true;
        }
        self.present(s)
    }
}

#[test]
fn completed_samples_belong_only_to_the_matching_scene() {
    let scene = Scene::default();
    let mut edited = scene.clone();
    edited.depth += 1;
    let view = View {
        size: [800, 600],
        is_moving: true,
        is_hardware: false,
        is_adaptive: false,
        reuse: Reuse::Off,
    };
    let mut req = Request {
        scene: scene.clone(),
        shapes: vec![],
        view,
    };
    assert_eq!(req.classify(view, &scene, &[]), Match::Current);
    assert_eq!(req.classify(view, &edited, &[]), Match::Preview);
    for other in [
        View {
            size: [640, 480],
            ..view
        },
        View {
            is_hardware: true,
            ..view
        },
        View {
            reuse: Reuse::Path,
            ..view
        },
        View {
            is_moving: false,
            ..view
        },
    ] {
        assert_eq!(req.classify(other, &scene, &[]), Match::Obsolete);
    }
    req.view.is_moving = false;
    assert_eq!(req.classify(req.view, &edited, &[]), Match::Obsolete);
    let shape = Shape::new(crate::shapes::Kind::Block, 0);
    assert_eq!(req.classify(req.view, &scene, &[shape]), Match::Obsolete);
}

#[test]
fn display_navigation_and_constraints_preserve_completed_samples() {
    let mut scene = Scene::default();
    scene.figures.push(crate::scene::Mannequin::new("BodyKun"));
    let mut shape = Shape::new(crate::shapes::Kind::Sphere, 0);
    let view = View {
        size: [800, 600],
        is_moving: false,
        is_hardware: false,
        is_adaptive: false,
        reuse: Reuse::Off,
    };
    let req = Request {
        scene: scene.clone(),
        shapes: vec![shape.clone()],
        view,
    };
    scene.display.kelvin = 3200.;
    scene.display.tint = 0.4;
    scene.display.curve = crate::display::ToneCurve::Filmic;
    scene.display.is_auto = true;
    scene.display.is_clipping_visible = true;
    scene.is_greyscale = true;
    scene.camera.orbit_point = Some(glam::Vec3::Y);
    scene.samples *= 2;
    scene.figures[0].is_ground_ignored = true;
    scene.figures[0].pose_mut().limits = false;
    shape.is_ground_ignored = true;
    assert_eq!(
        req.classify(view, &scene, std::slice::from_ref(&shape)),
        Match::Current
    );
    shape.center.y += 1.;
    assert_eq!(req.classify(view, &scene, &[shape]), Match::Obsolete);
    scene.figures[0].pose_mut().angles[0].x += 1.;
    assert_eq!(req.classify(view, &scene, &req.shapes), Match::Obsolete);
}

#[test]
fn viewport_caps_preserve_framing_and_export_can_exceed_the_window() {
    use Resolution::*;
    for (limit, input, is_export, expected) in [
        (Automatic, [2560, 1440], false, [2560, 1440]),
        (FullHd, [3440, 1440], false, [2580, 1080]),
        (Hd, [2560, 1440], false, [1280, 720]),
        (Qhd, [1280, 720], false, [1280, 720]),
        (Qhd, [1280, 720], true, [2560, 1440]),
        (Uhd, [1920, 1080], true, [3840, 2160]),
        (Automatic, [0, 0], false, [1, 1]),
    ] {
        let size = egui::vec2(input[0] as f32, input[1] as f32);
        assert_eq!(limit.extent(size, is_export), expected);
    }
    let [w, h] = Uhd.extent(egui::vec2(3440., 1440.), true);
    assert!(w * h <= 3840 * 2160 && (w as f32 / h as f32 - 3440. / 1440.).abs() < 0.001);
}

impl crate::benchmark::Benchmark {
    pub fn show(&mut self, ui: &mut eframe::egui::Ui, viewport: &mut Viewport) {
        use eframe::egui;
        let pixels = ui.ctx().pixels_per_point();
        let available = ui.max_rect().size() * pixels;
        let Some(texture) = self.next_texture(viewport.direct(), [available.x as u32, available.y as u32]) else {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        let id = viewport.register(texture);
        let rect = egui::Rect::from_center_size(ui.max_rect().center(), egui::vec2(1920., 1080.) / pixels);
        ui.painter().image(
            id, rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        ui.ctx().request_repaint();
    }
}
