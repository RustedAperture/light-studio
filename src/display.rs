use serde::{Deserialize, Serialize};
use wgpu::*;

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
    pub auto_stops: f32,
    pub shutter_seconds: f32,
    pub iso: f32,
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
            auto_stops: 0.,
            shutter_seconds: Self::REFERENCE_SECONDS,
            iso: 100.,
            kelvin: 6500.,
            tint: 0.,
            curve: ToneCurve::Reinhard,
            is_auto: false,
            is_clipping_visible: false,
        }
    }
}
impl Display {
    // The old unit gain at ISO 100 and f/4 corresponds to 1.2 × 4² seconds.
    const REFERENCE_SECONDS: f32 = 19.2;
    pub const DAYLIGHT_SECONDS: f32 = 1. / 1000.;
    pub const SHUTTER_RANGE: [f32; 2] = [1. / 32000., 30.];

    pub fn compensation(&mut self) -> &mut f32 {
        if self.is_auto {
            &mut self.auto_stops
        } else {
            &mut self.stops
        }
    }

    pub fn is_valid(self) -> bool {
        (1.0..=204800.).contains(&self.iso)
            && (-32.0..=32.).contains(&self.stops)
            && (-32.0..=32.).contains(&self.auto_stops)
            && (Self::SHUTTER_RANGE[0]..=Self::SHUTTER_RANGE[1]).contains(&self.shutter_seconds)
            && (2000.0..=12000.).contains(&self.kelvin)
            && (-1.0..=1.).contains(&self.tint)
    }
    fn exposure_gain(self, aperture: f32) -> f32 {
        // Metering already compensates both ISO and aperture on the unscaled HDR buffer.
        if self.is_auto {
            return self.auto_stops.exp2();
        }
        self.stops.exp2()
            * (self.shutter_seconds / Self::REFERENCE_SECONDS)
            * (self.iso / 100.)
            * (4. / aperture).powi(2)
    }
    fn parameters(self, grey: bool, aperture: f32) -> [f32; 8] {
        let daylight = crate::lighting::Source::new(1., 6500.).tint();
        let illuminant = crate::lighting::Source::new(1., self.kelvin).tint();
        let mut gain = daylight / illuminant;
        gain.y *= (-self.tint).exp2();
        gain *= self.exposure_gain(aperture) / gain.dot(crate::lighting::LUMA);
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
    #[cfg(feature = "native")]
    Guided,
    Optix,
}

pub struct Mapping {
    pub is_denoised: bool,
    pub(crate) meter_hits: TextureView,
    meter: ComputePipeline,
    map: ComputePipeline,
    params: Buffer,
    adjustment: Buffer,
    groups: Option<[BindGroup; 2]>,
    raw: Option<[BindGroup; 2]>,
}

impl Mapping {
    pub(crate) fn meter_texture(d: &Device) -> TextureView {
        d.create_texture(&TextureDescriptor {
            label: Some("Meter surface hits"),
            size: Extent3d {
                width: 16,
                height: 16,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R32Uint,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING
                | TextureUsages::COPY_SRC
                | TextureUsages::COPY_DST,
            view_formats: &[],
        })
        .create_view(&Default::default())
    }
    pub fn new(d: &Device, is_linear_check: bool) -> Self {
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
                compilation_options: PipelineCompilationOptions {
                    constants: &[("check_linear", f64::from(is_linear_check))],
                    ..Default::default()
                },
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
            meter_hits: Self::meter_texture(d),
            meter: pipeline("meter"),
            map: pipeline("display"),
            params: buffer(32, BufferUsages::UNIFORM | BufferUsages::COPY_DST),
            adjustment: buffer(4, BufferUsages::STORAGE),
            groups: None,
            raw: None,
        }
    }
    pub fn bind(&mut self, d: &Device, view: &TextureView, history: &Buffer) {
        self.raw = None;
        let entries = [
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
            BindGroupEntry {
                binding: 4,
                resource: BindingResource::TextureView(&self.meter_hits),
            },
        ];
        let bind = |pipeline: &ComputePipeline, entries: &[BindGroupEntry]| {
            d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            })
        };
        self.groups = Some([bind(&self.meter, &entries), bind(&self.map, &entries[..4])]);
    }
    pub fn bind_filtered(&mut self, d: &Device, view: &TextureView, filtered: &Buffer) {
        let raw = self.groups.take();
        self.bind(d, view, filtered);
        self.raw = raw;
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
        let mut params =
            settings.parameters(s.is_greyscale, s.camera.lens.map_or(4., |l| l.aperture));
        params[7] = f32::from(self.is_denoised && !is_export);
        q.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        let groups = if is_export {
            self.raw.as_ref().or(self.groups.as_ref())
        } else {
            self.groups.as_ref()
        }
        .unwrap();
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
        assert_eq!(&settings.parameters(false, 4.)[..3], &[gain; 3]);
    }
}

#[test]
fn physical_camera_exposure() {
    for aperture in [2., 4., 8.] {
        for ev in [-1., 0., 1. / 3., 1.] {
            let d = Display {
                is_auto: true,
                auto_stops: ev,
                shutter_seconds: 1. / 1000.,
                ..Default::default()
            };
            assert!((d.exposure_gain(aperture) - ev.exp2()).abs() < 1e-6);
        }
    }
    for (iso, aperture, gain) in [(100., 4., 1.), (200., 4., 2.), (400., 8., 1.)] {
        let d = Display {
            iso,
            is_auto: false,
            ..Default::default()
        };
        assert_eq!(d.exposure_gain(aperture), gain);
    }
}

#[test]
fn shutter_time_scales_manual_exposure() {
    for (seconds, aperture, expected) in [
        (1. / 1000., 4., 1. / 19200.),
        (1. / 500., 4., 1. / 9600.),
        (1. / 250., 8., 1. / 19200.),
    ] {
        let d = Display {
            shutter_seconds: seconds,
            ..Default::default()
        };
        assert!((d.exposure_gain(aperture) / expected - 1.).abs() < 1e-6);
    }
}
