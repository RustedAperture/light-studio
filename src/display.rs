use wgpu::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ToneCurve {
    #[default]
    Reinhard,
    Linear,
    Filmic,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    pub stops: f32,
    pub kelvin: f32,
    pub tint: f32,
    pub curve: ToneCurve,
    pub is_auto: bool,
    pub is_clipping_visible: bool,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            stops: 0.,
            kelvin: 6500.,
            tint: 0.,
            curve: ToneCurve::Reinhard,
            is_auto: false,
            is_clipping_visible: false,
        }
    }
}
impl Display {
    pub fn is_valid(self) -> bool {
        (-32.0..=32.).contains(&self.stops)
            && (2000.0..=12000.).contains(&self.kelvin)
            && (-1.0..=1.).contains(&self.tint)
    }
    fn parameters(self, grey: bool) -> [f32; 8] {
        let daylight = crate::lighting::Source::new(1., 6500.).tint();
        let illuminant = crate::lighting::Source::new(1., self.kelvin).tint();
        let mut gain = daylight / illuminant;
        gain.y *= (-self.tint).exp2();
        gain *= self.stops.exp2() / gain.dot(crate::lighting::LUMA);
        [
            gain.x,
            gain.y,
            gain.z,
            self.curve as u8 as f32,
            grey.into(),
            self.is_auto.into(),
            self.is_clipping_visible.into(),
            0.,
        ]
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Denoiser {
    Off,
    Spatial,
    Optix,
}

pub struct Mapping {
    pub is_denoised: bool,
    meter: ComputePipeline,
    map: ComputePipeline,
    params: Buffer,
    adjustment: Buffer,
    groups: Option<[BindGroup; 2]>,
}

impl Mapping {
    pub fn new(d: &Device) -> Self {
        let module = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Camera display"),
            source: ShaderSource::Wgsl(include_str!("display.wgsl").into()),
        });
        let pipeline = |name| {
            d.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let buffer = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            is_denoised: false,
            meter: pipeline("meter"),
            map: pipeline("display"),
            params: buffer(32, BufferUsages::UNIFORM | BufferUsages::COPY_DST),
            adjustment: buffer(4, BufferUsages::STORAGE),
            groups: None,
        }
    }
    pub fn bind(&mut self, d: &Device, view: &TextureView, history: &Buffer) {
        self.groups = Some([&self.meter, &self.map].map(|pipeline| {
            d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: self.params.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(view),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: history.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 3,
                        resource: self.adjustment.as_entire_binding(),
                    },
                ],
            })
        }));
    }
    pub fn encode(
        &self,
        q: &Queue,
        encoder: &mut CommandEncoder,
        s: &crate::scene::Scene,
        [w, h]: [u32; 2],
        is_export: bool,
        timestamp_writes: Option<ComputePassTimestampWrites<'_>>,
    ) {
        let mut settings = s.display;
        settings.is_clipping_visible &= !is_export;
        let mut params = settings.parameters(s.is_greyscale);
        params[7] = f32::from(self.is_denoised && !is_export);
        q.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        let groups = self.groups.as_ref().unwrap();
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            timestamp_writes,
            ..Default::default()
        });
        if settings.is_auto {
            pass.set_pipeline(&self.meter);
            pass.set_bind_group(0, &groups[0], &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        pass.set_pipeline(&self.map);
        pass.set_bind_group(0, &groups[1], &[]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }
}

#[test]
fn manual_stops_preserve_neutral_white() {
    for (stops, gain) in [(-1., 0.5), (0., 1.), (1., 2.)] {
        let settings = Display {
            stops,
            ..Default::default()
        };
        assert_eq!(&settings.parameters(false)[..3], &[gain; 3]);
    }
}
