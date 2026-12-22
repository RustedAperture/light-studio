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
    sync::{Arc, mpsc},
    thread,
};

#[derive(Clone, Copy, PartialEq)]
struct View {
    size: [u32; 2],
    is_moving: bool,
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

enum Job {
    Render(Arc<Request>, Option<Models>),
    Export(Box<Scene>, mpsc::Sender<String>),
}
struct Image([u32; 2], BufferView, u32);

struct Worker {
    sender: Option<mpsc::SyncSender<Job>>,
    receiver: mpsc::Receiver<Image>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn new(mut renderer: Renderer, ctx: egui::Context) -> Self {
        let (sender, jobs) = mpsc::sync_channel(1);
        let (results, receiver) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || {
            const MAX_BANDS: u32 = 16;
            renderer.camera_bands = MAX_BANDS;
            for job in jobs {
                match job {
                    Job::Render(req, models) => {
                        if let Some(models) = models {
                            renderer.install(models);
                        }
                        renderer.set_hardware(req.view.is_hardware);
                        renderer.set_reuse(req.view.reuse);
                        let start = std::time::Instant::now();
                        let (size, pixels) = renderer
                            .render_linear(
                                &req.scene,
                                &req.shapes,
                                req.view.size,
                                req.view.is_moving,
                            )
                            .expect("Scene readback failed");
                        renderer.camera_bands =
                            (start.elapsed().as_millis() / 12).clamp(1, MAX_BANDS as u128) as u32;
                        if results.send(Image(size, pixels, renderer.samples)).is_err() {
                            break;
                        }
                    }
                    Job::Export(scene, reply) => {
                        let message = match renderer.export_scene(&scene) {
                            Ok(path) => format!("Saved {}", path.display()),
                            Err(e) => format!("Export failed: {e}"),
                        };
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
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.sender.take();
        let _ = self.thread.take().unwrap().join();
    }
}

pub struct Viewport {
    pub model_limit: usize,
    ui: RenderState,
    pub capacity: usize,
    pub rigs: HashMap<Figure, Rig>,
    pub models: Vec<(String, Figure)>,
    pending_models: Option<Models>,
    is_available: bool,
    is_hardware: bool,
    reuse: Reuse,
    direct: Option<Renderer>,
    worker: Option<Worker>,
    request: Option<Arc<Request>>,
    is_busy: bool,
    image: Option<(egui::TextureId, Texture, Buffer)>,
    mapping: crate::display::Mapping,
    displayed: Option<(crate::display::Display, bool)>,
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
            rigs: r.rigs.clone(),
            models: r.models.clone(),
            pending_models: None,
            is_available: r.is_hardware_available(),
            is_hardware: r.is_hardware_enabled(),
            reuse: r.reuse(),
            direct: None,
            worker: None,
            request: None,
            is_busy: false,
            image: None,
            mapping: crate::display::Mapping::new(&ui.device),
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
                    && r.scene.same_render(s)
            })
    }
    pub fn request_export(&mut self, s: &Scene) {
        let (tx, rx) = mpsc::channel();
        self.send(Job::Export(Box::new(s.clone()), tx));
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
    fn upload(&mut self, [width, height]: [u32; 2], pixels: &[u8]) {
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
            let linear = gpu.device.create_buffer(&BufferDescriptor {
                label: Some("Completed linear image"),
                size: pixels.len() as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.mapping.bind(
                &gpu.device,
                &texture.create_view(&Default::default()),
                &linear,
            );
            self.image = Some((id, texture, linear));
        }
        gpu.queue
            .write_buffer(&self.image.as_ref().unwrap().2, 0, pixels);
        self.displayed = None;
    }

    fn present(&mut self, s: &Scene) -> Option<egui::TextureId> {
        let (id, texture, _) = self.image.as_ref()?;
        let settings = (s.display, s.is_greyscale);
        if self.displayed != Some(settings) {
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
        size: [u32; 2],
        is_moving: bool,
    ) -> Option<egui::TextureId> {
        if let Some(r) = &mut self.direct {
            r.set_hardware(self.is_hardware);
            r.set_reuse(self.reuse);
            let id = r.render(s, shapes, size, is_moving);
            self.samples = r.samples;
            self.frames += 1;
            return Some(id);
        }
        let view = View {
            size,
            is_moving,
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
                Ok(Image(extent, pixels, samples)) => {
                    self.frames += 1;
                    if state != Match::Obsolete {
                        self.upload(extent, &pixels);
                    }
                    if is_current {
                        self.samples = samples;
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
            self.send(Job::Render(self.request.clone().unwrap(), models));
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
