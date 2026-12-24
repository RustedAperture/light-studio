mod profile;
pub(crate) mod reconstruction;
#[cfg(feature = "optix-trace")]
pub mod trace;
use crate::lighting::{LAMP_FLOATS, MASK_PIXELS, MAX_LAMPS};
const FIGURE_START: usize = 44 + MAX_LAMPS * LAMP_FLOATS;
const LAYER_START: usize = FIGURE_START + 12 * crate::scene::MAX_FIGURES;
const LAYER_FLOATS: usize = crate::material::LAYER_ROWS * 4;
const FLOOR_BOUNDS: usize = LAYER_START + LAYER_FLOATS * (crate::scene::MAX_FIGURES + 1);
const OUTLINE_START: usize = FLOOR_BOUNDS + 8;
const BAND_OFFSET: usize = OUTLINE_START + 4 * crate::room::MAX_CORNERS;
const UNIFORM_FLOATS: usize = BAND_OFFSET + 12;
const SHAPE_BYTES: u64 = std::mem::size_of::<[[f32; 4]; 5 + crate::material::LAYER_ROWS]>() as u64;
use crate::scene::{Figure, Scene};
use crate::shapes::Shape;
use wgpu::*;

pub struct RenderState {
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}

struct Output {
    groups: [BindGroup; 2],
    classify: Option<(BindGroup, Buffer)>,
    route_map: Option<Texture>,
    filter: Option<reconstruction::Filter>,
    size: [u32; 2],
    texture: Texture,
}

const TILE_WIDTH: u32 = 8;
const TILE_HEIGHT: u32 = 4;
const GROUP_SIZE: u32 = TILE_WIDTH * TILE_HEIGHT;
const ORDER_TILE: u32 = 16;
const CELLS_PER_UNIT: u32 = 64;
const PHOTON_COUNT: u32 = 131072;
const PHOTON_WORDS: u64 = 8;

fn photon_area(previous: f64, completed: u32) -> f64 {
    if completed == 0 {
        return 1.;
    }
    let i = f64::from(completed);
    // Knaus & Zwicker eq. 15 uses the one-based index of the completed pass.
    previous * (i + 2. / 3.) / (i + 1.)
}

#[test]
fn photon_radius_sequence_restarts_on_accumulation_reset() {
    let mut area = 0.;
    for (completed, expected) in [(0, 1.), (1, 5. / 6.), (2, 20. / 27.), (0, 1.)] {
        area = photon_area(area, completed);
        assert!((area - expected).abs() < 1e-12);
    }
}

fn grid_width(size: u32) -> u32 {
    // The kernel can reach one cell past the requested floor area.
    size * CELLS_PER_UNIT + 2
}

pub fn caustic_bytes(size: u32) -> u64 {
    let heads = u64::from(grid_width(size)).pow(2);
    let records = if size == 0 {
        0
    } else {
        u64::from(PHOTON_COUNT) * PHOTON_WORDS
    };
    (heads + records) * 4
}

// The shader also checks the actual buffer capacity. Never enqueue more
// paths than the resume dispatch covers, even if the record layout shrinks.
const MAX_WALKS: u32 = 262144;
const WALK_BYTES: u64 = 16 + MAX_WALKS as u64 * (256 + 80);

struct WalkPass {
    start: ComputePipeline,
    scatter: ComputePipeline,
    resume: ComputePipeline,
    rebalance: ComputePipeline,
    queue: Buffer,
}

pub(crate) const SHAPE_QUERY_THRESHOLD: usize = 512;

#[derive(Clone, Copy, PartialEq)]
enum Traversal {
    Compute,
    Figures,
    Hybrid,
    Scene,
}

impl Traversal {
    fn select(is_hardware: bool, count: usize, is_split: bool) -> Self {
        // The second ray query costs more than a short primitive loop on the RX 9070 XT.
        match (is_hardware, count) {
            (false, _) => Self::Compute,
            (true, SHAPE_QUERY_THRESHOLD..) => Self::Scene,
            _ if is_split => Self::Hybrid,
            _ => Self::Figures,
        }
    }
}

struct Pipelines {
    main: ComputePipeline,
    caustics: ComputePipeline,
    order: ComputePipeline,
    classify: Option<ComputePipeline>,
    traversal: Traversal,
}
impl Pipelines {
    fn source(traversal: Traversal, reuse: Reuse, is_queued: bool, camera_height: u32) -> String {
        let direct_studio = traversal != Traversal::Compute && is_queued;
        let is_hybrid = traversal == Traversal::Hybrid;
        let mesh = match traversal {
            Traversal::Hybrid => concat!(
                include_str!("ray_query.wgsl"),
                "\n",
                include_str!("mesh.wgsl")
            ),
            Traversal::Compute => concat!(
                include_str!("mesh.wgsl"),
                "\nfn primary_figures(p:vec3f,v:vec3f,any_hit:bool){figures(p,v,any_hit);}"
            ),
            _ => concat!(
                include_str!("ray_query.wgsl"),
                "\nfn figures(p:vec3f,v:vec3f,any_hit:bool){primary_figures(p,v,any_hit);}"
            ),
        };
        let shapes = if traversal == Traversal::Scene {
            include_str!("shape_query.wgsl")
        } else {
            "fn scene_shapes(){for(var i=0u;i<u32(cfg.count);i++){test_shape(i);}}"
        };
        let scheduling = if is_queued {
            include_str!("walks.wgsl")
        } else {
            "fn enqueue()->bool{return false;}"
        };
        format!(
            "{mesh}
const HYBRID:bool={is_hybrid};
{shapes}
const QUEUED:bool={is_queued};
const DIRECT_STUDIO:bool={direct_studio};
const MAX_WALKS:u32={MAX_WALKS}u;
{scheduling}
const TILE_WIDTH:u32={TILE_WIDTH}u;
const TILE_HEIGHT:u32={TILE_HEIGHT}u;
const CAMERA_HEIGHT:u32={camera_height}u;
const GROUP_SIZE:u32={GROUP_SIZE}u;
const ORDER_TILE:u32={ORDER_TILE}u;
const ROOM_THICKNESS:f32={};
const SKY_BINS:u32={}u;
const REPLAY:bool={};
const RECONNECT:bool={};
const BIDIRECTIONAL:bool={};
const SELECTIVE:bool={};
const GROUPED:bool={};
const PER_PIXEL:bool={};
const BUDGET:bool={};
const GUIDED:bool={};
const GUIDE:i32={};
const CELLS_PER_UNIT:f32={CELLS_PER_UNIT}.;
const PHOTON_WORDS:u32={PHOTON_WORDS}u;
{}
{}
{}",
            crate::room::THICKNESS,
            crate::picture::SKY_BINS,
            matches!(
                reuse,
                Reuse::Path
                    | Reuse::Bidirectional
                    | Reuse::Configured {
                        base: Base::Path | Base::Bdpt,
                        ..
                    }
            ),
            reuse.is_enhanced(),
            reuse.is_bidirectional(),
            reuse.is_selective(),
            reuse.is_grouped(),
            reuse.is_routed(),
            reuse.is_sparse(),
            reuse.is_guided(),
            reuse.guide_offset(),
            concat!(
                include_str!("triangle_traversal.wgsl"),
                include_str!("transport.wgsl"),
                "\n",
                include_str!("emission.wgsl"),
                "\n",
                include_str!("reuse.wgsl"),
                "\n",
                include_str!("enhanced.wgsl")
            ),
            include_str!("study.wgsl"),
            include_str!("photons.wgsl")
        )
    }
    fn compiler(
        d: &Device,
        traversal: Traversal,
        reuse: Reuse,
        is_queued: bool,
        camera_height: u32,
    ) -> impl Fn(&str) -> ComputePipeline {
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Lighting"),
            source: ShaderSource::Wgsl(
                Self::source(traversal, reuse, is_queued, camera_height).into(),
            ),
        });
        move |entry| {
            d.create_compute_pipeline(&ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        }
    }

    fn new(d: &Device, traversal: Traversal, reuse: Reuse) -> Self {
        let pipeline = Self::compiler(d, traversal, reuse, false, TILE_HEIGHT);
        Self {
            main: pipeline("main"),
            caustics: pipeline("photons"),
            order: pipeline("order_pixels"),
            classify: reuse.is_grouped().then(|| pipeline("classify")),
            traversal,
        }
    }

    fn pixel_order(&self, gpu: &RenderState, width: u32, height: u32) -> TextureView {
        let d = &gpu.device;
        let view = d
            .create_texture(&TextureDescriptor {
                label: Some("Pixel order"),
                size: Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::R32Uint,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.order.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 17,
                resource: BindingResource::TextureView(&view),
            }],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.order);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(width.div_ceil(ORDER_TILE), height.div_ceil(ORDER_TILE), 1);
        }
        gpu.queue.submit([enc.finish()]);
        view
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Reuse {
    Off,
    Path,
    Bidirectional,
    Enhanced,
    Unified,
    Selective,
    Grouped,
    PerPixel,
    Combined,
    Configured {
        base: Base,
        is_sparse: bool,
        is_guided: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Base {
    Standard,
    Unified,
    Selective,
    Router,
    Path,
    Bdpt,
    Enhanced,
}

impl Reuse {
    pub(crate) fn is_sparse(self) -> bool {
        matches!(
            self,
            Self::Configured {
                is_sparse: true,
                ..
            }
        )
    }
    pub(crate) fn is_guided(self) -> bool {
        matches!(
            self,
            Self::Configured {
                is_guided: true,
                ..
            }
        )
    }
    pub(crate) fn guided(self) -> Self {
        let base = match self {
            Self::Off => Base::Standard,
            Self::Unified => Base::Unified,
            Self::Path => Base::Path,
            Self::Bidirectional => Base::Bdpt,
            Self::Enhanced => Base::Enhanced,
            _ => return self,
        };
        Self::Configured {
            base,
            is_sparse: false,
            is_guided: true,
        }
    }
    fn is_enhanced(self) -> bool {
        matches!(
            self,
            Self::Enhanced
                | Self::Configured {
                    base: Base::Enhanced,
                    ..
                }
        )
    }
    fn guide_offset(self) -> u32 {
        if matches!(
            self,
            Self::Configured {
                base: Base::Path | Base::Bdpt,
                ..
            }
        ) {
            return 1;
        }
        if self.is_enhanced() {
            return 6;
        }
        if self.is_routed() {
            9
        } else if self.is_selective() {
            2
        } else {
            0
        }
    }
    pub(crate) fn is_selective(self) -> bool {
        matches!(
            self,
            Self::Configured {
                base: Base::Selective | Base::Router,
                ..
            } | Self::Selective
                | Self::Grouped
                | Self::PerPixel
                | Self::Combined
        )
    }
    pub(crate) fn is_routed(self) -> bool {
        matches!(
            self,
            Self::PerPixel
                | Self::Combined
                | Self::Configured {
                    base: Base::Router,
                    ..
                }
        )
    }
    fn is_grouped(self) -> bool {
        matches!(self, Self::Grouped | Self::Combined)
    }

    pub(crate) fn is_bidirectional(self) -> bool {
        self.is_selective()
            || matches!(
                self,
                Self::Bidirectional
                    | Self::Unified
                    | Self::Configured {
                        base: Base::Unified | Base::Bdpt,
                        ..
                    }
            )
    }
}

impl WalkPass {
    fn new(d: &Device, traversal: Traversal, height: u32) -> Self {
        let compile = Pipelines::compiler(d, traversal, Reuse::Off, true, height);
        Self {
            start: compile("main"),
            scatter: compile("scatter_walks"),
            resume: compile("resume"),
            rebalance: compile("rebalance"),
            queue: d.create_buffer(&BufferDescriptor {
                label: Some("Pending subsurface walks"),
                size: WALK_BYTES,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }
}
struct WalkGroups {
    scatter: BindGroup,
    rebalance: BindGroup,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sampling {
    Full,
    Moving,
    FastRefinement,
}

impl Sampling {
    fn from_motion(is_moving: bool) -> Self {
        if is_moving { Self::Moving } else { Self::Full }
    }
}

pub struct Renderer {
    profile: Option<profile::Profile>,
    walks: Option<WalkPass>,
    walk_groups: Option<WalkGroups>,
    has_emitters: bool,
    reuse: Reuse,
    pub gpu: RenderState,
    albedo: crate::albedo::Albedo,
    mapping: crate::display::Mapping,
    is_display_dirty: bool,
    pipelines: Pipelines,
    alternates: Vec<Pipelines>,
    flux: Buffer,
    photon_area: f64,
    photon_group: Option<BindGroup>,
    is_split: bool,
    hardware: Option<crate::ray_query::RayScene>,
    params: Buffer,
    mask: Buffer,
    pictures: Buffer,
    sky_mean: f32,
    plane_start: usize,
    emitters: Buffer,
    static_areas: crate::emitters::Areas,
    mannequin: Buffer,
    pub capacity: usize,
    stride: usize,
    extra_start: usize,
    shapes: Buffer,
    history: Option<Buffer>,
    uploaded: Vec<Shape>,
    pub static_meshes: crate::models::StaticMeshes,
    pub rigs: std::collections::HashMap<Figure, crate::rig::Rig>,
    pub models: Vec<(String, Figure)>,
    output: Option<Output>,
    last: Option<(Scene, Sampling)>,
    pub samples: u32,
    pub camera_bands: u32,
    is_adaptive: bool,
    glass_shapes: usize,
}
impl Renderer {
    #[cfg(feature = "legacy")]
    pub fn new(gpu: RenderState, is_hardware: bool) -> Self {
        let models = crate::models::Models::build(
            None,
            gpu.device.limits().max_storage_buffer_binding_size as usize,
        )
        .expect("Cannot load bundled drawing figures");
        Self::with_models(gpu, is_hardware, models)
    }

    pub fn with_models(gpu: RenderState, is_hardware: bool, models: crate::models::Models) -> Self {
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
        let hardware = crate::ray_query::RayScene::new(d, &models.data);
        let (mannequin, capacity) = Self::model_buffer(&gpu, &models);
        let shapes = buffer(
            SHAPE_BYTES * 16,
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        Self {
            profile: None,
            walks: None,
            walk_groups: None,
            has_emitters: false,
            is_adaptive: false,
            glass_shapes: 0,
            shapes,
            reuse: Reuse::Off,
            uploaded: Vec::new(),
            albedo: crate::albedo::Albedo::new(
                d,
                &gpu.queue,
                Pipelines::source(Traversal::Compute, Reuse::Off, false, TILE_HEIGHT),
            ),
            mapping: crate::display::Mapping::new(d, false),
            is_display_dirty: false,
            pipelines: Pipelines::new(
                d,
                Traversal::select(is_hardware && hardware.is_some(), 0, true),
                Reuse::Off,
            ),
            alternates: vec![],
            photon_area: 1.,
            flux: buffer(
                caustic_bytes(0),
                BufferUsages::STORAGE | BufferUsages::COPY_DST,
            ),
            photon_group: None,
            is_split: true,
            hardware,
            params,
            mask,
            sky_mean: 1.,
            plane_start: 2,
            emitters: buffer(16, BufferUsages::STORAGE | BufferUsages::COPY_DST),
            static_areas: crate::emitters::static_areas(&models),
            pictures: buffer(8, BufferUsages::STORAGE | BufferUsages::COPY_DST),
            gpu,
            mannequin,
            capacity,
            stride: models.stride(),
            extra_start: models.data.len() / 16,
            static_meshes: models.static_meshes,
            rigs: models.rigs,
            models: models.labels,
            history: None,
            output: None,
            last: None,
            samples: 0,
            camera_bands: 1,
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
    pub fn install(&mut self, models: crate::models::Models) {
        (self.mannequin, self.capacity) = Self::model_buffer(&self.gpu, &models);
        self.hardware = crate::ray_query::RayScene::new(&self.gpu.device, &models.data);
        self.stride = models.stride();
        self.extra_start = models.data.len() / 16;
        self.static_areas = crate::emitters::static_areas(&models);
        self.static_meshes = models.static_meshes;
        self.rigs = models.rigs;
        self.models = models.labels;
        self.reset_rendering();
    }
    pub fn is_hardware_available(&self) -> bool {
        self.hardware.is_some()
    }
    pub fn is_hardware_enabled(&self) -> bool {
        self.pipelines.traversal != Traversal::Compute
    }
    pub fn set_hardware(&mut self, is_enabled: bool) {
        if !self.is_hardware_available() || is_enabled == self.is_hardware_enabled() {
            return;
        }
        self.select_traversal(Traversal::select(
            is_enabled,
            self.uploaded.len(),
            self.is_split,
        ));
    }
    pub(crate) fn set_hybrid_check(&mut self, is_hybrid: bool) {
        self.is_split = is_hybrid;
    }
    fn select_traversal(&mut self, traversal: Traversal) {
        if self.pipelines.traversal == traversal {
            return;
        }
        let next = match self
            .alternates
            .iter()
            .position(|p| p.traversal == traversal)
        {
            Some(i) => self.alternates.swap_remove(i),
            None => Pipelines::new(&self.gpu.device, traversal, self.reuse),
        };
        self.alternates
            .push(std::mem::replace(&mut self.pipelines, next));
        if let Some(profile) = &self.profile
            && profile.height != TILE_HEIGHT
        {
            self.pipelines.main = Pipelines::compiler(
                &self.gpu.device,
                traversal,
                self.reuse,
                false,
                profile.height,
            )("main");
        }
        self.walks = None;
        self.walk_groups = None;
        self.reset_rendering();
    }
    #[cfg(feature = "legacy")]
    pub fn reuse(&self) -> Reuse {
        self.reuse
    }
    pub fn set_reuse(&mut self, mode: Reuse) {
        if mode != self.reuse {
            self.pipelines = Pipelines::new(&self.gpu.device, self.pipelines.traversal, mode);
            self.alternates.clear();
            self.reuse = mode;
            self.reset_rendering();
        }
    }
    fn reset_rendering(&mut self) {
        // Both passes change their bindings. Poses may also have changed
        // since we last built the ray-query acceleration structures.
        self.last = None;
        self.samples = 0;
        self.photon_group = None;
        self.output = None;
    }
    fn upload_masks(&self, s: &Scene) {
        for (i, lamp) in s.lighting.active_lamps().enumerate() {
            let Some(mask) = lamp.stencil() else {
                continue;
            };
            let prev = self
                .last
                .as_ref()
                .and_then(|(s, _)| s.lighting.active_lamps().nth(i))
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
    fn resize(&mut self, [width, height]: [u32; 2], is_queued: bool, history: Option<Buffer>) {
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
                view_formats: &[TextureFormat::Rgba8UnormSrgb],
            })
            .create_view(&Default::default());
        let history = history.unwrap_or_else(|| {
            self.samples = 0;
            d.create_buffer(&BufferDescriptor {
                label: None,
                size: width as u64 * height as u64 * 16,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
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
        entries.push(BindGroupEntry {
            binding: 10,
            resource: self.emitters.as_entire_binding(),
        });
        entries.extend(self.albedo.bindings());
        let slots = [0, 1].map(|i| {
            let [rw, rh] = match self.reuse {
                Reuse::Off | Reuse::Unified => [1, 1],
                Reuse::Configured { .. } => [width, height],
                Reuse::Grouped if i == 0 => [1, 1],
                _ => [width, height],
            };
            d.create_texture(&TextureDescriptor {
                label: Some("Path reservoirs"),
                size: Extent3d {
                    width: rw,
                    height: rh,
                    depth_or_array_layers: match self.reuse {
                        Reuse::Enhanced => 6,
                        mode @ Reuse::Configured { .. } => {
                            mode.guide_offset()
                                + 3 * u32::from(mode.is_guided())
                                + u32::from(mode.is_sparse())
                        }
                        mode if mode.is_routed() => {
                            if i == 0 {
                                1
                            } else {
                                9
                            }
                        }
                        mode if mode.is_selective() => 2,
                        _ => 1,
                    },
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rg32Uint,
                usage: TextureUsages::TEXTURE_BINDING
                    | TextureUsages::STORAGE_BINDING
                    | if self.reuse.is_selective() && i == 0 {
                        TextureUsages::COPY_SRC
                    } else {
                        TextureUsages::empty()
                    },
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        let order = self.pipelines.pixel_order(&self.gpu, width, height);
        let camera_height = self.profile.as_ref().map_or(TILE_HEIGHT, |p| p.height);
        let walks = is_queued.then(|| {
            self.walks
                .get_or_insert_with(|| WalkPass::new(d, self.pipelines.traversal, camera_height))
        });
        self.walk_groups = walks.as_ref().map(|passes| {
            let mut query = entries.clone();
            query.retain(|e| matches!(e.binding, 0 | 4 | 5 | 6 | 7 | 9));
            query.push(BindGroupEntry {
                binding: 18,
                resource: passes.queue.as_entire_binding(),
            });
            let scatter = d.create_bind_group(&BindGroupDescriptor {
                label: Some("Subsurface segments"),
                layout: &passes.scatter.get_bind_group_layout(0),
                entries: &query,
            });
            let rebalance = d.create_bind_group(&BindGroupDescriptor {
                label: Some("Next preview order"),
                layout: &passes.rebalance.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 17,
                        resource: BindingResource::TextureView(&order),
                    },
                    BindGroupEntry {
                        binding: 19,
                        resource: BindingResource::TextureView(&view),
                    },
                ],
            });
            WalkGroups { scatter, rebalance }
        });
        let sorted = self.pipelines.classify.as_ref().map(|pipeline| {
            let counters = d.create_buffer(&BufferDescriptor {
                label: Some("Active pixels"),
                size: 8,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let sorted = self.pipelines.pixel_order(&self.gpu, width, height);
            let group = d.create_bind_group(&BindGroupDescriptor {
                label: Some("Group cache misses"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: self.params.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: history.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 8,
                        resource: self.flux.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 15,
                        resource: BindingResource::TextureView(&slots[0]),
                    },
                    BindGroupEntry {
                        binding: 21,
                        resource: counters.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 14,
                        resource: BindingResource::TextureView(&slots[1]),
                    },
                    BindGroupEntry {
                        binding: 17,
                        resource: BindingResource::TextureView(&sorted),
                    },
                ],
            });
            (sorted, (group, counters))
        });
        let group = [0, 1].map(|i| {
            let mut bindings = entries.clone();
            bindings.push(BindGroupEntry {
                binding: 14,
                resource: BindingResource::TextureView(&slots[i]),
            });
            bindings.push(BindGroupEntry {
                binding: 15,
                resource: BindingResource::TextureView(&slots[1 - i]),
            });
            bindings.push(BindGroupEntry {
                binding: 16,
                resource: BindingResource::TextureView(match &sorted {
                    Some((alternate, _)) if i == 1 => alternate,
                    _ => &order,
                }),
            });
            bindings.push(BindGroupEntry {
                binding: 20,
                resource: BindingResource::TextureView(&self.mapping.meter_hits),
            });
            let pipeline = if let Some(passes) = &walks {
                bindings.push(BindGroupEntry {
                    binding: 18,
                    resource: passes.queue.as_entire_binding(),
                });
                if i == 0 {
                    &passes.start
                } else {
                    bindings.retain(|b| b.binding != 16);
                    &passes.resume
                }
            } else {
                &self.pipelines.main
            };
            d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &bindings,
            })
        });
        entries.retain(|e| e.binding != 1 && e.binding != 2 && e.binding != 10);
        self.photon_group = Some(d.create_bind_group(&BindGroupDescriptor {
            label: Some("Floor caustics"),
            layout: &self.pipelines.caustics.get_bind_group_layout(0),
            entries: &entries,
        }));
        self.mapping.bind(d, &view, &history);
        let filter = self.reuse.is_guided().then(|| {
            reconstruction::Filter::new(d, &history, &slots, self.reuse.guide_offset(), true)
        });
        if let Some(f) = &filter {
            self.mapping.bind_filtered(d, &view, &f.result);
        }
        self.history = Some(history);
        self.output = Some(Output {
            groups: group,
            route_map: self
                .reuse
                .is_selective()
                .then(|| slots[0].texture().clone()),
            filter,
            classify: sorted.map(|(_, group)| group),
            size: [width, height],
            texture: view.texture().clone(),
        });
    }
    fn map_read(
        device: &Device,
        buffer: &Buffer,
    ) -> Result<BufferView, Box<dyn std::error::Error>> {
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        crate::mapped_range(buffer)
    }
    pub(crate) fn routes(&self) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
        let t = self
            .output
            .as_ref()
            .and_then(|o| o.route_map.as_ref())
            .ok_or("No route map")?;
        let stride = (t.width() * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let d = &self.gpu.device;
        let buf = d.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(t.height()),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buf,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            Extent3d {
                width: t.width(),
                height: t.height(),
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.submit([enc.finish()]);
        let bytes = Self::map_read(d, &buf)?;
        Ok(bytes
            .chunks_exact(stride as usize)
            .flat_map(|row| {
                bytemuck::cast_slice::<u8, [u32; 2]>(&row[..8 * t.width() as usize])
                    .iter()
                    .map(|p| p[1])
            })
            .collect())
    }

    pub fn read_linear(&self) -> Result<Vec<[f32; 4]>, Box<dyn std::error::Error>> {
        let src = self.history.as_ref().ok_or("No samples")?;
        Ok(bytemuck::cast_slice(&self.map_pixels(src)?).to_vec())
    }

    pub fn probe(
        &self,
        cases: &[[f32; 4]],
        lanes: u32,
    ) -> Result<Vec<[f32; 4]>, Box<dyn std::error::Error>> {
        let device = &self.gpu.device;
        let source = Pipelines::source(self.pipelines.traversal, self.reuse, false, TILE_HEIGHT)
            + include_str!("transport_check/probes.wgsl");
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Transport probes"),
            source: ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("probe"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Probe results"),
            size: 16 * cases.len() as u64 * (1 + 2 * lanes as u64),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.gpu
            .queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(cases));
        let [texture, sampler] = self.albedo.bindings();
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 2,
                    resource: buffer.as_entire_binding(),
                },
                texture,
                sampler,
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(lanes / 64, cases.len() as u32, 1);
        }
        self.gpu.queue.submit([encoder.finish()]);
        Ok(bytemuck::cast_slice(&self.map_pixels(&buffer)?).to_vec())
    }

    pub(crate) fn map_pixels(
        &self,
        src: &Buffer,
    ) -> Result<BufferView, Box<dyn std::error::Error>> {
        let device = &self.gpu.device;
        let dst = device.create_buffer(&BufferDescriptor {
            label: Some("Linear transport check"),
            size: src.size(),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &dst, 0, src.size());
        self.gpu.queue.submit([enc.finish()]);
        Self::map_read(device, &dst)
    }
    #[cfg(feature = "native")]
    pub(crate) fn enable_linear_check(&mut self) {
        assert!(self.output.is_none());
        self.mapping = crate::display::Mapping::new(&self.gpu.device, true);
    }
    #[cfg(feature = "native")]
    pub(crate) fn check_pixel(
        &self,
        scene: &Scene,
        is_export: bool,
    ) -> Result<f32, Box<dyn std::error::Error>> {
        let (_, bytes) = self.read_display(scene, is_export)?;
        Ok(f32::from_le_bytes(bytes[..4].try_into()?))
    }
    fn pixels(&self, scene: &Scene) -> Result<([u32; 2], Vec<u8>), Box<dyn std::error::Error>> {
        self.read_display(scene, true)
    }
    pub(crate) fn read_display(
        &self,
        scene: &Scene,
        is_export: bool,
    ) -> Result<([u32; 2], Vec<u8>), Box<dyn std::error::Error>> {
        let Output {
            size: [width, height],
            texture,
            ..
        } = self.output.as_ref().ok_or("No image yet")?;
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
        if is_export {
            self.mapping.encode(
                &self.gpu.queue,
                &mut encoder,
                scene,
                [*width, *height],
                true,
                None,
            );
        }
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
        if is_export
            && (scene.display.is_clipping_visible
                || self.reuse.is_guided()
                || self.mapping.is_denoised)
        {
            let mut restore = device.create_command_encoder(&Default::default());
            self.mapping.encode(
                &self.gpu.queue,
                &mut restore,
                scene,
                [*width, *height],
                false,
                None,
            );
            self.gpu.queue.submit([restore.finish()]);
        }
        let bytes = Self::map_read(device, &buffer)?;
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for line in bytes.chunks_exact(stride as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        Ok(([*width, *height], pixels))
    }

    pub fn export(&self) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        self.export_scene(&self.last.as_ref().ok_or("No camera")?.0)
    }

    pub fn export_scene(
        &self,
        scene: &Scene,
    ) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let ([width, height], pixels) = self.pixels(scene)?;
        let folder = std::env::current_dir()?.join("references");
        std::fs::create_dir_all(&folder)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let path = folder.join(format!("light-studio-{stamp}.png"));
        let file = std::fs::File::create_new(&path)?;
        let mut writer = std::io::BufWriter::new(file);
        image::write_buffer_with_format(
            &mut writer,
            &pixels,
            width,
            height,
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
            let base = match *id {
                Figure::Static(base) | Figure::Local(base) => base as usize,
            };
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
                    || old.pose().bones != pose.bones
                    || old.pose().translation != pose.translation
            }) || self
                .last
                .as_ref()
                .is_some_and(|(prev, _)| !prev.is_figure_visible)
            {
                changed[count] = true;
                let rotated;
                let records = match id {
                    Figure::Local(_) => self.rigs.get_mut(id).unwrap().posed_records(pose),
                    Figure::Static(_) if pose.angles[0] == glam::Vec3::ZERO => {
                        &self.static_meshes[id][..]
                    }
                    Figure::Static(_) => {
                        rotated = crate::rig::rotate_static(
                            &self.static_meshes[id],
                            base,
                            pose.angles[0],
                        );
                        &rotated
                    }
                };
                self.gpu.queue.write_buffer(
                    &self.mannequin,
                    root as u64 * 16,
                    bytemuck::cast_slice(records),
                );
            }
            layers[LAYER_FLOATS * count..][..LAYER_FLOATS]
                .copy_from_slice(pose.material.layers().as_flattened());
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
            glass += usize::from(pose.material.kind() == 2.);
        }
        (count, glass)
    }
    pub fn render(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        moving: bool,
    ) -> &Texture {
        self.render_sample(s, shapes, size, Sampling::from_motion(moving), true);
        &self.output.as_ref().unwrap().texture
    }

    #[cfg(feature = "native")]
    pub fn set_spatial_denoise(&mut self, is_enabled: bool) {
        self.is_display_dirty |= self.mapping.is_denoised != is_enabled;
        self.mapping.is_denoised = is_enabled;
    }

    #[cfg(feature = "native")]
    pub fn denoise_viewport(&mut self, scene: &Scene) -> Result<(), String> {
        let output = self.output.as_ref().unwrap();
        let history = self.history.as_ref().unwrap();
        let filtered = crate::optix::filter(self, history, output.size)?;
        let view = output.texture.create_view(&Default::default());
        let device = &self.gpu.device;
        let mut encoder = device.create_command_encoder(&Default::default());
        self.mapping.bind(device, &view, &filtered);
        self.mapping.encode(
            &self.gpu.queue,
            &mut encoder,
            scene,
            output.size,
            false,
            None,
        );
        self.gpu.queue.submit([encoder.finish()]);
        // Exports and subsequent refinement must always use the unfiltered accumulation.
        self.mapping.bind(device, &view, history);
        self.is_display_dirty = true;
        Ok(())
    }
    pub fn set_adaptive(&mut self, is_adaptive: bool) {
        if self.is_adaptive != is_adaptive {
            self.is_adaptive = is_adaptive;
            self.samples = 0;
        }
    }

    #[cfg(feature = "native")]
    pub(crate) fn has_guided_output(&self, size: [u32; 2]) -> bool {
        self.output
            .as_ref()
            .is_some_and(|o| o.size == size && o.filter.is_some())
    }

    #[cfg(feature = "native")]
    pub(crate) fn render_refinement(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        passes: u32,
    ) -> &Texture {
        // Only the displayed pass needs reconstruction and tone mapping.
        for _ in 1..passes.min(s.samples.saturating_sub(self.samples)) {
            self.render_sample(s, shapes, size, Sampling::FastRefinement, false);
        }
        self.render_sample(s, shapes, size, Sampling::FastRefinement, true);
        &self.output.as_ref().unwrap().texture
    }

    pub fn render_export_sample(&mut self, s: &Scene, shapes: &[Shape], size: [u32; 2]) {
        self.render_sample(s, shapes, size, Sampling::Full, false);
        self.wait_for_scene();
    }

    pub(crate) fn wait_for_scene(&self) {
        self.gpu.device.poll(PollType::wait_indefinitely()).unwrap();
    }

    pub fn render_snapshot(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        moving: bool,
        spare: Option<Buffer>,
    ) -> ([u32; 2], Buffer, TextureView) {
        self.render_sample(s, shapes, size, Sampling::from_motion(moving), false);
        let extent = self.output.as_ref().unwrap().size;
        let src = self.history.as_ref().unwrap();
        // Only a buffer released by the UI can become the next snapshot.
        let dst = spare.filter(|b| b.size() == src.size()).unwrap_or_else(|| {
            self.gpu.device.create_buffer(&BufferDescriptor {
                label: Some("Completed linear image"),
                size: src.size(),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(src, 0, &dst, 0, src.size());
        // A later render or export can replace the worker's mask before the UI presents this frame.
        let hits = crate::display::Mapping::meter_texture(&self.gpu.device);
        encoder.copy_texture_to_texture(
            self.mapping.meter_hits.texture().as_image_copy(),
            hits.texture().as_image_copy(),
            hits.texture().size(),
        );
        self.gpu.queue.submit([encoder.finish()]);
        self.wait_for_scene();
        (extent, dst, hits)
    }

    fn render_sample(
        &mut self,
        s: &Scene,
        shapes: &[Shape],
        size: [u32; 2],
        sampling: Sampling,
        is_displayed: bool,
    ) {
        let moving = sampling == Sampling::Moving;
        let traversal = Traversal::select(self.is_hardware_enabled(), shapes.len(), self.is_split);
        self.select_traversal(traversal);
        self.profile_frame(moving, s);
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
                &data[FIGURE_START..FIGURE_START + 12 * count],
                &changed,
                if traversal == Traversal::Scene {
                    shapes
                } else {
                    &[]
                },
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
            use wgpu::util::DeviceExt;
            let mut words = Vec::new();
            if let Some(image) = sky {
                image.append(&mut words);
                self.sky_mean = image.append_sky_cdf(&mut words);
            } else {
                words.extend([0, 0]);
            }
            self.plane_start = words.len();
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
        let mut grew_emitters = false;
        if !crate::shapes::same_geometry(&self.uploaded, shapes)
            || self.last.as_ref().is_none_or(|(old, _)| {
                old.figures != s.figures
                    || old.is_figure_visible != s.is_figure_visible
                    || old.room.outline != s.room.outline
                    || old.floor != s.floor
                    || old.floor_size != s.floor_size
                    || old.is_floor_finite != s.is_floor_finite
            })
        {
            let table = crate::emitters::distribution(
                s,
                shapes,
                &self.models,
                &mut self.rigs,
                &self.static_areas,
            );
            self.has_emitters = table.len() > 1;
            let bytes = bytemuck::cast_slice(&table);
            if bytes.len() as u64 > self.emitters.size() {
                self.emitters = self.gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("Emissive surfaces"),
                    size: bytes.len() as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                grew_emitters = true;
            }
            self.gpu.queue.write_buffer(&self.emitters, 0, bytes);
        }
        if is_new_pixels || !crate::shapes::same_geometry(&self.uploaded, shapes) {
            if grow {
                self.shapes = self.gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("Primitives"),
                    size: SHAPE_BYTES * shapes.len().next_power_of_two() as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            self.glass_shapes = 0;
            if !shapes.is_empty() {
                let mut offset = self.plane_start;
                let mut records: Vec<_> = shapes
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
                // Store a dense solid index in the unused padding of the first N layers.
                for (i, shape) in shapes.iter().enumerate() {
                    if shape.kind != crate::shapes::Kind::Plane && shape.material.kind() == 2. {
                        records[self.glass_shapes][10][1] = i as f32;
                        self.glass_shapes += 1;
                    }
                }
                self.gpu
                    .queue
                    .write_buffer(&self.shapes, 0, bytemuck::cast_slice(&records));
            }
            self.uploaded.clear();
            self.uploaded.extend_from_slice(shapes);
            self.samples = 0;
        }
        let glass = self.glass_shapes + usize::from(s.is_optical) + glass_figures;
        data[BAND_OFFSET + 1] = self.glass_shapes as f32;
        data[BAND_OFFSET + 2] = glass_figures as f32;
        if s.is_builder_view {
            data[BAND_OFFSET + 5] = s.room.grid;
            data[BAND_OFFSET + 6] = (-s.display.stops).exp2();
        }
        let has_cutouts = |m: &crate::material::Material| {
            m.effects.is_thin && (m.effects.opacity < 1. || m.translucency > 0.)
        };
        data[BAND_OFFSET + 7] = f32::from(
            has_cutouts(&s.floor)
                || shapes.iter().any(|s| has_cutouts(&s.material))
                || s.figures.iter().any(|f| has_cutouts(&f.pose().material)),
        );
        data[BAND_OFFSET + 10] = f32::from(sampling == Sampling::FastRefinement);
        data[BAND_OFFSET + 8] = s.camera.pupil_radius();
        if let Some(l) = s.camera.lens {
            data[BAND_OFFSET + 9] = l.focus_m / crate::scene::METRES_PER_UNIT;
        }
        data[BAND_OFFSET + 3] = f32::from(self.is_adaptive);
        data[BAND_OFFSET + 4] = f32::from(
            (self.reuse.is_enhanced() || self.reuse.is_selective())
                && depth > 0
                && shapes.iter().all(|shape| shape.image.is_none()),
        );
        let size_units = if glass > 0 && s.floor.translucency == 0. {
            s.caustic_size
        } else {
            0
        };
        // Use one connection strategy per scene so no path is counted twice.
        let mut sensor_pixels = 0u64;
        if self.reuse.is_bidirectional() && glass > 0 && s.floor.translucency == 0. {
            // Narrow transmission peaks make direct vertex connections noisy.
            // Direct connections require the first hit to be the selected solid.
            // Projection can transport the prefix through intervening sheets.
            let is_sheet_present = shapes.iter().any(|shape| {
                (shape.kind == crate::shapes::Kind::Plane || shape.material.effects.is_thin)
                    && shape.material.translucency > 0.
            });
            if glass == 1
                && !is_sheet_present
                && let Some((i, _)) = shapes.iter().enumerate().find(|(_, shape)| {
                    let m = shape.material;
                    shape.kind != crate::shapes::Kind::Plane
                        && m.translucency > 0.
                        && m.ior > 1.
                        && m.roughness >= 0.3
                })
            {
                data[FLOOR_BOUNDS + 3] = (i + 2) as f32;
            } else {
                sensor_pixels = u64::from(extent[0]) * u64::from(extent[1]);
                data[FLOOR_BOUNDS + 4] = extent[0] as f32;
                data[FLOOR_BOUNDS + 5] = extent[1] as f32;
            }
        }
        let heads = u64::from(grid_width(size_units)).pow(2) + sensor_pixels;
        let bytes = if sensor_pixels > 0 {
            4 * (heads + u64::from(PHOTON_COUNT) * PHOTON_WORDS)
        } else {
            caustic_bytes(size_units)
        };
        let is_grid_changed = bytes != self.flux.size();
        if is_grid_changed {
            self.flux = self.gpu.device.create_buffer(&BufferDescriptor {
                label: Some("Floor caustics"),
                size: bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let scatters =
            |m: &crate::material::Material| m.scatter_intensity > 0. && m.scatter_depth > 0.;
        let limits = self.gpu.device.limits();
        // The hardware walk pipeline specializes away unused lighting and image branches.
        let is_direct_studio = !moving
            && depth == 0
            && !s.is_optical
            && s.lighting.ao_intensity == 0.
            && !self.has_emitters
            && shapes.iter().all(|shape| shape.image.is_none());
        let is_queued = (moving || s.samples > 1)
            && (!self.is_hardware_enabled()
                || (is_direct_studio && limits.max_storage_buffers_per_shader_stage >= 9))
            && limits.max_storage_buffer_binding_size >= WALK_BYTES
            && limits.max_buffer_size >= WALK_BYTES
            && self.reuse == Reuse::Off
            && ((s.is_figure_visible
                && s.figures
                    .iter()
                    .any(|f| f.is_visible && scatters(&f.pose().material)))
                || shapes.iter().any(|shape| {
                    shape.kind != crate::shapes::Kind::Plane && scatters(&shape.material)
                }));
        let is_resize_required = grow
            || grew_emitters
            || is_new_pixels
            || is_grid_changed
            || self.output.as_ref().is_none_or(|o| o.size != extent);
        if is_resize_required || is_queued != self.walk_groups.is_some() {
            // Switching to queued scattering changes the bindings, but the first
            // sample is already in the same linear format as subsequent samples.
            let history = if !is_resize_required
                && is_queued
                && self.samples == 1
                && s.samples > 1
                && !moving
            {
                self.history.take()
            } else {
                None
            };
            self.resize(extent, is_queued, history);
        }
        let mut redraw = self.is_display_dirty;
        self.is_display_dirty = !is_displayed;
        if let Some((prev, _)) = &mut self.last {
            if s.is_builder_view && prev.display.stops != s.display.stops {
                self.samples = 0;
            }
            redraw |= prev.display != s.display || prev.is_greyscale != s.is_greyscale;
            if prev.camera.lens != s.camera.lens && prev.same_render(s) {
                prev.camera.lens = s.camera.lens;
                redraw = true;
            }
            prev.display = s.display;
            prev.is_greyscale = s.is_greyscale;
        }
        if self.last.as_ref().is_none_or(|(prev, previous_sampling)| {
            !prev.same_render(s) || *previous_sampling != sampling || self.samples > s.samples
        }) {
            self.upload_masks(s);
            self.samples = 0;
            self.last = Some((s.clone(), sampling));
        }
        let Output {
            groups: group,
            classify,
            size: [w, h],
            ..
        } = self.output.as_ref().unwrap();
        if self.samples >= s.samples {
            if redraw && is_displayed {
                let mut enc = self.gpu.device.create_command_encoder(&Default::default());
                if let Some(filter) = &self.output.as_ref().unwrap().filter {
                    filter.encode(&mut enc, self.samples, [*w, *h]);
                }
                self.mapping
                    .encode(&self.gpu.queue, &mut enc, s, [*w, *h], false, None);
                self.gpu.queue.submit([enc.finish()]);
            }
            return;
        }

        let lights = &s.lighting;
        data[..8].copy_from_slice(&[
            lights.active_lamps().count() as f32,
            depth as f32,
            self.samples as f32,
            0.,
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
                .extend((lights.softness.to_radians() * 0.5).sin())
                .to_array(),
        );
        data[28..31].copy_from_slice(&lights.sun_direction().to_array());
        data[31] = lights.environment.rotation / 360.;
        let scale = if sky.is_some() && lights.is_sky_normalized && self.sky_mean > 0. {
            self.sky_mean
        } else {
            1.
        };
        data[32..35]
            .copy_from_slice(&(lights.sky.emission() * lights.sky_stops.exp2() / scale).to_array());
        data[3] = f32::from(lights.is_backdrop_hidden);
        data[36..40].copy_from_slice(&s.floor.record());
        data[40] = s.floor.kind();
        data[41] = s.floor.ior;
        data[FLOOR_BOUNDS - LAYER_FLOATS..FLOOR_BOUNDS]
            .copy_from_slice(s.floor.layers().as_flattened());
        let room = &s.room;
        if !room.outline.is_empty() {
            data[FLOOR_BOUNDS + 6] = room.outline.len() as f32;
            for (i, p) in room.outline.iter().enumerate() {
                let j = OUTLINE_START + i * 4;
                data[j..j + 2].copy_from_slice(&p.to_array());
            }
        } else if s.is_floor_finite {
            data[FLOOR_BOUNDS..FLOOR_BOUNDS + 2].copy_from_slice(&(s.floor_size * 0.5).to_array());
        }
        if room.has_ceiling && !room.is_outside {
            data[FLOOR_BOUNDS + 7] = room.wall_height;
        }
        let rays = if moving {
            PHOTON_COUNT / 4
        } else if self.reuse.is_selective() && sensor_pixels > 0 && size_units == 0 {
            PHOTON_COUNT / 2
        } else {
            PHOTON_COUNT
        };
        if size_units > 0 || sensor_pixels > 0 {
            self.photon_area = photon_area(self.photon_area, self.samples);
            data[FLOOR_BOUNDS + 2] = self.photon_area.sqrt() as f32;
            data[35] = grid_width(size_units) as f32;
            data[42] = rays as f32;
            data[43] = glass as f32;
        }
        for (slot, lamp) in data[44..FIGURE_START]
            .as_chunks_mut::<LAMP_FLOATS>()
            .0
            .iter_mut()
            .zip(lights.active_lamps())
        {
            slot.copy_from_slice(&lamp.record());
        }
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&data));
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        if data[42] > 0. {
            // Each path writes its own record. Clearing the heads makes old records unreachable.
            enc.clear_buffer(&self.flux, 0, Some(heads * 4));
            let mut pass = enc.begin_compute_pass(&ComputePassDescriptor {
                timestamp_writes: self.profile.as_ref().map(|p| p.timestamps(self.samples, 0)),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines.caustics);
            pass.set_bind_group(0, self.photon_group.as_ref().unwrap(), &[]);
            pass.dispatch_workgroups(rays / GROUP_SIZE, 1, 1);
        }
        if self.samples % 2 == 1
            && let (Some(pipeline), Some((bindings, counters))) =
                (&self.pipelines.classify, classify)
        {
            enc.clear_buffer(counters, 0, None);
            let mut pass = enc.begin_compute_pass(&ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bindings, &[]);
            pass.dispatch_workgroups(w.div_ceil(ORDER_TILE), h.div_ceil(ORDER_TILE), 1);
        }
        {
            let walks = self.walks.as_ref().zip(self.walk_groups.as_ref());
            if let Some((walks, _)) = walks {
                enc.clear_buffer(&walks.queue, 0, Some(4));
            }
            let camera_height = self.profile.as_ref().map_or(TILE_HEIGHT, |p| p.height);
            let rows = h.div_ceil(camera_height);
            let band = rows.div_ceil(self.camera_bands);
            let is_sparse = self.reuse.is_sparse() && self.samples >= 2;
            let columns = if is_sparse { w.div_ceil(2) } else { *w };
            let (pipeline, bindings) = match walks {
                Some((walks, _)) => (&walks.start, &group[0]),
                None => (&self.pipelines.main, &group[self.samples as usize % 2]),
            };
            for first in (0..rows).step_by(band as usize) {
                if first > 0 {
                    // Some drivers serialize independent queues behind long dispatches.
                    // Keep only one band outstanding so presentation can run between them.
                    self.gpu.queue.submit([enc.finish()]);
                    self.wait_for_scene();
                    self.gpu.queue.write_buffer(
                        &self.params,
                        (BAND_OFFSET * 4) as u64,
                        bytemuck::bytes_of(&(first * camera_height)),
                    );
                    enc = self.gpu.device.create_command_encoder(&Default::default());
                }
                let mut pass = enc.begin_compute_pass(&ComputePassDescriptor {
                    timestamp_writes: self.profile.as_ref().map(|p| p.timestamps(self.samples, 2)),
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bindings, &[]);
                pass.dispatch_workgroups(columns.div_ceil(TILE_WIDTH), band.min(rows - first), 1);
                if first + band < rows {
                    continue;
                }
                let Some((walks, groups)) = walks else { break };
                pass.set_pipeline(&walks.scatter);
                pass.set_bind_group(0, &groups.scatter, &[]);
                pass.dispatch_workgroups(MAX_WALKS.div_ceil(GROUP_SIZE), 1, 1);
                pass.set_pipeline(&walks.resume);
                pass.set_bind_group(0, &group[1], &[]);
                pass.dispatch_workgroups(MAX_WALKS.div_ceil(GROUP_SIZE), 1, 1);
                if moving && self.samples == 0 {
                    pass.set_pipeline(&walks.rebalance);
                    pass.set_bind_group(0, &groups.rebalance, &[]);
                    pass.dispatch_workgroups(w.div_ceil(ORDER_TILE), h.div_ceil(ORDER_TILE), 1);
                }
            }
        }
        if is_displayed {
            if let Some(filter) = &self.output.as_ref().unwrap().filter {
                filter.encode(&mut enc, self.samples + 1, [*w, *h]);
            }
            self.mapping.encode(
                &self.gpu.queue,
                &mut enc,
                s,
                [*w, *h],
                false,
                self.profile.as_ref().map(|p| p.timestamps(self.samples, 4)),
            );
        }
        self.gpu.queue.submit([enc.finish()]);
        self.samples += 1;
        self.profile_sample(data[42] > 0.);
    }
}

#[test]
fn split_keeps_dense_shape_queries_and_compute_fallback() {
    for (hardware, count, split, expected) in [
        (true, 0, true, Traversal::Hybrid),
        (true, SHAPE_QUERY_THRESHOLD - 1, true, Traversal::Hybrid),
        (true, SHAPE_QUERY_THRESHOLD, true, Traversal::Scene),
        (false, SHAPE_QUERY_THRESHOLD, true, Traversal::Compute),
        (true, 0, false, Traversal::Figures),
    ] {
        assert!(Traversal::select(hardware, count, split) == expected);
    }
}

#[test]
fn guided_storage_follows_transport_reservoirs() {
    for (mode, offset) in [
        (Reuse::Off, 0),
        (Reuse::Path, 1),
        (Reuse::Bidirectional, 1),
        (Reuse::Enhanced, 6),
        (Reuse::Unified, 0),
    ] {
        let guided = mode.guided();
        assert!(guided.is_guided());
        assert_eq!(guided.guide_offset(), offset);
        assert_eq!(guided.is_bidirectional(), mode.is_bidirectional());
        assert_eq!(guided.is_enhanced(), mode.is_enhanced());
    }
}
