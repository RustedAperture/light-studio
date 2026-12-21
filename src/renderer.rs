use crate::lighting::{LAMP_FLOATS, MASK_PIXELS, MAX_LAMPS};
const UNIFORM_FLOATS: usize = 36 + MAX_LAMPS * LAMP_FLOATS;
use crate::scene::{Figure, Scene};
use crate::shapes::Shape;
use eframe::{egui, egui_wgpu::RenderState, wgpu::*};
pub struct Renderer {
    pub gpu: RenderState,
    pipeline: ComputePipeline,
    params: Buffer,
    mask: Buffer,
    mannequin: Buffer,
    shapes: Buffer,
    uploaded: Vec<Shape>,
    pub rigs: std::collections::HashMap<Figure, crate::rig::Rig>,
    pub models: Vec<(String, Figure)>,
    pub import_errors: Vec<String>,
    output: Option<(BindGroup, egui::TextureId, [u32; 2], Texture)>,
    last: Option<(Scene, bool)>,
    pub samples: u32,
}
impl Renderer {
    pub fn new(gpu: RenderState) -> Self {
        let d = &gpu.device;
        let shader = d.create_shader_module(include_wgsl!("study.wgsl"));
        let pipeline = d.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: None,
            compilation_options: Default::default(),
            cache: None,
        });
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
        let mut data = include_bytes!("../assets/mannequin.bin").to_vec();
        let mut rigs = std::collections::HashMap::new();
        let mut models = Vec::new();
        let mut import_errors = Vec::new();
        for name in ["Female", "Male"] {
            let offset = data.len() / 16;
            let base = format!("models/{}", name.to_lowercase());
            let is_female = name == "Female";
            let rig = match std::fs::read(format!("{base}.lsh")) {
                Ok(bytes) => {
                    crate::rig::Rig::human(&bytes, offset, is_female).map_err(String::from)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    match std::fs::File::open(format!("{base}.obj")) {
                        Ok(file) => crate::obj::load(&mut std::io::BufReader::new(file), offset)
                            .map(|records| crate::rig::Rig::new(records, offset, is_female)),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => Err(e.to_string()),
                    }
                }
                Err(e) => Err(e.to_string()),
            };
            match rig {
                Ok(rig)
                    if data.len() + rig.records().len() * 16
                        <= d.limits().max_storage_buffer_binding_size as usize =>
                {
                    data.extend_from_slice(bytemuck::cast_slice(rig.records()));
                    rigs.insert(Figure::Local(offset as u32), rig);
                    models.push((name.to_owned(), Figure::Local(offset as u32)));
                }
                Ok(_) => import_errors.push(format!("{name} exceeds GPU buffer limit")),
                Err(e) => import_errors.push(format!("{name}: {e}")),
            }
        }
        let mannequin = util::DeviceExt::create_buffer_init(
            d,
            &util::BufferInitDescriptor {
                label: Some("BaseMesh poses"),
                contents: &data,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            },
        );
        let shapes = buffer(48 * 16, BufferUsages::STORAGE | BufferUsages::COPY_DST);
        Self {
            shapes,
            uploaded: Vec::new(),
            gpu,
            pipeline,
            params,
            mask,
            mannequin,
            rigs,
            models,
            import_errors,
            output: None,
            last: None,
            samples: 0,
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
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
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
            ],
        });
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
    pub fn render(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        moving: bool,
    ) -> egui::TextureId {
        if let Figure::Local(offset) = s.figure
            && let Some(records) = self.rigs.get_mut(&s.figure).and_then(|rig| rig.update())
        {
            self.gpu.queue.write_buffer(
                &self.mannequin,
                u64::from(offset) * 16,
                bytemuck::cast_slice(records),
            );
            self.samples = 0;
        }
        let (extent, depth) = s.preview(size, moving);
        let grow = shapes.len() as u64 * 48 > self.shapes.size();
        if self.uploaded != shapes {
            if grow {
                self.shapes = self.gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("Primitives"),
                    size: 48 * shapes.len().next_power_of_two() as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if !shapes.is_empty() {
                let records: Vec<_> = shapes.iter().map(Shape::record).collect();
                self.gpu
                    .queue
                    .write_buffer(&self.shapes, 0, bytemuck::cast_slice(&records));
            }
            self.uploaded.clear();
            self.uploaded.extend_from_slice(shapes);
            self.samples = 0;
        }
        if grow || self.output.as_ref().is_none_or(|o| o.2 != extent) {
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
        if self.samples >= 128 {
            return *id;
        }
        let mut data = [0.; UNIFORM_FLOATS];
        let lights = &s.lighting;
        data[..8].copy_from_slice(&[
            lights.lamps.len() as f32,
            depth as f32,
            self.samples as f32,
            s.is_study as u8 as f32,
            s.is_optical as u8 as f32,
            if let Figure::Local(offset) = s.figure {
                offset as f32
            } else {
                0.
            },
            shapes.len() as f32,
            s.is_figure_visible as u8 as f32,
        ]);
        data[8..24].copy_from_slice(&s.camera.uniforms(s.is_greyscale));
        data[24..28].copy_from_slice(
            &lights
                .sun
                .emission()
                .extend(lights.softness.to_radians().tan())
                .to_array(),
        );
        data[28..31].copy_from_slice(&lights.sun_direction().to_array());
        data[32..35].copy_from_slice(&lights.sky.emission().to_array());
        for (slot, lamp) in data[36..]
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
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        self.gpu.queue.submit([enc.finish()]);
        self.samples += 1;
        *id
    }
}
