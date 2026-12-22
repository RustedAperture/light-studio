use super::*;
use std::hash::Hasher;
use std::time::Instant;

const SAMPLES: u32 = 128;
const WARMUP: u32 = 16;
const STAMPS: u32 = 6;

pub(super) struct Profile {
    pub(super) height: u32,
    queries: QuerySet,
    started: Option<Instant>,
    completed: u32,
    has_photons: bool,
}

impl Profile {
    pub(super) fn timestamps(&self, sample: u32, offset: u32) -> ComputePassTimestampWrites<'_> {
        let start = sample * STAMPS + offset;
        ComputePassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(start),
            end_of_pass_write_index: Some(start + 1),
        }
    }

    fn timings(&self, gpu: &RenderState) -> Result<[f64; 3], Box<dyn std::error::Error>> {
        let d = &gpu.device;
        let size = u64::from(STAMPS * SAMPLES) * 8;
        let buffer = |usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolve = buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
        let readback = buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ);
        let mut encoder = d.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, 0..STAMPS * SAMPLES, &resolve, 0);
        encoder.copy_buffer_to_buffer(&resolve, 0, &readback, 0, size);
        gpu.queue.submit([encoder.finish()]);
        let data = Renderer::map_read(d, &readback)?;
        let ticks = bytemuck::cast_slice::<_, [u64; 6]>(&data);
        averages(ticks, self.has_photons, gpu.queue.get_timestamp_period())
            .ok_or_else(|| "Invalid GPU timestamp".into())
    }
}

fn averages(ticks: &[[u64; 6]], has_photons: bool, period: f32) -> Option<[f64; 3]> {
    let mut ms = [0.; 3];
    if ticks.is_empty() {
        return None;
    }
    for row in ticks {
        for (i, pair) in row.as_chunks::<2>().0.iter().enumerate() {
            if i > 0 || has_photons {
                ms[i] += pair[1].checked_sub(pair[0])? as f64 * f64::from(period)
                    / 1e6
                    / ticks.len() as f64;
            }
        }
    }
    Some(ms)
}

impl Renderer {
    pub fn profile_still(&mut self, threads: u32) -> Result<(), String> {
        if !self
            .gpu
            .device
            .features()
            .contains(Features::TIMESTAMP_QUERY)
        {
            return Err("This adapter does not expose GPU timestamps.".into());
        }
        let height = match threads {
            32 | 64 => threads / TILE_WIDTH,
            _ => return Err("Choose 32 or 64 camera threads.".into()),
        };
        let d = &self.gpu.device;
        if height != TILE_HEIGHT {
            self.pipelines.main =
                Pipelines::compiler(d, self.is_hardware_enabled(), self.reuse, false, height)(
                    "main",
                );
        }
        self.profile = Some(Profile {
            height,
            queries: d.create_query_set(&QuerySetDescriptor {
                label: Some("Stationary profile"),
                ty: QueryType::Timestamp,
                count: SAMPLES * STAMPS,
            }),
            started: None,
            completed: 0,
            has_photons: false,
        });
        Ok(())
    }

    pub(super) fn profile_frame(&mut self, moving: bool, s: &Scene) {
        let Some(p) = self.profile.as_mut() else {
            return;
        };
        assert!(
            !moving && s.samples == SAMPLES && self.reuse == Reuse::Off,
            "Profiling requires a fixed view, 128 samples and reuse off"
        );
        if p.started.is_none() {
            p.completed += 1;
            assert!(
                p.completed <= WARMUP * 4,
                "Viewport did not settle during warmup"
            );
        }
        if p.started.is_none() && self.samples == WARMUP {
            self.gpu.device.poll(PollType::wait_indefinitely()).unwrap();
            self.last = None;
            self.samples = 0;
            p.completed = 0;
            p.started = Some(Instant::now());
        }
    }

    pub(super) fn profile_sample(&mut self, has_photons: bool) {
        let Some(p) = self.profile.as_mut() else {
            return;
        };
        let Some(start) = p.started else { return };
        p.completed += 1;
        assert_eq!(
            self.samples, p.completed,
            "Scene or viewport changed during profile"
        );
        if p.completed == 1 {
            p.has_photons = has_photons;
        }
        assert_eq!(p.has_photons, has_photons);
        if p.completed != SAMPLES {
            return;
        }
        self.gpu.device.poll(PollType::wait_indefinitely()).unwrap();
        let seconds = start.elapsed().as_secs_f64();
        let [photon, camera, display] = p.timings(&self.gpu).unwrap();
        let threads = p.height * TILE_WIDTH;
        let info = self.gpu.adapter.get_info();
        let size = self.output.as_ref().unwrap().2;
        let scene = &self.last.as_ref().unwrap().0;
        let raw = self.read_linear().unwrap();
        assert_eq!(raw.len(), size[0] as usize * size[1] as usize);
        assert!(
            raw.iter()
                .all(|v| v[3] == SAMPLES as f32 && v.iter().all(|x| x.is_finite()))
        );
        let mut hash = std::hash::DefaultHasher::new();
        hash.write(bytemuck::cast_slice(&raw));
        println!(
            "STILL {}",
            serde_json::json!({
                "gpu":info.name,"driver":info.driver,"driver_info":info.driver_info,"api":format!("{:?}",info.backend),
                "hardware":self.is_hardware_enabled(),"queued":self.walk_groups.is_some(),"threads":threads,"size":size,"warmup":WARMUP,"samples":SAMPLES,
                "depth":scene.depth,"figures":scene.figures.len(),"lamps":scene.lighting.lamps.len(),"shapes":self.uploaded.len(),
                "seconds":seconds,"spp_per_second":f64::from(SAMPLES)/seconds,"photon_ms":photon,"camera_ms":camera,"display_ms":display,
                "other_ms":seconds*1000./f64::from(SAMPLES)-photon-camera-display,"raw_fingerprint":format!("{:016x}",hash.finish())
            })
        );
        std::process::exit(0)
    }
}

#[test]
fn averages_passes_with_optional_photons_and_rejects_reversed_timestamps() {
    let rows = [[10, 20, 20, 40, 40, 45], [50, 70, 70, 100, 100, 105]];
    assert_eq!(averages(&rows, true, 1_000_000.), Some([15., 25., 5.]));
    assert_eq!(averages(&rows, false, 1_000_000.), Some([0., 25., 5.]));
    assert_eq!(averages(&[[0, 0, 2, 1, 0, 1]], false, 1.), None);
}
