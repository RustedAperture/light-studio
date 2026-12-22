use crate::{
    scene::MAX_FIGURES,
    shapes::{Kind, Shape},
};
use eframe::{
    egui_wgpu::{RenderState, WgpuSetup},
    wgpu::*,
};
use glam::Vec3;
use std::{collections::HashMap, sync::Arc};

pub fn configure(
    options: &mut eframe::NativeOptions,
    is_vulkan_required: bool,
    is_profiling: bool,
) {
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

struct Mesh {
    size: BlasTriangleGeometrySizeDescriptor,
    first_index: u32,
}
#[derive(Clone, PartialEq)]
struct Bounds {
    center: Vec3,
    axes: [Vec3; 3],
}

impl Bounds {
    fn new(s: &Shape) -> Self {
        let (u, v) = s.plane_axes();
        let half = match s.kind {
            Kind::Sphere => Vec3::splat(s.size.x * 0.5),
            Kind::Cylinder => Vec3::new(s.size.x, s.size.y, s.size.x) * 0.5,
            _ => s.size * 0.5,
        };
        // Enclose grazing hits and give zero-thickness planes a closed volume.
        let r =
            half + Vec3::splat(0.0001 + 8. * f32::EPSILON * (s.center.abs() + half).max_element());
        Self {
            center: s.center,
            axes: [u * r.x, v * r.y, u.cross(v) * r.z],
        }
    }

    fn triangles(&self) -> [[f32; 3]; 36] {
        let [x, y, z] = self.axes;
        let corner = |i: u8| {
            (self.center
                + if i & 1 == 0 { -x } else { x }
                + if i & 2 == 0 { -y } else { y }
                + if i & 4 == 0 { -z } else { z })
            .to_array()
        };
        [
            0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6,
            4, 1, 5, 7, 1, 7, 3,
        ]
        .map(corner)
    }
}

pub struct RayScene {
    pub tlas: Tlas,
    pub indices: Buffer,
    meshes: HashMap<u32, Mesh>,
    instances: Vec<(u32, u32, Blas)>,
    bounds: Vec<Bounds>,
    is_built: bool,
}

impl RayScene {
    pub fn new(device: &Device, data: &[u8]) -> Option<Self> {
        if !device.features().contains(Features::EXPERIMENTAL_RAY_QUERY) {
            return None;
        }
        // BVH records interleave bounds with triangles. Only index the three
        // position records in each triangle, leaving the normals for shading.
        let word = |index: usize| {
            f32::from_le_bytes(data[index * 16 + 12..index * 16 + 16].try_into().unwrap()) as usize
        };
        let mut indices = Vec::<u32>::new();
        let mut meshes = HashMap::new();
        let mut start = 0;
        while start < data.len() / 16 {
            let end = word(start);
            let first_index = indices.len() as u32;
            let mut i = start;
            while i < end {
                let count = word(i + 1);
                i += 2;
                for _ in 0..count {
                    let j = (i - start) as u32;
                    indices.extend([j, j + 2, j + 4]);
                    i += 6;
                }
            }
            meshes.insert(
                start as u32,
                Mesh {
                    first_index,
                    size: BlasTriangleGeometrySizeDescriptor {
                        vertex_format: VertexFormat::Float32x3,
                        vertex_count: (end - start) as u32,
                        index_format: Some(IndexFormat::Uint32),
                        index_count: Some(indices.len() as u32 - first_index),
                        flags: AccelerationStructureGeometryFlags::OPAQUE,
                    },
                },
            );
            start = end;
        }
        let indices = util::DeviceExt::create_buffer_init(
            device,
            &util::BufferInitDescriptor {
                label: Some("Mannequin triangles"),
                contents: bytemuck::cast_slice(&indices),
                usage: BufferUsages::BLAS_INPUT | BufferUsages::STORAGE,
            },
        );
        let tlas = device.create_tlas(&CreateTlasDescriptor {
            label: Some("Scene"),
            max_instances: MAX_FIGURES as u32 + 1,
            flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: AccelerationStructureUpdateMode::Build,
        });
        Some(Self {
            tlas,
            indices,
            meshes,
            instances: vec![],
            bounds: vec![],
            is_built: false,
        })
    }

    pub fn prepare(
        &mut self,
        gpu: &RenderState,
        vertices: &Buffer,
        slots: &[f32],
        changed: &[bool],
        shapes: &[Shape],
    ) {
        let mut is_dirty = !self.is_built || slots.len() / 12 != self.instances.len();
        let create_encoder = || gpu.device.create_command_encoder(&Default::default());
        let mut commands = None;
        for (i, slot) in slots.as_chunks::<12>().0.iter().enumerate() {
            let root = slot[10] as u32;
            let base = root - slot[11] as u32;
            let mesh = &self.meshes[&base];
            let is_rebuild_needed = changed[i]
                || self
                    .instances
                    .get(i)
                    .is_none_or(|(b, r, _)| (*b, *r) != (base, root));
            if is_rebuild_needed {
                let blas = gpu.device.create_blas(
                    &CreateBlasDescriptor {
                        label: Some("Figure"),
                        flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
                        update_mode: AccelerationStructureUpdateMode::Build,
                    },
                    BlasGeometrySizeDescriptors::Triangles {
                        descriptors: vec![mesh.size.clone()],
                    },
                );
                commands
                    .get_or_insert_with(create_encoder)
                    .build_acceleration_structures(
                        [&BlasBuildEntry {
                            blas: &blas,
                            geometry: BlasGeometries::TriangleGeometries(vec![
                                BlasTriangleGeometry {
                                    size: &mesh.size,
                                    vertex_buffer: vertices,
                                    first_vertex: root,
                                    vertex_stride: 16,
                                    index_buffer: Some(&self.indices),
                                    first_index: Some(mesh.first_index),
                                    transform_buffer: None,
                                    transform_buffer_offset: None,
                                },
                            ]),
                        }],
                        [],
                    );
                if i == self.instances.len() {
                    self.instances.push((base, root, blas));
                } else {
                    self.instances[i] = (base, root, blas);
                }
            }
            let (x, y, z, s) = (slot[0], slot[1], slot[2], slot[3]);
            let transform = [s, 0., 0., x, 0., s, 0., y, 0., 0., s, z];
            if is_rebuild_needed
                || self.tlas[i]
                    .as_ref()
                    .is_none_or(|instance| instance.transform != transform)
            {
                self.tlas[i] = Some(TlasInstance::new(
                    &self.instances[i].2,
                    transform,
                    // TLAS order identifies the figure. Keep its BVH relocation
                    // intact for containment tests and store the triangle base here.
                    mesh.first_index / 3,
                    1,
                ));
                is_dirty = true;
            }
        }
        let count = slots.len() / 12;
        for i in count..self.instances.len() {
            self.tlas[i] = None;
        }
        self.instances.truncate(count);
        if !shapes
            .iter()
            .map(Bounds::new)
            .eq(self.bounds.iter().cloned())
        {
            self.bounds = shapes.iter().map(Bounds::new).collect();
            self.tlas[MAX_FIGURES] = if self.bounds.is_empty() {
                None
            } else {
                let vertices: Vec<_> = self.bounds.iter().flat_map(Bounds::triangles).collect();
                let buffer = util::DeviceExt::create_buffer_init(
                    &gpu.device,
                    &util::BufferInitDescriptor {
                        label: Some("Shape bounds"),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: BufferUsages::BLAS_INPUT,
                    },
                );
                let size = BlasTriangleGeometrySizeDescriptor {
                    vertex_format: VertexFormat::Float32x3,
                    vertex_count: vertices.len() as u32,
                    index_format: None,
                    index_count: None,
                    flags: AccelerationStructureGeometryFlags::empty(),
                };
                let blas = gpu.device.create_blas(
                    &CreateBlasDescriptor {
                        label: Some("Shape bounds"),
                        flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
                        update_mode: AccelerationStructureUpdateMode::Build,
                    },
                    BlasGeometrySizeDescriptors::Triangles {
                        descriptors: vec![size.clone()],
                    },
                );
                commands
                    .get_or_insert_with(create_encoder)
                    .build_acceleration_structures(
                        [&BlasBuildEntry {
                            blas: &blas,
                            geometry: BlasGeometries::TriangleGeometries(vec![
                                BlasTriangleGeometry {
                                    size: &size,
                                    vertex_buffer: &buffer,
                                    first_vertex: 0,
                                    vertex_stride: 12,
                                    index_buffer: None,
                                    first_index: None,
                                    transform_buffer: None,
                                    transform_buffer_offset: None,
                                },
                            ]),
                        }],
                        [],
                    );
                Some(TlasInstance::new(
                    &blas,
                    [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.],
                    0,
                    2,
                ))
            };
            is_dirty = true;
        }
        if is_dirty {
            let mut encoder = commands.unwrap_or_else(create_encoder);
            encoder.build_acceleration_structures([], [&self.tlas]);
            gpu.queue.submit([encoder.finish()]);
            self.is_built = true;
        }
    }
}
