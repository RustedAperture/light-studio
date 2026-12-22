use crate::{App, GOLD, Tab};
use eframe::egui::{self, Color32, Context, Ui, pos2, vec2};

pub(super) struct Windows {
    is_list_open: bool,
    is_editor_open: bool,
    is_project_open: bool,
    is_pinned: bool,
    is_object: bool,
    layout: u32,
    offset: egui::Vec2,
    compact_offset: egui::Vec2,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            is_list_open: true,
            is_editor_open: true,
            is_project_open: false,
            is_pinned: false,
            is_object: false,
            layout: 0,
            offset: egui::Vec2::ZERO,
            compact_offset: egui::Vec2::ZERO,
        }
    }
}

fn frame(ctx: &Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style())
        .fill(Color32::from_rgba_unmultiplied(33, 33, 36, 245))
        .stroke((1., Color32::from_white_alpha(26)))
        .corner_radius(11)
        .inner_margin(9)
}

fn icon(ui: &mut Ui, tab: Tab, active: bool, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(34., 34.), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, label));
    let p = ui.painter();
    let color = if active {
        GOLD
    } else {
        Color32::from_gray(225)
    };
    if active || response.hovered() {
        p.rect_filled(
            rect,
            6.,
            if active {
                Color32::from_rgb(96, 71, 45)
            } else {
                Color32::from_gray(63)
            },
        );
    }
    if active {
        p.rect_stroke(rect, 6., (1., GOLD), egui::StrokeKind::Inside);
    }
    let c = rect.center();
    let stroke = egui::Stroke::new(1.5_f32, color);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match tab {
        Tab::Stage => {
            line(&[
                (0., -10.),
                (9., -5.),
                (9., 5.),
                (0., 10.),
                (-9., 5.),
                (-9., -5.),
                (0., -10.),
            ]);
            line(&[(-9., -5.), (0., 0.), (9., -5.)]);
            line(&[(0., 0.), (0., 10.)]);
        }
        Tab::Lighting => {
            p.circle_stroke(c, 4.5, stroke);
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 7., c + d * 10.], stroke);
            }
        }
        Tab::Materials => {
            line(&[(-10., -4.), (0., -9.), (10., -4.), (0., 1.), (-10., -4.)]);
            for y in [0., 4.] {
                line(&[(-10., y), (0., y + 5.), (10., y)]);
            }
        }
        Tab::Camera => {
            line(&[
                (-10., -5.),
                (-5., -5.),
                (-3., -8.),
                (3., -8.),
                (5., -5.),
                (10., -5.),
                (10., 8.),
                (-10., 8.),
                (-10., -5.),
            ]);
            p.circle_stroke(c + vec2(0., 1.), 4., stroke);
        }
    }
    response.on_hover_text(label).clicked()
}

impl App {
    pub fn selection_rows(&mut self, ui: &mut Ui) {
        let editor = &mut self.editors[self.s.is_study as usize];
        let mut selection = None;
        for (i, f) in self.s.figures.iter().enumerate() {
            let b = ui.selectable_label(
                editor.objects.selected.is_none() && self.selected == i,
                format!("{} {}", f.model, i + 1),
            );
            if b.clicked() || b.secondary_clicked() {
                selection = Some((None, i, b));
            }
        }
        for (i, o) in editor.shapes().iter().enumerate() {
            let b = ui.selectable_label(
                editor.objects.selected == Some(i),
                format!("{:?} {}", o.kind, i + 1),
            );
            if b.clicked() || b.secondary_clicked() {
                selection = Some((Some(i), self.selected, b));
            }
        }
        if let Some((item, figure, b)) = selection {
            editor.objects.selected = item;
            editor.is_floor_selected = false;
            self.selected = figure;
            self.windows.is_object = self.tab == Tab::Lighting;
            self.windows.is_editor_open = true;
            if b.secondary_clicked() {
                self.builder
                    .edit_at(b.interact_pointer_pos().unwrap_or(b.rect.center()));
            }
        }
    }
    pub(super) fn workspace(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let origin = screen.min + vec2(12., 12.);
        egui::Area::new("rail".into())
            .fixed_pos(origin)
            .movable(false)
            .show(ctx, |ui| {
                frame(ctx).inner_margin(5).show(ui, |ui| {
                    ui.set_width(34.);
                    ui.spacing_mut().item_spacing.y = 4.;
                    for (tab, label) in [
                        (Tab::Stage, "Environment"),
                        (Tab::Lighting, "Lighting"),
                        (Tab::Materials, "Materials"),
                        (Tab::Camera, "Camera"),
                    ] {
                        if icon(ui, tab, self.tab == tab, label) {
                            self.tab = tab;
                            self.windows.is_object = false;
                            self.windows.is_list_open = true;
                            self.windows.is_editor_open = true;
                        }
                    }
                    ui.separator();
                    ui.toggle_value(&mut self.windows.is_pinned, "Pin")
                        .on_hover_text("Pin Scene");
                    ui.toggle_value(&mut self.windows.is_project_open, "File")
                        .on_hover_text("Project, undo, rendering and export");
                    if ui.button("↺").on_hover_text("Reset layout").clicked() {
                        self.windows.layout += 1;
                        self.windows.offset = egui::Vec2::ZERO;
                        self.windows.compact_offset = egui::Vec2::ZERO;
                        self.windows.is_list_open = true;
                        self.windows.is_editor_open = true;
                    }
                });
            });
        egui::Area::new("history".into())
            .anchor(
                if screen.width() < 900. {
                    egui::Align2::RIGHT_TOP
                } else {
                    egui::Align2::CENTER_TOP
                },
                vec2(-12., 12.),
            )
            .show(ctx, |ui| {
                frame(ctx)
                    .inner_margin(5)
                    .show(ui, |ui| self.history_buttons(ui));
            });
        let (left, right) = match self.tab {
            Tab::Stage => ("Scene", "Environment"),
            Tab::Lighting => ("Lights", "Lighting"),
            Tab::Materials => ("Surfaces", "Material"),
            Tab::Camera => ("Saved views", "Camera"),
        };
        let compact = screen.width() < 900. && !self.building();
        let body_height = if compact {
            (screen.height() * 0.38 - 46.).max(90.)
        } else {
            screen.height() - 86.
        };
        let layout = self.windows.layout;
        let window = |name: &str, width: f32| {
            egui::Window::new(name)
                .id(egui::Id::new((layout, name, compact)))
                .frame(frame(ctx))
                .resizable(false)
                .collapsible(false)
                .default_width(width)
                .max_height(body_height)
        };
        let scroll = |ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)| {
            egui::ScrollArea::vertical()
                .max_height(body_height)
                .auto_shrink([false, true])
                .show(ui, body);
        };
        if self.windows.is_pinned && self.tab != Tab::Stage {
            let mut pinned = true;
            window("Scene", 185.)
                .default_pos(pos2(origin.x + 54., screen.bottom() - 195.))
                .open(&mut pinned)
                .show(ctx, |ui| {
                    scroll(ui, &mut |ui| self.selection_rows(ui));
                });
            self.windows.is_pinned = pinned;
            if !pinned {
                self.windows.is_object = false;
            }
        }
        let mut open = self.windows.is_list_open;
        window(left, 216.)
            .default_pos(origin + vec2(53., 0.))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 7.);
                scroll(ui, &mut |ui| match self.tab {
                    Tab::Stage => self.scene_list(ui),
                    Tab::Lighting => {
                        self.lights.list(ui, &mut self.s.lighting);
                        if ui.rect_contains_pointer(ui.min_rect())
                            && ui.input(|i| i.pointer.primary_clicked())
                        {
                            self.windows.is_object = false;
                            self.windows.is_editor_open = true;
                        }
                        if ui.button("Emissive surfaces…").clicked() {
                            self.tab = Tab::Materials;
                            self.windows.is_editor_open = true;
                        }
                    }
                    Tab::Materials => {
                        if self.s.is_figure_visible {
                            self.select_figure(ui);
                        }
                        let f = &mut self.s.figures[self.selected];
                        self.editors[self.s.is_study as usize].surfaces(
                            ui,
                            &self.s.floor,
                            (self.s.is_figure_visible && f.is_visible)
                                .then_some(&f.pose_mut().material),
                        );
                    }
                    Tab::Camera => self.nav.saved_views(ui, &mut self.s.camera),
                });
            });
        self.windows.is_list_open = open;
        let object = self.windows.is_object && self.tab == Tab::Lighting;
        let right = if object { "Object adjustments" } else { right };
        open = self.windows.is_editor_open;
        let corner = pos2(
            screen.right() - 12.,
            if compact {
                screen.bottom() - body_height - 62.
            } else {
                origin.y
            },
        );
        let offset = if compact {
            self.windows.compact_offset
        } else {
            self.windows.offset
        };
        let inspector = window(right, 260.)
            .pivot(egui::Align2::RIGHT_TOP)
            .current_pos(corner + offset);
        if !self.building()
            && let Some(panel) = inspector.open(&mut open).show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 8.);
                ui.spacing_mut().slider_width = 115.;
                scroll(ui, &mut |ui| {
                    if object {
                        self.stage(ui);
                    } else {
                        self.adjustments(ui);
                    }
                });
            })
            && panel.response.dragged()
        {
            let delta = panel.response.rect.right_top() - corner;
            if compact {
                self.windows.compact_offset = delta;
            } else {
                self.windows.offset = delta;
            }
        }
        self.windows.is_editor_open = open;
        if !self.building() {
            let mut builder = std::mem::take(&mut self.builder);
            builder.menu(ctx, self, false);
            self.builder = builder;
        }
        open = self.windows.is_project_open;
        window("Project", 260.)
            .default_pos(origin + vec2(53., 40.))
            .open(&mut open)
            .show(ctx, |ui| scroll(ui, &mut |ui| self.project_window(ui)));
        self.windows.is_project_open = open;
    }
}
