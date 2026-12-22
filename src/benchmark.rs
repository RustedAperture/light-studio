use crate::{renderer::Renderer, scene::Scene};
use eframe::egui;
use std::time::Instant;

const WARMUP: usize = 30;
const FRAMES: usize = 180;
const RUN: usize = WARMUP + FRAMES;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Case {
    Matte,
    Optics,
    Frosted,
}
const CASES: [Case; 3] = [Case::Matte, Case::Optics, Case::Frosted];

fn frame(index: usize, mask: &crate::lighting::Stencil) -> Scene {
    let mut s = Scene {
        figures: vec![crate::scene::Mannequin::new("BodyKun")],
        is_study: true,
        is_optical: CASES[index / RUN] == Case::Optics,
        ..Default::default()
    };
    if CASES[index / RUN] == Case::Frosted {
        s.figures[0].pose_mut().material = crate::material::Material {
            roughness: 0.42,
            translucency: 1.,
            tint_strength: 0.,
            ..crate::material::Material::new([1.; 3])
        };
    }
    let target = 0.45 * ((index % RUN) as f32 * std::f32::consts::TAU / 90.).cos();
    let lamp = &mut s.lighting.lamps[0];
    lamp.position.x = target * 2.275;
    if let crate::lighting::Emitter::Spot { stencil, .. } = &mut lamp.emitter {
        *stencil = Some(mask.clone());
    }
    s
}

fn report(times: &mut [f64], case: Case, mode: &str) {
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "{mode} scene={case:?} mean {mean:.3} ms, p95 {:.3} ms, {:.1} FPS",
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
        if self.index == 0 {
            self.measure(r);
        }
        let mask = self.mask.as_ref().unwrap();
        if let Some(start) = self.start.replace(Instant::now()) {
            let previous = self.index - 1;
            if previous % RUN >= WARMUP {
                self.times.push(start.elapsed().as_secs_f64() * 1000.);
            }
            if self.index.is_multiple_of(RUN) {
                report(&mut self.times, CASES[previous / RUN], "window");
                self.times.clear();
            }
        }
        if self.index >= CASES.len() * RUN {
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
fn benchmark_scenes_match_pose_and_light() {
    let mask = crate::lighting::Stencil::new("Test".into(), vec![1.; crate::lighting::MASK_PIXELS]);
    for (index, is_optical) in [(0, false), (RUN, true), (2 * RUN, false)] {
        let scene = frame(index, &mask);
        assert_eq!(scene.is_optical, is_optical);
        let mut expected = crate::scene::Mannequin::new("BodyKun");
        if index == 2 * RUN {
            expected.pose_mut().material = crate::material::Material {
                translucency: 1.,
                roughness: 0.42,
                tint_strength: 0.,
                ..crate::material::Material::new([1.; 3])
            };
        }
        assert!(scene.figures == [expected]);
        assert_eq!(
            scene.lighting.lamps[0].position,
            frame(0, &mask).lighting.lamps[0].position
        );
        assert_eq!(scene.preview([1920, 1080], true).0, [960, 540]);
    }
}

impl Benchmark {
    pub fn measure(&mut self, r: &mut Renderer) {
        let mask = self.mask.get_or_insert_with(|| {
            crate::lighting::Stencil::new(
                "Stripes".into(),
                (0..65536).map(|i| ((i / 4096) % 2) as f32).collect(),
            )
        });
        println!(
            "{:?} / BodyKun / 1920x1080 target, 960x540 internal / {}",
            r.gpu.adapter.get_info(),
            if r.is_hardware_enabled() {
                "Vulkan ray queries"
            } else {
                "compute BVH"
            },
        );
        for (pass, case) in CASES.into_iter().enumerate() {
            for i in 0..RUN {
                let start = Instant::now();
                r.render(
                    &frame(i + pass * RUN, mask),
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
            report(&mut self.times, case, "render");
            self.times.clear();
        }
    }
}
