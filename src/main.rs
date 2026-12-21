mod benchmark;
mod camera;
mod editor;
mod figures;
mod history;
mod light_ui;
mod lighting;
mod mask;
mod material;
mod models;
mod pose_ui;
mod project;
mod project_ui;
mod ray_query;
mod renderer;
mod rig;
mod scene;
mod shapes;
use eframe::egui::{self, Color32, RichText, vec2};
use renderer::Renderer;
use scene::{Mannequin, Scene};
const GOLD: Color32 = Color32::from_rgb(255, 191, 104);
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Stage,
    Lighting,
    Materials,
}

struct App {
    selected: usize,
    history: history::History,
    is_placing: bool,
    tab: Tab,
    files: project_ui::Files,
    r: Renderer,
    s: Scene,
    nav: camera::Navigation,
    export_message: String,
    editors: [editor::Editor; 2],
    lights: light_ui::LightEditor,
    capture: Option<String>,
    bench: Option<benchmark::Benchmark>,
}
fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args().collect();
    let is_benchmark = args.iter().any(|a| a == "--benchmark");
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_fullscreen(is_benchmark)
            .with_inner_size([1240., 760.])
            .with_min_inner_size([760., 520.]),
        ..Default::default()
    };
    let is_ray_query = args.iter().any(|a| a == "--ray-query");
    ray_query::configure(&mut options, is_ray_query);
    eframe::run_native(
        "Light Study",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx.set_zoom_factor(1.18);
            let gpu = cc.wgpu_render_state.clone().unwrap();
            let mut r = Renderer::new(gpu, is_ray_query);
            if is_ray_query && !r.is_hardware_available() {
                return Err(
                    "Vulkan ray queries unavailable. Start without --ray-query for compute.".into(),
                );
            }
            let bench = is_benchmark.then(benchmark::Benchmark::default);
            let capture = args
                .windows(2)
                .find(|w| w[0] == "--capture")
                .map(|w| w[1].clone());
            let mut s = Scene::default();
            let requested = args.windows(2).find(|w| w[0] == "--model").map(|w| &w[1]);
            let (model, id) = match requested {
                Some(name) => r
                    .models
                    .iter()
                    .find(|(label, _)| label.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("Unknown or unavailable model {name}."))?,
                None => &r.models[0],
            };
            let mut figure = Mannequin::new(model);
            let preset = pose_ui::PRESETS.iter().find(|(name, _)| {
                args.iter().any(|a| {
                    a.strip_prefix("--")
                        .is_some_and(|flag| flag.eq_ignore_ascii_case(name))
                })
            });
            if capture.is_some() && preset.is_none_or(|(name, _)| *name == "Wave") {
                s.is_study = true;
                s.is_optical = true;
            }
            if args.iter().any(|a| a == "--direct") {
                s.depth = 0;
            }
            if let Some(&(name, apply)) = preset {
                if let Some(rig) = r.rigs.get_mut(id) {
                    apply(rig);
                    *figure.pose_mut() = rig.pose();
                    rig.editing = name == "Wave";
                } else if name != "T-pose" {
                    return Err(format!("{name} requires a mannequin").into());
                }
            }
            s.figures.push(figure);
            let mut app = App {
                selected: 0,
                history: Default::default(),
                is_placing: false,
                tab: Tab::Stage,
                files: Default::default(),
                nav: Default::default(),
                export_message: String::new(),
                editors: [editor::Editor::default(), editor::Editor::study()],
                r,
                s,
                capture,
                bench,
                lights: Default::default(),
            };
            app.remember(None);
            if let Some(pair) = args.windows(2).find(|w| w[0] == "--project") {
                app.open_project(pair[1].clone().into())?;
            }
            if let Some(pair) = args.windows(2).find(|w| w[0] == "--mask") {
                app.tab = Tab::Lighting;
                app.lights.load(&mut app.s.lighting, pair[1].as_ref());
            }
            Ok(Box::new(app))
        }),
    )
}
impl App {
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(9., 12.);
        ui.spacing_mut().slider_width = 130.;
        ui.add_space(8.);
        ui.label(RichText::new("LIGHT  STUDY").size(21.).strong().color(GOLD));
        self.project_controls(ui);
        self.history_buttons(ui);
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.selectable_value(&mut self.tab, Tab::Stage, "Stage");
            ui.selectable_value(&mut self.tab, Tab::Lighting, "Lighting");
            ui.selectable_value(&mut self.tab, Tab::Materials, "Materials");
        });
        ui.separator();
        match self.tab {
            Tab::Stage => self.stage(ui),
            Tab::Lighting => self.lights.controls(ui, &mut self.s.lighting),
            Tab::Materials => {
                if self.s.is_figure_visible {
                    self.select_figure(ui);
                }
                let f = &mut self.s.figures[self.selected];
                self.editors[self.s.is_study as usize].materials(
                    ui,
                    &mut self.s.floor,
                    (self.s.is_figure_visible && f.is_visible)
                        .then_some(&mut f.pose_mut().material),
                );
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.s.is_greyscale, "Greyscale");
            ui.checkbox(&mut self.nav.is_clean, "Hide guides");
        });
        if ui
            .add_enabled(self.r.samples == 128, egui::Button::new("Export PNG"))
            .on_disabled_hover_text("Wait for 128 samples")
            .clicked()
        {
            self.export_message = match self.r.export() {
                Ok(path) => format!("Saved {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            };
        }
        if !self.export_message.is_empty() {
            ui.small(&self.export_message);
        }
        ui.separator();
        ui.strong("Rendering");
        let mut is_hardware = self.r.is_hardware_enabled();
        if ui
            .add_enabled(
                self.r.is_hardware_available(),
                egui::Checkbox::new(&mut is_hardware, "Hardware ray tracing"),
            )
            .on_hover_text(
                "Experimental Vulkan ray queries for mannequin meshes. Switch off to use compute.",
            )
            .changed()
        {
            self.r.set_hardware(is_hardware);
        }
        if !self.r.is_hardware_available() {
            ui.small("Vulkan ray queries unavailable. Using compute.");
        }
        ui.label("Diffuse bounces");
        ui.add(egui::Slider::new(&mut self.s.depth, 0..=8));
        ui.small("0 keeps reflections and glass");
    }
    fn stage(&mut self, ui: &mut egui::Ui) {
        self.nav.controls(ui, &mut self.s.camera);
        ui.separator();
        ui.strong("Scene");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.s.is_study, false, " Studio ");
            ui.selectable_value(&mut self.s.is_study, true, " Colour study ");
        });
        self.figure_controls(ui);
        self.editors[self.s.is_study as usize].controls(ui);
        ui.checkbox(&mut self.s.is_optical, "Mirror + glass");
        if self.s.is_optical {
            material::index_control(ui, &mut self.s.demo_ior);
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(bench) = &mut self.bench {
            bench.show(ui, &mut self.r);
            return;
        }
        self.begin_edit();
        if self.capture.is_none() {
            self.file_events(&ctx);
        }
        if let Some(path) = &self.capture
            && let Some(img) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            })
        {
            image::save_buffer(
                path,
                bytemuck::cast_slice(&img.pixels),
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        egui::Panel::left("tools")
            .exact_size(254.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(26, 29, 35))
                    .inner_margin(20),
            )
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                let rect = ui.max_rect();
                let h = rect.height().min(rect.width() / 1.49);
                let view =
                    egui::Rect::from_center_size(rect.center(), vec2(rect.width().min(2.4 * h), h));
                let mut moving =
                    !self.files.blocks_flight() && self.nav.input(&ctx, view, &mut self.s.camera);
                let camera = self.s.camera;
                let image_slot = ui.painter().add(egui::Shape::Noop);
                let editor = &mut self.editors[self.s.is_study as usize];
                let is_editable =
                    !self.files.is_busy() && !ctx.input(|i| i.pointer.secondary_down());
                if is_editable && self.tab == Tab::Materials {
                    editor.pick_material(ui, view, camera);
                } else if is_editable && !self.nav.is_clean {
                    let f = &mut self.s.figures[self.selected];
                    let is_visible =
                        self.s.is_figure_visible && f.is_visible && self.tab == Tab::Stage;
                    let rig = self.r.rig_for(&f.model);
                    if is_visible && self.is_placing {
                        let anchor = rig.map_or(glam::Vec3::Y, |r| {
                            r.restore(f.pose());
                            r.position(0)
                        }) * f.scale;
                        moving |= editor::move_figure(ui, view, camera, &mut f.position, anchor);
                    } else if self.tab == Tab::Stage {
                        moving |= editor.overlay(ui, view, camera);
                        if is_visible && let Some(rig) = rig {
                            rig.restore(f.pose());
                            moving |=
                                rig.overlay(ui, view, camera.relative_to(f.position, f.scale));
                            *f.pose_mut() = rig.pose();
                        }
                    }
                    moving |=
                        self.lights
                            .overlay(ui, view, camera, &mut self.s.lighting, &mut self.tab);
                }
                moving |= ctx.dragged_id().is_some() && ctx.input(|i| i.pointer.primary_down());
                let size = view.size() * ctx.pixels_per_point();
                let size = size / (size.x / 3840.).max(size.y / 2160.).max(1.);
                let id = self.r.render(
                    &self.s,
                    editor.shapes(),
                    [size.x as u32, size.y as u32],
                    moving,
                );
                let p = ui.painter();
                p.set(
                    image_slot,
                    egui::Shape::image(
                        id,
                        view,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    ),
                );
                if !self.nav.is_clean {
                    let label = if moving {
                        "Preview".into()
                    } else {
                        format!("{} / 128 samples", self.r.samples)
                    };
                    let foot = view.left_bottom() + vec2(18., -46.);
                    p.rect_filled(
                        egui::Rect::from_min_size(foot, vec2(390., 30.)),
                        6.,
                        Color32::from_black_alpha(175),
                    );
                    p.text(
                        foot + vec2(12., 15.),
                        egui::Align2::LEFT_CENTER,
                        format!("Hold right-click to look · WASD to fly    /    {label}"),
                        egui::FontId::proportional(14.),
                        Color32::WHITE,
                    );
                }
                if self.r.samples < 128 {
                    ctx.request_repaint();
                } else if self.capture.is_some() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                    ctx.request_repaint();
                }
            });
        self.end_edit(&ctx);
    }
}
