use eframe::wgpu::*;

pub struct Albedo {
    view: TextureView,
    sampler: Sampler,
}
impl Albedo {
    pub fn new(d: &Device, q: &Queue, source: String) -> Self {
        let module = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Directional albedo"),
            source: ShaderSource::Wgsl((source + include_str!("albedo.wgsl")).into()),
        });
        let pipeline = d.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("integrate_albedo"),
            compilation_options: Default::default(),
            cache: None,
        });
        let size = Extent3d {
            width: 65,
            height: 33,
            depth_or_array_layers: 62,
        };
        let view = d
            .create_texture(&TextureDescriptor {
                label: Some("GGX escape fractions"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D3,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 13,
                resource: BindingResource::TextureView(&view),
            }],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(size.width, size.height, size.depth_or_array_layers);
        }
        q.submit([enc.finish()]);
        let sampler = d.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self { view, sampler }
    }
    pub fn bindings(&self) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: 11,
                resource: BindingResource::TextureView(&self.view),
            },
            BindGroupEntry {
                binding: 12,
                resource: BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}
