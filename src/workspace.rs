use crate::{App, GOLD, Tab};
use eframe::egui::{self, Color32, Context, Ui, pos2, vec2};

pub(super) struct Windows {
    pub pane: Option<crate::room::PaneId>,
    is_list_open: bool,
    is_editor_open: bool,
    pub(super) is_project_open: bool,
    is_pinned: bool,
    is_object: bool,
    layout: u32,
    offset: egui::Vec2,
    compact_offset: egui::Vec2,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            pane: None,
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
    glyph(p, rect.center(), tab, color, 1.);
    response.on_hover_text(label).clicked()
}

pub(crate) fn glyph(p: &egui::Painter, c: egui::Pos2, tab: Tab, color: Color32, scale: f32) {
    let stroke = egui::Stroke::new(1.5_f32, color);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points
                .iter()
                .map(|&(x, y)| c + vec2(x, y) * scale)
                .collect(),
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
            p.circle_stroke(c, 4.5 * scale, stroke);
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 7. * scale, c + d * 10. * scale], stroke);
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
            p.circle_stroke(c + vec2(0., 1.), 4. * scale, stroke);
        }
    }
}

enum Utility {
    Pin,
    File,
    Reset,
}

fn utility(ui: &mut Ui, action: Utility, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(34., 32.), egui::Sense::click());
    let p = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(
            rect,
            6.,
            if selected {
                crate::controls::SELECTED
            } else {
                Color32::from_white_alpha(20)
            },
        );
    }
    let c = rect.center();
    let ink = if selected {
        GOLD
    } else {
        crate::controls::TEXT
    };
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            (1.4, ink),
        ));
    };
    let label = match action {
        Utility::Pin => {
            line(&[
                (-5., -8.),
                (5., -8.),
                (4., -8.),
                (4., -2.),
                (7., 2.),
                (-7., 2.),
                (-4., -2.),
                (-4., -8.),
            ]);
            line(&[(0., 2.), (0., 9.)]);
            "Pin Scene"
        }
        Utility::File => {
            line(&[
                (-9., 6.),
                (-9., -7.),
                (-3., -7.),
                (0., -4.),
                (9., -4.),
                (9., 6.),
                (-9., 6.),
            ]);
            line(&[(-9., -1.), (9., -1.)]);
            "Project, rendering and export"
        }
        Utility::Reset => {
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                "↺",
                egui::FontId::proportional(20.),
                ink,
            );
            "Reset layout"
        }
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    response.on_hover_text(label).clicked()
}

fn header(ui: &mut Ui, tab: Tab, title: &str, subject: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(21., 28.), egui::Sense::hover());
        glyph(
            ui.painter(),
            rect.center(),
            tab,
            crate::controls::TEXT,
            0.78,
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(title)
                    .strong()
                    .size(14.)
                    .color(Color32::WHITE),
            )
            .selectable(false),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui
                .add(egui::Button::new(egui::RichText::new("×").size(17.)).frame(false))
                .on_hover_text("Close")
                .clicked();
            ui.add(
                egui::Label::new(egui::RichText::new(subject).color(Color32::from_gray(192)))
                    .selectable(false),
            );
        });
    });
    ui.separator();
    close
}

impl Windows {
    pub fn select_pane(&mut self, id: crate::room::PaneId) {
        self.pane = Some(id);
        self.is_editor_open = true;
        self.is_object = false;
    }
}

impl App {
    pub fn selection_rows(&mut self, ui: &mut Ui) {
        let editor = &mut self.editors[self.s.is_study as usize];
        use crate::editor::{SceneIcon, scene_row};
        ui.spacing_mut().item_spacing.y = 2.;
        let mut selection = None;
        for (i, f) in self.s.figures.iter().enumerate() {
            let b = scene_row(
                ui,
                SceneIcon::Figure,
                &format!("{} {}", f.model, i + 1),
                editor.objects.selected.is_none() && self.selected == i,
                None,
            );
            if b.clicked() || b.secondary_clicked() {
                selection = Some((None, i, b));
            }
        }
        for (i, o) in editor.shapes().iter().enumerate() {
            let b = scene_row(
                ui,
                SceneIcon::Shape(o.kind),
                &format!("{:?} {}", o.kind, i + 1),
                editor.objects.selected == Some(i),
                None,
            );
            if b.clicked() || b.secondary_clicked() {
                selection = Some((Some(i), self.selected, b));
            }
        }
        if let Some((item, figure, b)) = selection {
            editor.objects.selected = item;
            editor.is_floor_selected = false;
            self.selected = figure;
            self.windows.pane = None;
            self.windows.is_object = self.tab == Tab::Lighting;
            self.windows.is_editor_open = true;
            if b.secondary_clicked() {
                self.builder
                    .edit_at(b.interact_pointer_pos().unwrap_or(b.rect.center()));
            }
        }
    }
    pub(super) fn workspace(&mut self, ctx: &Context) {
        if !matches!(self.tab, Tab::Materials | Tab::Lighting)
            || !self
                .s
                .room
                .panes()
                .any(|(id, _)| Some(id) == self.windows.pane)
        {
            self.windows.pane = None;
        }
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
                            if matches!(tab, Tab::Stage | Tab::Camera) {
                                self.windows.pane = None;
                            }
                            self.windows.is_object = false;
                            self.windows.is_list_open = true;
                            self.windows.is_editor_open = true;
                        }
                    }
                });
            });
        egui::Area::new("workspace utilities".into())
            .fixed_pos(screen.left_bottom() + vec2(12., -128.))
            .movable(false)
            .show(ctx, |ui| {
                frame(ctx).inner_margin(5).show(ui, |ui| {
                    ui.set_width(34.);
                    ui.spacing_mut().item_spacing.y = 4.;
                    if utility(ui, Utility::Pin, self.windows.is_pinned) {
                        self.windows.is_pinned ^= true;
                    }
                    if utility(ui, Utility::File, self.windows.is_project_open) {
                        self.windows.is_project_open ^= true;
                    }
                    if utility(ui, Utility::Reset, false) {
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
                .title_bar(false)
                .default_width(width)
                .default_height(body_height + 40.)
                .max_height(body_height + 44.)
        };
        let scroll = |ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)| {
            egui::ScrollArea::vertical()
                .max_height(body_height)
                .min_scrolled_height(body_height)
                .auto_shrink([false, true])
                .show(ui, body);
        };
        if self.windows.is_pinned && self.tab != Tab::Stage {
            let mut pinned = true;
            let mut close_pin = false;
            window("Pinned Scene", 210.)
                .default_pos(pos2(origin.x + 54., screen.bottom() - 195.))
                .open(&mut pinned)
                .show(ctx, |ui| {
                    close_pin = header(ui, Tab::Stage, "Scene", "");
                    scroll(ui, &mut |ui| self.selection_rows(ui));
                });
            pinned &= !close_pin;
            self.windows.is_pinned = pinned;
            if !pinned {
                self.windows.is_object = false;
            }
        }
        let mut open = self.windows.is_list_open;
        let mut close_list = false;
        window(left, 211.)
            .default_pos(origin + vec2(53., 0.))
            .open(&mut open)
            .show(ctx, |ui| {
                close_list = header(
                    ui,
                    self.tab,
                    if self.tab == Tab::Materials {
                        "Scene"
                    } else {
                        left
                    },
                    "",
                );
                scroll(ui, &mut |ui| {
                    match self.tab {
                        Tab::Stage => self.scene_list(ui),
                        Tab::Lighting => {
                            self.lights
                                .list(ui, &mut self.s.lighting, self.windows.pane.is_none());
                            if ui.rect_contains_pointer(ui.min_rect())
                                && ui.input(|i| i.pointer.primary_clicked())
                            {
                                self.windows.pane = None;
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
                                &mut self.windows.pane,
                            );
                        }
                        Tab::Camera => self.nav.saved_views(ui, &mut self.s.camera),
                    }
                    if matches!(self.tab, Tab::Materials | Tab::Lighting) {
                        for (n, (id, o)) in self.s.room.panes().enumerate() {
                            if n == 0 {
                                ui.separator();
                                ui.strong("Window panes");
                                ui.spacing_mut().item_spacing.y = 2.;
                            }
                            if crate::editor::scene_row(
                                ui,
                                crate::editor::SceneIcon::Shape(crate::shapes::Kind::Plane),
                                &format!("Pane {}", n + 1),
                                self.windows.pane == Some(id),
                                Some(o.pane),
                            )
                            .clicked()
                            {
                                self.windows.select_pane(id);
                            }
                        }
                    }
                });
            });
        self.windows.is_list_open = open && !close_list;
        let object = self.windows.is_object && self.tab == Tab::Lighting;
        let pane = self.windows.pane.and_then(|id| {
            self.s
                .room
                .panes()
                .position(|(key, _)| key == id)
                .map(|n| (id, n + 1))
        });
        let right = if pane.is_some() {
            "Glass"
        } else if object {
            "Object adjustments"
        } else {
            right
        };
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
        let mut close_editor = false;
        let width = if compact { 276. } else { 320. };
        let inspector = window(right, width)
            .pivot(egui::Align2::RIGHT_TOP)
            .current_pos(corner + offset);
        if !self.building()
            && let Some(panel) = inspector.open(&mut open).show(ctx, |ui| {
                ui.set_width(width);
                let subject = if let Some((_, n)) = pane {
                    format!("Pane {n}")
                } else if self.tab == Tab::Materials {
                    self.editors[self.s.is_study as usize].surface_name()
                } else {
                    String::new()
                };
                close_editor = header(ui, self.tab, right, &subject);
                ui.spacing_mut().item_spacing = vec2(6., 8.);
                ui.spacing_mut().slider_width = 115.;
                scroll(ui, &mut |ui| {
                    if let Some(((i, j), _)) = pane {
                        ui.push_id(("pane", i, j), |ui| {
                            self.s.room.walls[i].openings[j]
                                .pane
                                .controls(ui, crate::room::glass())
                        });
                    } else if self.tab == Tab::Materials {
                        ui.push_id((self.s.is_study, self.selected, subject.as_str()), |ui| {
                            self.adjustments(ui)
                        });
                    } else if object {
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
        self.windows.is_editor_open = open && !close_editor;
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
