use super::*;
use util::DeviceExt;

const SIDE: usize = 1024;
const COUNT: usize = SIDE * SIDE;
const ROUNDS: usize = 15;
type Ray = [[f32; 4]; 2];
type Error = Box<dyn std::error::Error>;

pub fn check(r: &mut Renderer) -> Result<(), Error> {
    let hw = r.hardware.as_mut().ok_or("Requires Vulkan ray queries")?;
    let mut slot = [0.; 12];
    slot[3] = 1.;
    hw.prepare(&r.gpu, &r.mannequin, &slot, &[true], &[]);
    let records = r.rigs[&Figure::Local(0)].records();
    let mut vertices = Vec::<[f32; 3]>::new();
    let mut i = 0;
    while i < records.len() {
        let count = records[i + 1][3] as usize;
        i += 2;
        for _ in 0..count * 3 {
            vertices.push(records[i][..3].try_into()?);
            i += 2;
        }
    }
    println!(
        "{} BodyChan {} triangles, {COUNT} rays, {ROUNDS} warm dispatches per median",
        r.gpu.adapter.get_info().name,
        vertices.len() / 3
    );
    let device = &r.gpu.device;
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(include_str!("trace.wgsl").into()),
    });
    let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("trace"),
        compilation_options: Default::default(),
        cache: None,
    });
    let output = device.create_buffer(&BufferDescriptor {
        label: None,
        size: COUNT as u64 * 4,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let world = &r.hardware.as_ref().unwrap().tlas;
    let mut baseline: Option<Vec<f32>> = None;
    for (name, stride) in [("Camera", 1), ("Shuffled", 648_171)] {
        // An odd stride permutes all indices in a power-of-two image.
        let rays: Vec<Ray> = (0..COUNT)
            .map(|i| {
                let n = (i * stride) % COUNT;
                let coord = |x: usize| ((x as f32 + 0.5) / SIDE as f32 - 0.5) * 2.;
                let dir = glam::Vec3::new(coord(n % SIDE), coord(n / SIDE), -3.).normalize();
                [[0., 0.8, 3., 0.], dir.extend(0.).to_array()]
            })
            .collect();
        let input = device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&rays),
            usage: BufferUsages::STORAGE,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: world.as_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: input.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let mut times = [0.; ROUNDS];
        for step in 0..=ROUNDS {
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(COUNT as u32 / 64, 1, 1);
            }
            let command = encoder.finish();
            let start = std::time::Instant::now();
            r.gpu.queue.submit([command]);
            device.poll(PollType::wait_indefinitely())?;
            if step > 0 {
                times[step - 1] = start.elapsed().as_secs_f64() * 1000.;
            }
        }
        times.sort_by(f64::total_cmp);
        let result = r.map_pixels(&output)?;
        let distances: &[f32] = bytemuck::cast_slice(&result);
        let hits = distances.iter().filter(|&&t| t > 0.).count();
        if hits == 0 || hits == COUNT || distances.iter().any(|t| !(0.0..=100.).contains(t)) {
            return Err("Invalid Vulkan ray distances".into());
        }
        if let Some(camera) = &baseline {
            if distances
                .iter()
                .enumerate()
                .any(|(i, &t)| t != camera[(i * stride) % COUNT])
            {
                return Err("Ray order changed Vulkan distances".into());
            }
        } else {
            baseline = Some(distances.to_vec());
        }
        println!("{name} Vulkan {:.3} ms, {hits} hits", times[ROUNDS / 2]);
        #[cfg(windows)]
        {
            if !crate::optix::available(r) {
                return Err("Requires an NVIDIA adapter".into());
            }
            compare(&vertices, &rays, distances)?;
        }
    }
    #[cfg(not(windows))]
    println!("Vulkan reference only. OptiX tracing requires Windows.");
    Ok(())
}

#[cfg(windows)]
fn compare(vertices: &[[f32; 3]], rays: &[Ray], reference: &[f32]) -> Result<(), Error> {
    unsafe extern "C" {
        fn trace_mesh(
            ptx: *const u8,
            length: usize,
            vertices: *const f32,
            vertex_count: u32,
            rays: *const f32,
            count: u32,
            distances: *mut f32,
            timings: *mut f64,
            rounds: u32,
        ) -> i32;
    }
    let ptx = include_bytes!(concat!(env!("OUT_DIR"), "/trace.ptx"));
    let mut distances = vec![f32::NAN; rays.len()];
    let mut times = [0.; ROUNDS];
    // Both packed slices stay live through the synchronous launch and copy-back.
    let code = unsafe {
        trace_mesh(
            ptx.as_ptr(),
            ptx.len(),
            vertices.as_ptr().cast(),
            vertices.len().try_into()?,
            rays.as_ptr().cast(),
            rays.len().try_into()?,
            distances.as_mut_ptr(),
            times.as_mut_ptr(),
            ROUNDS as u32,
        )
    };
    if code != 0 {
        return Err(format!("OptiX trace failed ({code})").into());
    }
    times.sort_by(f64::total_cmp);
    let differences = distances
        .iter()
        .zip(reference)
        .filter(|(a, b)| !a.is_finite() || (**a == 0.) != (**b == 0.) || (**a - **b).abs() > 0.0001)
        .count();
    println!(
        "OptiX {:.3} ms, {differences} hit or distance disagreements (>0.1 mm)",
        times[ROUNDS / 2]
    );
    if differences > 0 {
        return Err("OptiX ray mismatch".into());
    }
    Ok(())
}
