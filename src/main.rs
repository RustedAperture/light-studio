mod benchmark;
mod camera;
mod editor;
mod mask;
mod obj;
mod pose_ui;
mod renderer;
mod rig;
mod scene;
mod shapes;
use eframe::egui::{self, Color32, RichText, vec2};
use renderer::Renderer;
use scene::{Figure, Scene};
const GOLD: Color32 = Color32::from_rgb(255, 191, 104);
struct App {
    r: Renderer,
    s: Scene,
    nav: camera::Navigation,
    export_message: String,
    editors: [editor::Editor; 2],
    mask_name: String,
    error: String,
    capture: Option<String>,
    bench: Option<benchmark::Benchmark>,
}
fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args().collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240., 760.])
            .with_min_inner_size([760., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Light Study",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_zoom_factor(1.18);
            let mut r = Renderer::new(cc.wgpu_render_state.clone().unwrap());
            let bench = args
                .iter()
                .any(|a| a == "--benchmark")
                .then(benchmark::Benchmark::default);
            let capture = args
                .windows(2)
                .find(|w| w[0] == "--capture")
                .map(|w| w[1].clone());
            let mut s = Scene::default();
            let requested = args.windows(2).find(|w| w[0] == "--model").map(|w| &w[1]);
            if let Some(name) = requested {
                s.figure = r
                    .models
                    .iter()
                    .find(|(label, _)| label.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("No local model {name}: {:?}", r.import_errors))?
                    .1;
            } else if let Some((_, figure)) = r.models.first() {
                s.figure = *figure;
            }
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
                if let Some(rig) = r.rigs.get_mut(&s.figure) {
                    apply(rig);
                    rig.editing = name == "Wave";
                } else if name != "T-pose" {
                    return Err(format!("{name} requires a local mannequin").into());
                }
            }
            let mut app = App {
                nav: Default::default(),
                export_message: String::new(),
                editors: [editor::Editor::default(), editor::Editor::study()],
                r,
                s,
                capture,
                bench,
                error: String::new(),
                mask_name: String::new(),
            };
            if let Some(pair) = args.windows(2).find(|w| w[0] == "--mask") {
                app.load(pair[1].as_ref());
            }
            Ok(Box::new(app))
        }),
    )
}
impl App {
    fn load(&mut self, path: &std::path::Path) {
        let mut values = Vec::new();
        match std::fs::read(path)
            .map_err(image::ImageError::IoError)
            .and_then(|b| mask::import(&mut values, b))
        {
            Ok(()) => {
                self.r.mask(&values);
                self.mask_name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into();
                self.error.clear();
            }
            Err(_) => self.error = "Choose a valid PNG image.".into(),
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(9., 12.);
        ui.spacing_mut().slider_width = 130.;
        ui.add_space(8.);
        ui.label(RichText::new("LIGHT  STUDY").size(21.).strong().color(GOLD));
        ui.small("Lighting reference   /   01");
        ui.separator();
        self.nav
            .controls(ui, &mut self.s.camera, &mut self.s.is_greyscale);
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
        ui.strong("Scene");
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.s.is_study,
                false,
                if matches!(self.s.figure, Figure::Local(_)) {
                    " Studio "
                } else {
                    " T-pose "
                },
            );
            ui.selectable_value(&mut self.s.is_study, true, " Colour study ");
        });
        ui.checkbox(&mut self.s.is_figure_visible, "Mannequin");
        if self.s.is_figure_visible && !self.r.models.is_empty() {
            ui.horizontal(|ui| {
                for (name, model) in &self.r.models {
                    ui.selectable_value(&mut self.s.figure, *model, name);
                }
            });
        }
        for error in &self.r.import_errors {
            ui.colored_label(GOLD, error);
        }
        if self.s.is_figure_visible
            && let Some(rig) = self.r.rigs.get_mut(&self.s.figure)
        {
            rig.controls(ui);
        }
        self.editors[self.s.is_study as usize].controls(ui);
        ui.checkbox(&mut self.s.is_optical, "Mirror + glass");
        ui.separator();
        ui.strong("Light intensity");
        for (label, value) in [
            ("Spotlight", &mut self.s.spot),
            ("Sun", &mut self.s.sun),
            ("Sky", &mut self.s.sky),
        ] {
            ui.label(label);
            ui.add(egui::Slider::new(value, 0.0..=2.0).fixed_decimals(2));
        }
        ui.separator();
        ui.strong("Spotlight mask");
        if self.mask_name.is_empty() {
            ui.label("Drop a PNG onto the scene");
        } else {
            ui.label(&self.mask_name);
            if ui.button("Remove mask").clicked() {
                self.r.mask(&vec![1.; 65536]);
                self.mask_name.clear();
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        ui.separator();
        ui.strong("Diffuse bounces");
        ui.add(egui::Slider::new(&mut self.s.depth, 0..=8));
        ui.small("0 keeps reflections and glass");
        if ui.button("Reset scene").clicked() {
            if let Some(rig) = self.r.rigs.get_mut(&self.s.figure) {
                rig.reset_pose();
            }
            self.editors = [editor::Editor::default(), editor::Editor::study()];
            self.nav = Default::default();
            self.export_message.clear();
            self.s = Scene {
                figure: self.s.figure,
                ..Default::default()
            };
            self.mask_name.clear();
            self.error.clear();
            self.r.mask(&vec![1.; 65536]);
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
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.load(&path);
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
                let mut moving = self.nav.input(&ctx, view, &mut self.s.camera);
                let camera = self.s.camera;
                let image_slot = ui.painter().add(egui::Shape::Noop);
                let editor = &mut self.editors[self.s.is_study as usize];
                let guides = !self.nav.is_clean && !ctx.input(|i| i.pointer.secondary_down());
                if guides {
                    moving |= editor.overlay(ui, view, camera);
                    let light = glam::vec3(self.s.x * 2.275, 1.14 + (0.5 - self.s.y) * 2.275, 1.5);
                    if let Some((center, _)) = camera.project(view, light) {
                        let handle = ui
                            .interact(
                                egui::Rect::from_center_size(center, vec2(44., 44.))
                                    .intersect(view),
                                ui.id().with("spot"),
                                egui::Sense::drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::Grab);
                        if handle.dragged_by(egui::PointerButton::Primary)
                            && let Some(target) =
                                camera.light_plane(view, center + handle.drag_delta())
                        {
                            self.s.drag_spot(
                                (target.x - light.x) / 2.275,
                                (light.y - target.y) / 2.275,
                            );
                            moving = true;
                        }
                        let p = ui.painter().with_clip_rect(view);
                        p.circle_filled(center, 16., Color32::from_black_alpha(130));
                        p.circle_stroke(center, 16., (2., GOLD));
                        p.circle_filled(center, 6., GOLD);
                    }
                    if self.s.is_figure_visible
                        && let Some(rig) = self.r.rigs.get_mut(&self.s.figure)
                    {
                        moving |= rig.overlay(ui, view, camera);
                    }
                }
                moving |= ctx.dragged_id().is_some() && ctx.input(|i| i.pointer.primary_down());
                let size = view.size() * ctx.pixels_per_point();
                let size = size / (size.x / 3840.).max(size.y / 2160.).max(1.);
                let id = self.r.render(
                    self.s,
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
    }
}
