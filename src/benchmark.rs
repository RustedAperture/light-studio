use crate::{renderer::Renderer, scene::Scene};
use std::time::Instant;
pub fn run(r: &mut Renderer) {
    let info = r.gpu.adapter.get_info();
    println!("{info:?}");
    let mask: Vec<f32> = (0..65536).map(|i| ((i / 4096) % 2) as f32).collect();
    r.mask(&mask);
    for is_optical in [false, true] {
        let mut s = Scene {
            is_study: true,
            is_optical,
            ..Default::default()
        };
        let mut times = Vec::new();
        for i in 0..210 {
            let start = Instant::now();
            let target = 0.45 * (i as f32 * std::f32::consts::TAU / 90.).sin();
            s.drag_spot(target - s.x, 0.);
            r.render(s, [1920, 1080], true);
            r.gpu
                .device
                .poll(eframe::wgpu::PollType::wait_indefinitely())
                .unwrap();
            if i >= 30 {
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        println!(
            "optics={is_optical} 1920x1080 preview 960x540: mean {mean:.3} ms, p95 {:.3} ms, {:.1} FPS",
            times[170],
            1000. / mean
        );
    }
}
