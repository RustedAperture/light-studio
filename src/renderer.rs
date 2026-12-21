use crate::lighting::{LAMP_FLOATS, MASK_PIXELS, MAX_LAMPS};
const FIGURE_START: usize = 44 + MAX_LAMPS * LAMP_FLOATS;
const LAYER_START: usize = FIGURE_START + 12 * crate::scene::MAX_FIGURES;
const FLOOR_BOUNDS: usize = LAYER_START + 12 * (crate::scene::MAX_FIGURES + 1);
const UNIFORM_FLOATS: usize = FLOOR_BOUNDS + 4;
const SHAPE_BYTES: u64 = std::mem::size_of::<[[f32; 4]; 8]>() as u64;
use crate::scene::{Figure, Scene};
use crate::shapes::Shape;
use eframe::{egui, egui_wgpu::RenderState, wgpu::*};

const CELLS_PER_UNIT: u32 = 128;

fn grid_width(size: u32) -> u32 {
    // One guard cell per edge for jittered bilinear reads.
    size * CELLS_PER_UNIT + 2
}

pub fn caustic_bytes(size: u32) -> u64 {
    u64::from(grid_width(size)).pow(2) * 12
}

struct Pipelines {
    main: ComputePipeline,
    caustics: ComputePipeline,
    is_hardware: bool,
}
impl Pipelines {
    fn new(d: &Device, is_hardware: bool) -> Self {
        let mesh = if is_hardware {
            include_str!("ray_query.wgsl")
        } else {
            include_str!("mesh.wgsl")
        };
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Lighting"),
            source: ShaderSource::Wgsl(
                format!(
                    "{}\nconst CELLS_PER_UNIT:f32={CELLS_PER_UNIT}.;\n{}\n{}",
                    mesh,
                    include_str!("study.wgsl"),
                    include_str!("photons.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |entry| {
            d.create_compute_pipeline(&ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            main: pipeline("main"),
            caustics: pipeline("photons"),
            is_hardware,
        }
    }
}

pub struct Renderer {
    pub gpu: RenderState,
    pipelines: Pipelines,
    alternate: Option<Pipelines>,
    flux: Buffer,
    photon_group: Option<BindGroup>,
    hardware: Option<crate::ray_query::RayScene>,
    params: Buffer,
    mask: Buffer,
    pictures: Buffer,
    mannequin: Buffer,
    pub capacity: usize,
    stride: usize,
    extra_start: usize,
    shapes: Buffer,
    uploaded: Vec<Shape>,
    pub rigs: std::collections::HashMap<Figure, crate::rig::Rig>,
    pub models: Vec<(String, Figure)>,
    output: Option<(BindGroup, egui::TextureId, [u32; 2], Texture)>,
    last: Option<(Scene, bool)>,
    pub samples: u32,
}
impl Renderer {
    pub fn new(gpu: RenderState, is_hardware: bool) -> Self {
        let d = &gpu.device;
        let buffer = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let params = buffer(
            (4 * UNIFORM_FLOATS) as u64,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let mask = buffer(
            (4 * MASK_PIXELS * MAX_LAMPS) as u64,
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        let models =
            crate::models::Models::build(None, d.limits().max_storage_buffer_binding_size as usize)
                .expect("Cannot load bundled drawing figures");
        let hardware = crate::ray_query::RayScene::new(d, &models.data);
        let (mannequin, capacity) = Self::model_buffer(&gpu, &models);
        let shapes = buffer(
            SHAPE_BYTES * 16,
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        Self {
            shapes,
            uploaded: Vec::new(),
            pipelines: Pipelines::new(d, is_hardware && hardware.is_some()),
            alternate: None,
            flux: buffer(
                caustic_bytes(0),
                BufferUsages::STORAGE | BufferUsages::COPY_DST,
            ),
            photon_group: None,
            hardware,
            params,
            mask,
            pictures: buffer(8, BufferUsages::STORAGE | BufferUsages::COPY_DST),
            gpu,
            mannequin,
            capacity,
            stride: models.stride(),
            extra_start: models.data.len() / 16,
            rigs: models.rigs,
            models: models.labels,
            output: None,
            last: None,
            samples: 0,
        }
    }
    fn model_buffer(gpu: &RenderState, models: &crate::models::Models) -> (Buffer, usize) {
        let capacity =
            models.capacity(gpu.device.limits().max_storage_buffer_binding_size as usize);
        let buffer = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("Mannequins"),
            size: (models.data.len() + 16 * (capacity - 1) * models.stride()) as u64,
            usage: BufferUsages::STORAGE
                | BufferUsages::COPY_DST
                | if gpu
                    .device
                    .features()
                    .contains(Features::EXPERIMENTAL_RAY_QUERY)
                {
                    BufferUsages::BLAS_INPUT
                } else {
                    BufferUsages::empty()
                },
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, &models.data);
        (buffer, capacity)
    }
    pub fn rig_for(&mut self, name: &str) -> Option<&mut crate::rig::Rig> {
        let (_, id) = self.models.iter().find(|(label, _)| label == name)?;
        self.rigs.get_mut(id)
    }

    pub fn install(&mut self, models: crate::models::Models) {
        (self.mannequin, self.capacity) = Self::model_buffer(&self.gpu, &models);
        self.hardware = crate::ray_query::RayScene::new(&self.gpu.device, &models.data);
        self.stride = models.stride();
        self.extra_start = models.data.len() / 16;
        self.rigs = models.rigs;
        self.models = models.labels;
        self.reset_rendering();
    }
    pub fn is_hardware_available(&self) -> bool {
        self.hardware.is_some()
    }
    pub fn is_hardware_enabled(&self) -> bool {
        self.pipelines.is_hardware
    }
    pub fn set_hardware(&mut self, is_enabled: bool) {
        if !self.is_hardware_available() || is_enabled == self.is_hardware_enabled() {
            return;
        }
        let other = self
            .alternate
            .get_or_insert_with(|| Pipelines::new(&self.gpu.device, is_enabled));
        std::mem::swap(&mut self.pipelines, other);
        self.reset_rendering();
    }
    fn reset_rendering(&mut self) {
        // Both passes change their bindings. Poses may also have changed
        // since we last built the ray-query acceleration structures.
        self.last = None;
        self.samples = 0;
        self.photon_group = None;
        if let Some((_, id, _, _)) = self.output.take() {
            self.gpu.renderer.write().free_texture(&id);
        }
    }
    fn upload_masks(&self, s: &Scene) {
        for (i, lamp) in s.lighting.lamps.iter().enumerate() {
            let Some(mask) = lamp.stencil() else {
                continue;
            };
            let prev = self
                .last
                .as_ref()
                .and_then(|(s, _)| s.lighting.lamps.get(i))
                .and_then(|l| l.stencil());
            if prev.is_none_or(|old| !std::sync::Arc::ptr_eq(&old.pixels, &mask.pixels)) {
                self.gpu.queue.write_buffer(
                    &self.mask,
                    (i * MASK_PIXELS * 4) as u64,
                    bytemuck::cast_slice(&mask.pixels),
                );
            }
        }
    }
    fn resize(&mut self, [width, height]: [u32; 2]) {
        let d = &self.gpu.device;
        let view = d
            .create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::STORAGE_BINDING
                    | TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_SRC,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let history = d.create_buffer(&BufferDescriptor {
            label: None,
            size: width as u64 * height as u64 * 16,
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let mut entries = vec![
            BindGroupEntry {
                binding: 0,
                resource: self.params.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(&view),
            },
            BindGroupEntry {
                binding: 2,
                resource: history.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 3,
                resource: self.mask.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 4,
                resource: self.mannequin.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 5,
                resource: self.shapes.as_entire_binding(),
            },
        ];
        if self.is_hardware_enabled()
            && let Some(hw) = &self.hardware
        {
            entries.push(BindGroupEntry {
                binding: 6,
                resource: hw.tlas.as_binding(),
            });
            entries.push(BindGroupEntry {
                binding: 7,
                resource: hw.indices.as_entire_binding(),
            });
        }
        entries.push(BindGroupEntry {
            binding: 8,
            resource: self.flux.as_entire_binding(),
        });
        entries.push(BindGroupEntry {
            binding: 9,
            resource: self.pictures.as_entire_binding(),
        });
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.pipelines.main.get_bind_group_layout(0),
            entries: &entries,
        });
        entries.retain(|e| e.binding != 1 && e.binding != 2);
        self.photon_group = Some(d.create_bind_group(&BindGroupDescriptor {
            label: Some("Floor caustics"),
            layout: &self.pipelines.caustics.get_bind_group_layout(0),
            entries: &entries,
        }));
        let mut ui = self.gpu.renderer.write();
        if let Some((_, id, _, _)) = self.output.take() {
            ui.free_texture(&id);
        }
        let id = ui.register_native_texture(d, &view, FilterMode::Linear);
        self.output = Some((group, id, [width, height], view.texture().clone()));
        self.samples = 0;
    }
    pub fn export(&self) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let (_, _, [width, height], texture) = self.output.as_ref().ok_or("No image yet")?;
        let row = *width * 4;
        let stride = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let device = &self.gpu.device;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Reference PNG"),
            size: u64::from(stride) * u64::from(*height),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        let bytes = buffer.slice(..).get_mapped_range();
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for line in bytes.chunks_exact(stride as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        let folder = std::env::current_dir()?.join("references");
        std::fs::create_dir_all(&folder)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let path = folder.join(format!("light-study-{stamp}.png"));
        let file = std::fs::File::create_new(&path)?;
        let mut writer = std::io::BufWriter::new(file);
        image::write_buffer_with_format(
            &mut writer,
            &pixels,
            *width,
            *height,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
        std::io::Write::flush(&mut writer)?;
        Ok(path)
    }
    fn prepare_figures(
        &mut self,
        s: &Scene,
        data: &mut [f32],
        changed: &mut [bool],
    ) -> (usize, usize) {
        if !s.is_figure_visible {
            return (0, 0);
        }
        let (data, layers) = data.split_at_mut(LAYER_START - FIGURE_START);
        if s.figures.is_empty() {
            layers[..12].copy_from_slice(s.base_mesh.layers().as_flattened());
            data[3] = 1.;
            data[4..8].copy_from_slice(&s.base_mesh.record());
            data[8] = s.base_mesh.kind();
            data[9] = s.base_mesh.ior;
            return (1, usize::from(s.base_mesh.translucency > 0.));
        }
        let mut count = 0;
        let mut glass = 0;
        for (i, figure) in s.figures.iter().enumerate() {
            if !figure.is_visible {
                continue;
            }
            let (_, id) = self
                .models
                .iter()
                .find(|(name, _)| name == &figure.model)
                .unwrap();
            let pose = figure.pose();
            let (base, root) = match *id {
                Figure::Static(root) => (root as usize, root as usize),
                Figure::Local(base) => {
                    let base = base as usize;
                    let root = if i == 0 {
                        base
                    } else {
                        self.extra_start + (i - 1) * self.stride
                    };
                    let previous = self.last.as_ref().and_then(|(prev, _)| prev.figures.get(i));
                    if previous.is_none_or(|old| {
                        !old.is_visible
                            || old.model != figure.model
                            || old.pose().angles != pose.angles
                            || old.pose().translation != pose.translation
                    }) || self
                        .last
                        .as_ref()
                        .is_some_and(|(prev, _)| !prev.is_figure_visible)
                    {
                        changed[count] = true;
                        let records = self.rigs.get_mut(id).unwrap().posed_records(pose);
                        self.gpu.queue.write_buffer(
                            &self.mannequin,
                            root as u64 * 16,
                            bytemuck::cast_slice(records),
                        );
                    }
                    (base, root)
                }
            };
            layers[12 * count..][..12].copy_from_slice(pose.material.layers().as_flattened());
            let slot = &mut data[12 * count..][..12];
            slot[..4].copy_from_slice(&figure.position.extend(figure.scale).to_array());
            slot[4..8].copy_from_slice(&pose.material.record());
            slot[8..].copy_from_slice(&[
                pose.material.kind(),
                pose.material.ior,
                root as f32,
                (root - base) as f32,
            ]);
            count += 1;
            glass += usize::from(pose.material.translucency > 0.);
        }
        (count, glass)
    }
    pub fn render(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        moving: bool,
    ) -> egui::TextureId {
        let mut data = [0.; UNIFORM_FLOATS];
        let mut changed = [false; crate::scene::MAX_FIGURES];
        let (count, glass_figures) =
            self.prepare_figures(s, &mut data[FIGURE_START..], &mut changed);
        if self.is_hardware_enabled()
            && let Some(hw) = &mut self.hardware
        {
            hw.prepare(
                &self.gpu,
                &self.mannequin,
                &mut data[FIGURE_START..FIGURE_START + 12 * count],
                s.is_study,
                &changed,
            );
        }
        let (extent, depth) = s.preview(size, moving);
        let grow = shapes.len() as u64 * SHAPE_BYTES > self.shapes.size();
        let sky = s.lighting.environment.current();
        let is_new_pixels = self
            .last
            .as_ref()
            .is_none_or(|(old, _)| old.lighting.environment.current() != sky)
            || self
                .uploaded
                .iter()
                .filter_map(|s| s.image.as_ref())
                .ne(shapes.iter().filter_map(|s| s.image.as_ref()));
        if is_new_pixels {
            use eframe::wgpu::util::DeviceExt;
            let mut words = Vec::new();
            if let Some(image) = sky {
                image.append(&mut words);
            } else {
                words.extend([0, 0]);
            }
            for image in shapes.iter().filter_map(|s| s.image.as_ref()) {
                image.append(&mut words);
            }
            self.pictures = self
                .gpu
                .device
                .create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("Panorama and plane images"),
                    contents: bytemuck::cast_slice(&words),
                    usage: BufferUsages::STORAGE,
                });
        }
        if is_new_pixels || self.uploaded != shapes {
            if grow {
                self.shapes = self.gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("Primitives"),
                    size: SHAPE_BYTES * shapes.len().next_power_of_two() as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if !shapes.is_empty() {
                let mut offset = 2 + sky.map_or(0, |img| img.bytes() / 4);
                let records: Vec<_> = shapes
                    .iter()
                    .map(|shape| {
                        let mut record = shape.record();
                        if let Some(image) = &shape.image {
                            record[4][3] = offset as f32;
                            offset += 2 + image.bytes() / 4;
                        }
                        record
                    })
                    .collect();
                self.gpu
                    .queue
                    .write_buffer(&self.shapes, 0, bytemuck::cast_slice(&records));
            }
            self.uploaded.clear();
            self.uploaded.extend_from_slice(shapes);
            self.samples = 0;
        }
        let glass = shapes
            .iter()
            .filter(|shape| {
                shape.kind != crate::shapes::Kind::Plane && shape.material.translucency > 0.
            })
            .count()
            + usize::from(s.is_optical)
            + glass_figures;
        let size_units = if glass > 0 && s.floor.translucency == 0. {
            s.caustic_size
        } else {
            0
        };
        let bytes = caustic_bytes(size_units);
        let is_grid_changed = bytes != self.flux.size();
        if is_grid_changed {
            self.flux = self.gpu.device.create_buffer(&BufferDescriptor {
                label: Some("Floor caustics"),
                size: bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if grow
            || is_new_pixels
            || is_grid_changed
            || self.output.as_ref().is_none_or(|o| o.2 != extent)
        {
            self.resize(extent);
        }
        if self
            .last
            .as_ref()
            .is_none_or(|(prev, was_moving)| prev != s || *was_moving != moving)
        {
            self.upload_masks(s);
            self.samples = 0;
            self.last = Some((s.clone(), moving));
        }
        let (group, id, [w, h], _) = self.output.as_ref().unwrap();
        if self.samples >= s.samples {
            return *id;
        }

        let lights = &s.lighting;
        data[..8].copy_from_slice(&[
            lights.lamps.len() as f32,
            depth as f32,
            self.samples as f32,
            s.is_study as u8 as f32,
            s.is_optical as u8 as f32,
            s.demo_ior,
            shapes.len() as f32,
            count as f32,
        ]);
        data[8..24].copy_from_slice(&s.camera.uniforms(
            s.is_greyscale,
            lights.ao_intensity,
            lights.backdrop_scale,
        ));
        data[24..28].copy_from_slice(
            &lights
                .sun
                .emission()
                .extend(lights.softness.to_radians().tan())
                .to_array(),
        );
        data[28..31].copy_from_slice(&lights.sun_direction().to_array());
        data[31] = lights.environment.rotation / 360.;
        data[32..35].copy_from_slice(&lights.sky.emission().to_array());
        data[36..40].copy_from_slice(&s.floor.record());
        data[40] = s.floor.kind();
        data[41] = s.floor.ior;
        data[FLOOR_BOUNDS - 12..FLOOR_BOUNDS].copy_from_slice(s.floor.layers().as_flattened());
        if s.is_floor_finite {
            data[FLOOR_BOUNDS..FLOOR_BOUNDS + 2].copy_from_slice(&(s.floor_size * 0.5).to_array());
        }
        let rays = if moving { 32768u32 } else { 131072 };
        if size_units > 0 {
            data[35] = grid_width(size_units) as f32;
            data[42] = rays as f32;
            data[43] = glass as f32;
        }
        for (slot, lamp) in data[44..FIGURE_START]
            .as_chunks_mut::<LAMP_FLOATS>()
            .0
            .iter_mut()
            .zip(&lights.lamps)
        {
            slot.copy_from_slice(&lamp.record());
        }
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&data));
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        if data[42] > 0. {
            enc.clear_buffer(&self.flux, 0, None);
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipelines.caustics);
            pass.set_bind_group(0, self.photon_group.as_ref().unwrap(), &[]);
            pass.dispatch_workgroups(rays / 64, 1, 1);
        }
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipelines.main);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        self.gpu.queue.submit([enc.finish()]);
        self.samples += 1;
        *id
    }
}
