use crate::{renderer::Renderer, scene::Scene};
use eframe::egui;
use std::time::Instant;

const WARMUP: usize = 30;
const FRAMES: usize = 180;
const RUN: usize = WARMUP + FRAMES;

fn frame(index: usize, mask: &crate::lighting::Stencil) -> Scene {
    let mut s = Scene {
        figures: vec![crate::scene::Mannequin::new("BodyKun")],
        is_study: true,
        is_optical: index >= RUN,
        ..Default::default()
    };
    let target = 0.45 * ((index % RUN) as f32 * std::f32::consts::TAU / 90.).cos();
    let lamp = &mut s.lighting.lamps[0];
    lamp.position.x = target * 2.275;
    if let crate::lighting::Emitter::Spot { stencil, .. } = &mut lamp.emitter {
        *stencil = Some(mask.clone());
    }
    s
}

fn report(times: &mut [f64], is_optical: bool, mode: &str) {
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "{mode} optics={is_optical} mean {mean:.3} ms, p95 {:.3} ms, {:.1} FPS",
        times[(times.len() * 95).div_ceil(100) - 1],
        1000. / mean
    );
}

#[derive(Default)]
pub struct Benchmark {
    index: usize,
    mask: Option<crate::lighting::Stencil>,
    start: Option<Instant>,
    times: Vec<f64>,
}
impl Benchmark {
    pub fn show(&mut self, ui: &mut egui::Ui, r: &mut Renderer) {
        let mask = self.mask.get_or_insert_with(|| {
            crate::lighting::Stencil::new(
                "Stripes".into(),
                (0..65536).map(|i| ((i / 4096) % 2) as f32).collect(),
            )
        });
        if self.index == 0 {
            println!(
                "{:?} / BodyKun / 1920x1080 target, 960x540 internal / {}",
                r.gpu.adapter.get_info(),
                if r.is_hardware_enabled() {
                    "Vulkan ray queries"
                } else {
                    "compute BVH"
                },
            );
            for offset in [0, RUN] {
                for i in 0..RUN {
                    let start = Instant::now();
                    r.render(
                        &frame(i + offset, mask),
                        &crate::shapes::STUDY,
                        [1920, 1080],
                        true,
                    );
                    assert_eq!(r.samples, 1, "moving spotlight retained old samples");
                    r.gpu
                        .device
                        .poll(eframe::wgpu::PollType::wait_indefinitely())
                        .unwrap();
                    if i >= WARMUP {
                        self.times.push(start.elapsed().as_secs_f64() * 1000.);
                    }
                }
                report(&mut self.times, offset > 0, "render");
                self.times.clear();
            }
        }
        if let Some(start) = self.start.replace(Instant::now()) {
            let previous = self.index - 1;
            if previous % RUN >= WARMUP {
                self.times.push(start.elapsed().as_secs_f64() * 1000.);
            }
            if self.index.is_multiple_of(RUN) {
                report(&mut self.times, previous >= RUN, "window");
                self.times.clear();
            }
        }
        if self.index >= 2 * RUN {
            self.start = None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let id = r.render(
            &frame(self.index, mask),
            &crate::shapes::STUDY,
            [1920, 1080],
            true,
        );
        let pixels = ui.ctx().pixels_per_point();
        let rect =
            egui::Rect::from_center_size(ui.max_rect().center(), egui::vec2(1920., 1080.) / pixels);
        if self.index == WARMUP {
            println!(
                "Available window pixels {:?}",
                ui.max_rect().size() * pixels
            );
        }
        ui.painter().image(
            id,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        self.index += 1;
        ui.ctx().request_repaint();
    }
}

#[test]
fn both_passes_use_the_same_bodykun_pose() {
    let mask = crate::lighting::Stencil::new("Test".into(), vec![1.; crate::lighting::MASK_PIXELS]);
    for (index, is_optical) in [(0, false), (RUN, true)] {
        let scene = frame(index, &mask);
        assert_eq!(scene.is_optical, is_optical);
        assert!(scene.figures == [crate::scene::Mannequin::new("BodyKun")]);
    }
}
