use super::*;

pub(super) struct Filter {
    stages: [(ComputePipeline, [BindGroup; 2]); 2],
    pub(super) result: Buffer,
    guides: [TextureView; 2],
}
impl Filter {
    pub(super) fn new(
        d: &Device,
        history: &Buffer,
        slots: &[TextureView; 2],
        offset: u32,
        is_glossy: bool,
    ) -> Self {
        let guides = slots.each_ref().map(|slot| {
            slot.texture().create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                base_array_layer: offset,
                array_layer_count: Some(3),
                ..Default::default()
            })
        });
        let [scratch, result] = [0, 1].map(|_| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size: history.size(),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let stages =
            [(1, history, &scratch), (2, &scratch, &result)].map(|(stride, input, dest)| {
                let module = d.create_shader_module(ShaderModuleDescriptor {
                    label: None,
                    source: ShaderSource::Wgsl(
                        format!(
                            "const STRIDE:i32={stride}; const GLOSSY:bool={is_glossy};\n{}",
                            include_str!("reconstruction.wgsl")
                        )
                        .into(),
                    ),
                });
                let pipeline = d.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: None,
                    layout: None,
                    module: &module,
                    entry_point: Some("filter_image"),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let bindings = guides.each_ref().map(|guide| {
                    d.create_bind_group(&BindGroupDescriptor {
                        label: None,
                        layout: &pipeline.get_bind_group_layout(0),
                        entries: &[
                            BindGroupEntry {
                                binding: 0,
                                resource: input.as_entire_binding(),
                            },
                            BindGroupEntry {
                                binding: 1,
                                resource: BindingResource::TextureView(guide),
                            },
                            BindGroupEntry {
                                binding: 2,
                                resource: dest.as_entire_binding(),
                            },
                        ],
                    })
                });
                (pipeline, bindings)
            });
        Self {
            stages,
            result,
            guides: slots.clone(),
        }
    }
    pub(super) fn encode(&self, enc: &mut CommandEncoder, samples: u32, [w, h]: [u32; 2]) {
        for (pipeline, bindings) in &self.stages {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bindings[samples as usize % 2], &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
    }
}
#[cfg(feature = "native")]
pub(crate) fn filter(
    r: &Renderer,
    is_glossy: bool,
) -> Result<(Vec<[f32; 4]>, f64), Box<dyn std::error::Error>> {
    let output = r.output.as_ref().ok_or("No output")?;
    let glossy = output.filter.as_ref().ok_or("Missing geometry")?;
    let d = &r.gpu.device;
    let variance;
    let filter = if is_glossy {
        glossy
    } else {
        variance = Filter::new(
            d,
            r.history.as_ref().unwrap(),
            &glossy.guides,
            r.reuse.guide_offset(),
            false,
        );
        &variance
    };
    let run = || {
        let mut enc = d.create_command_encoder(&Default::default());
        filter.encode(&mut enc, r.samples, output.size);
        r.gpu.queue.submit([enc.finish()]);
        r.wait_for_scene();
    };
    run();
    let mut times = [0.; 5];
    for t in &mut times {
        let start = std::time::Instant::now();
        run();
        *t = start.elapsed().as_secs_f64() * 1000.;
    }
    times.sort_by(f64::total_cmp);
    Ok((
        bytemuck::cast_slice(&r.map_pixels(&filter.result)?).to_vec(),
        times[2],
    ))
}

#[cfg(feature = "native")]
pub(crate) fn read_filtered(r: &Renderer) -> Result<Vec<[f32; 4]>, Box<dyn std::error::Error>> {
    let filter = r
        .output
        .as_ref()
        .and_then(|o| o.filter.as_ref())
        .ok_or("Missing viewport filter")?;
    Ok(bytemuck::cast_slice(&r.map_pixels(&filter.result)?).to_vec())
}
