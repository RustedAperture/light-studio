use crate::{
    benchmark::Benchmark,
    display::Denoiser,
    launch::{Launch, Mode},
    models::Models,
    renderer::{RenderState, Renderer, Reuse},
    resolution::Resolution,
    scene::Scene,
    shapes::Shape,
};
use anyhow::{Context, Result, ensure};
use async_channel::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Clone, Copy)]
pub struct Settings {
    pub viewport: Resolution,
    pub reuse: Reuse,
    pub is_hardware: bool,
    pub is_adaptive: bool,
    pub denoiser: Denoiser,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            viewport: Resolution::Automatic,
            reuse: Reuse::Off,
            is_hardware: true,
            is_adaptive: false,
            denoiser: Denoiser::Off,
        }
    }
}
impl Settings {
    pub fn reuse_for(self, depth: u32) -> Reuse {
        if depth == 0 { Reuse::Off } else { self.reuse }
    }
    pub fn camera_extent(
        self,
        camera: crate::camera::Camera,
        size: [u32; 2],
        output: Resolution,
    ) -> [u32; 2] {
        let bounds = self.extent(size, output);
        let rect = frame_rect(camera, bounds);
        [rect.width(), rect.height()].map(|v| v.round().max(1.) as u32)
    }
    pub fn extent(self, size: [u32; 2], output: Resolution) -> [u32; 2] {
        let size = emath::vec2(size[0] as f32, size[1] as f32);
        if output == Resolution::Automatic {
            self.viewport.extent(size, false)
        } else {
            output.extent(size, true)
        }
    }
}
fn frame_rect(camera: crate::camera::Camera, [w, h]: [u32; 2]) -> emath::Rect {
    let bounds = emath::Rect::from_min_size(emath::Pos2::ZERO, emath::vec2(w as f32, h as f32));
    camera.frame(bounds).intersect(bounds)
}
pub enum Export {
    Samples(u32),
    Done(Result<std::path::PathBuf, String>),
}
pub struct Frame {
    pub settings: Settings,
    pub export: Option<(Resolution, Sender<Export>)>,
    pub scene: Scene,
    pub objects: Vec<Shape>,
    pub size: [u32; 2],
    pub is_moving: bool,
    pub revision: u64,
}

impl Frame {
    pub fn extent(&self) -> [u32; 2] {
        self.settings.camera_extent(
            self.scene.camera,
            self.size,
            self.export
                .as_ref()
                .map_or(Resolution::Automatic, |(size, _)| *size),
        )
    }
}
pub struct Progress {
    pub is_optix_available: bool,
    pub filter_error: Option<String>,
    pub fps: f32,
    pub is_hardware_available: bool,
    pub revision: u64,
    pub samples: u32,
    pub is_hardware: bool,
}

#[derive(Default)]
struct Pending {
    frame: Option<Frame>,
    models: Option<Models>,
    is_closed: bool,
}

impl Pending {
    fn replace(&mut self, frame: Frame, models: Option<Models>) {
        // Edits supersede a frame, but the first edit after Open still needs the new rigs.
        self.frame = Some(frame);
        if models.is_some() {
            self.models = models;
        }
    }
}

pub struct Worker {
    pending: Arc<Mutex<Pending>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        models: Models,
        settings: Settings,
        mode: Mode,
        is_ray_required: bool,
        updates: Sender<Result<Option<Progress>>>,
    ) -> Result<Self> {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let inbox = pending.clone();
        let thread = thread::Builder::new()
            .name("Vulkan viewport".into())
            .spawn(move || {
                if let Err(e) = render(
                    instance,
                    surface,
                    models,
                    settings,
                    mode,
                    is_ray_required,
                    &inbox,
                    &updates,
                ) {
                    let _ = updates.force_send(Err(e));
                }
            })?;
        Ok(Self {
            pending,
            thread: Some(thread),
        })
    }
    pub fn submit(&self, frame: Frame, models: Option<Models>) {
        self.pending.lock().unwrap().replace(frame, models);
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
    pub fn close(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.pending.lock().unwrap().is_closed = true;
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}

fn adapter_priority(kind: wgpu::DeviceType, has_ray_queries: bool) -> (bool, bool, bool) {
    // Software Vulkan can expose ray queries too. Keep it behind every GPU.
    (
        kind != wgpu::DeviceType::Cpu,
        has_ray_queries,
        kind == wgpu::DeviceType::DiscreteGpu,
    )
}

fn device(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
    mode: Mode,
) -> Result<RenderState> {
    let ray = wgpu::Features::EXPERIMENTAL_RAY_QUERY;
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
        .into_iter()
        .filter(|a| surface.is_none_or(|win| a.is_surface_supported(win)))
        .max_by_key(|a| adapter_priority(a.get_info().device_type, a.features().contains(ray)))
        .context("No compatible Vulkan adapter")?;
    let info = adapter.get_info();
    eprintln!("Vulkan renderer: {} ({:?})", info.name, info.device_type);
    let is_hardware = info.device_type != wgpu::DeviceType::Cpu && adapter.features().contains(ray);
    let mut limits = wgpu::Limits::default().using_resolution(adapter.limits());
    if is_hardware {
        limits = limits.using_acceleration_structure_values(adapter.limits());
        limits.max_storage_buffers_per_shader_stage =
            adapter.limits().max_storage_buffers_per_shader_stage;
    }
    let timestamps = if matches!(mode, Mode::Profile(_)) {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: adapter.features() & timestamps
            | if is_hardware {
                ray
            } else {
                wgpu::Features::empty()
            },
        required_limits: limits,
        // Only validated scene geometry is submitted for hardware traversal.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    }))?;
    Ok(RenderState {
        adapter,
        device,
        queue,
    })
}

fn create_renderer(
    gpu: RenderState,
    models: Models,
    settings: Settings,
    is_ray_required: bool,
) -> Result<Renderer> {
    let mut renderer = Renderer::with_models(gpu, settings.is_hardware, models);
    ensure!(
        !is_ray_required || renderer.is_hardware_available(),
        "Vulkan ray queries unavailable. Start without --ray-query for compute."
    );
    renderer.set_reuse(settings.reuse);
    Ok(renderer)
}

pub fn run_check(launch: &mut Launch) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let gpu = device(&instance, None, launch.mode)?;
    let mut renderer = create_renderer(
        gpu,
        launch.app.r.pending.take().unwrap(),
        launch.app.settings,
        launch.is_ray_required,
    )?;
    match launch.mode {
        Mode::Headless => {
            for pass in 1..=3 {
                println!("Render-only pass {pass}/3");
                Benchmark::default().measure(&mut renderer);
            }
            Ok(())
        }
        Mode::Enhanced(is_optix) => crate::transport_check::enhanced(&mut renderer, is_optix),
        Mode::Optix => crate::optix::check(&mut renderer),
        Mode::Reuse => crate::transport_check::reuse(&mut renderer),
        Mode::CameraCheck => crate::transport_check::camera::run(&mut renderer),
        Mode::Transport => crate::transport_check::run(&mut renderer),
        #[cfg(feature = "optix-trace")]
        Mode::Trace => crate::renderer::trace::check(&mut renderer),
        _ => unreachable!(),
    }
    .map_err(|e| anyhow::anyhow!("{e}"))
}

fn render(
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    models: Models,
    settings: Settings,
    mode: Mode,
    is_ray_required: bool,
    inbox: &Mutex<Pending>,
    updates: &Sender<Result<Option<Progress>>>,
) -> Result<()> {
    let gpu = device(&instance, Some(&surface), mode)?;
    let adapter = &gpu.adapter;
    let mut config = surface
        .get_default_config(adapter, 1, 1)
        .context("Unsupported Vulkan window format")?;
    let formats = surface.get_capabilities(adapter).formats;
    if let Some(f) = formats.iter().find(|f| f.is_srgb()) {
        config.format = *f;
    }
    ensure!(
        matches!(
            config.format,
            wgpu::TextureFormat::Bgra8Unorm
                | wgpu::TextureFormat::Rgba8Unorm
                | wgpu::TextureFormat::Bgra8UnormSrgb
                | wgpu::TextureFormat::Rgba8UnormSrgb
        ),
        "Unsupported display format {:?}",
        config.format
    );
    let blit = crate::present::Present::new(&gpu.device, config.format);
    let mut renderer = create_renderer(gpu, models, settings, is_ray_required)?;
    let mut benchmark = (mode == Mode::Benchmark).then(Benchmark::default);
    if let Mode::Profile(threads) = mode {
        renderer
            .profile_still(threads)
            .map_err(anyhow::Error::msg)?;
    }
    let mut last = std::time::Instant::now();
    let mut fps = 0.;
    let mut active = None;
    let mut extent = None;
    loop {
        let next = {
            let mut pending = inbox.lock().unwrap();
            if pending.is_closed {
                return Ok(());
            }
            pending
                .frame
                .take()
                .map(|frame| (frame, pending.models.take()))
        };
        if let Some((mut frame, models)) = next {
            if let Some(models) = models {
                renderer.install(models);
            }
            // Expand walls and panes only for the edit that survives coalescing.
            if let std::borrow::Cow::Owned(geometry) = frame.scene.room.geometry(&frame.objects) {
                frame.objects = geometry;
            }
            let settings = frame.settings;
            // Light projection in the reuse passes assumes a pinhole.
            let reuse = if frame.scene.camera.pupil_radius() > 0. {
                Reuse::Off
            } else {
                settings.reuse_for(frame.scene.depth)
            };
            renderer.set_hardware(settings.is_hardware);
            renderer.set_reuse(reuse);
            renderer.set_adaptive(
                settings.is_adaptive
                    && reuse == Reuse::Off
                    && !frame.is_moving
                    && frame.export.is_none(),
            );
            renderer.set_spatial_denoise(settings.denoiser == Denoiser::Spatial);
            active = Some(frame);
        }
        let Some(frame) = &active else {
            thread::park();
            last = std::time::Instant::now();
            continue;
        };
        if let Some((_, tx)) = &frame.export {
            renderer.render_export_sample(&frame.scene, &frame.objects, frame.extent());
            if renderer.samples >= frame.scene.samples {
                // A cancel or edit can arrive while the final GPU sample is in flight.
                let pending = inbox.lock().unwrap();
                if pending.is_closed || pending.frame.is_some() {
                    active = None;
                    continue;
                }
                drop(pending);
                if tx.force_send(Export::Samples(frame.scene.samples)).is_err() {
                    active = None;
                    continue;
                }
                let result = renderer
                    .export_scene(&frame.scene)
                    .map_err(|e| e.to_string());
                let _ = tx.force_send(Export::Done(result));
                active = None;
            } else if tx.force_send(Export::Samples(renderer.samples)).is_err() {
                active = None;
            }
            last = std::time::Instant::now();
            continue;
        }
        if extent != Some(frame.size) {
            [config.width, config.height] = frame.size;
            surface.configure(&renderer.gpu.device, &config);
            extent = Some(frame.size);
        }
        let target = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                extent = None;
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                extent = None;
                continue;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                thread::park_timeout(std::time::Duration::from_millis(50));
                continue;
            }
            error => anyhow::bail!("Vulkan presentation failed: {error:?}"),
        };
        let texture = if let Some(bench) = &mut benchmark {
            let Some(texture) = bench.next_texture(&mut renderer, frame.size) else {
                let _ = updates.force_send(Ok(None));
                return Ok(());
            };
            texture
        } else {
            renderer
                .render(
                    &frame.scene,
                    &frame.objects,
                    frame.extent(),
                    frame.is_moving,
                )
                .clone()
        };
        let filter_error = if frame.settings.denoiser == Denoiser::Optix
            && !frame.is_moving
            && renderer.samples >= frame.scene.samples
        {
            renderer.denoise_viewport(&frame.scene).err()
        } else {
            None
        };
        // The display shader already encodes sRGB. Decode only when the swapchain re-encodes.
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: config
                .format
                .is_srgb()
                .then_some(wgpu::TextureFormat::Rgba8UnormSrgb),
            usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
            ..Default::default()
        });
        let gpu = &renderer.gpu;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        blit.copy(
            &gpu.device,
            &mut encoder,
            &view,
            &target.texture.create_view(&Default::default()),
            frame_rect(frame.scene.camera, frame.size),
        );
        gpu.queue.submit([encoder.finish()]);
        gpu.queue.present(target);
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        let samples = renderer.samples;
        let now = std::time::Instant::now();
        let elapsed = (now - last).as_secs_f32();
        if elapsed > 0. {
            fps = if fps == 0. {
                1. / elapsed
            } else {
                0.8 * fps + 0.2 / elapsed
            };
        }
        last = now;
        if updates
            .force_send(Ok(Some(Progress {
                revision: frame.revision,
                is_hardware_available: renderer.is_hardware_available(),
                is_optix_available: crate::optix::available(&renderer),
                filter_error,
                fps,
                samples,
                is_hardware: renderer.is_hardware_enabled(),
            })))
            .is_err()
        {
            return Ok(());
        }
        if mode == Mode::Editor && (frame.is_moving || samples >= frame.scene.samples) {
            active = None;
        }
    }
}

#[test]
fn latest_edit_keeps_the_opened_projects_models() {
    let mut app = crate::App::new().unwrap();
    let mut pending = Pending::default();
    pending.replace(app.frame([800, 600], false, 1), app.r.pending.take());
    app.s.lighting.sun.intensity = 3.;
    pending.replace(app.frame([800, 600], true, 2), None);
    let latest = pending.frame.unwrap();
    assert_eq!(latest.revision, 2);
    assert_eq!(latest.scene.lighting.sun.intensity, 3.);
    assert!(latest.is_moving);
    assert_eq!(pending.models.unwrap().labels.len(), app.r.models.len());
}

#[test]
fn physical_camera_sharp_preview_preserves_export() {
    let mut app = crate::App::new().unwrap();
    app.nav.is_sharp_preview = true;
    let preview = app.preview_frame([900, 600], false, 1);
    let export = app.frame([900, 600], false, 1);
    assert_eq!(preview.scene.camera.pupil_radius(), 0.);
    assert!(export.scene.camera.pupil_radius() > 0.);
    assert!(!preview.scene.same_render(&export.scene));
    assert_eq!(preview.extent(), export.extent());
    assert!(preview.scene.display == export.scene.display);
}

#[test]
fn physical_camera_export_and_preview_fit() {
    let settings = Settings::default();
    let mut c = crate::camera::Camera {
        lens: Some(Default::default()),
        ..Default::default()
    };
    for (ratio, preview, export) in [
        (1.5, [810, 540], [1620, 1080]),
        (2. / 3., [360, 540], [720, 1080]),
        (16. / 9., [960, 540], [1920, 1080]),
    ] {
        c.lens.as_mut().unwrap().set_ratio(ratio);
        assert_eq!(
            settings.camera_extent(c, [960, 540], Resolution::Automatic),
            preview
        );
        assert_eq!(
            settings.camera_extent(c, [960, 540], Resolution::FullHd),
            export
        );
    }
}

#[test]
fn export_follows_capped_viewport_unless_an_explicit_size_is_selected() {
    let settings = Settings {
        viewport: Resolution::Hd,
        ..Default::default()
    };
    for (size, output, expected) in [
        ([1920, 1080], Resolution::Automatic, [1280, 720]),
        ([960, 540], Resolution::Automatic, [960, 540]),
        ([960, 540], Resolution::FullHd, [1920, 1080]),
        ([800, 600], Resolution::Hd, [960, 720]),
    ] {
        assert_eq!(settings.extent(size, output), expected);
    }
}

#[test]
fn adapter_selection_prefers_a_gpu_even_if_software_lists_ray_queries() {
    use wgpu::DeviceType::*;
    for (devices, expected) in [
        ([(DiscreteGpu, true), (Cpu, true)], DiscreteGpu),
        ([(Cpu, true), (IntegratedGpu, false)], IntegratedGpu),
        ([(IntegratedGpu, true), (DiscreteGpu, false)], IntegratedGpu),
        ([(DiscreteGpu, true), (IntegratedGpu, true)], DiscreteGpu),
    ] {
        let selected = devices
            .into_iter()
            .max_by_key(|&(kind, ray)| adapter_priority(kind, ray))
            .unwrap();
        assert_eq!(selected.0, expected);
    }
}
