use crate::{App, GOLD, Tab};
use eframe::egui::{self, Color32, Context, Ui, pos2, vec2};

pub(super) struct Windows {
    pub pane: Option<crate::room::PaneId>,
    is_list_open: bool,
    is_editor_open: bool,
    pub(super) is_project_open: bool,
    layout: crate::window::Layout,
    is_objects_open: bool,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            pane: None,
            is_list_open: true,
            is_editor_open: true,
            is_project_open: false,
            layout: Default::default(),
            is_objects_open: true,
        }
    }
}

pub fn frame(ctx: &Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style())
        .fill(Color32::from_rgba_unmultiplied(33, 33, 36, 245))
        .stroke((1., Color32::from_white_alpha(26)))
        .corner_radius(11)
        .inner_margin(5)
}

fn icon(ui: &mut Ui, tab: Tab, active: bool, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(23., 23.), egui::Sense::click());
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
    glyph(p, rect.center(), tab, color, 0.6);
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
    let (rect, response) = ui.allocate_exact_size(vec2(21., 20.), egui::Sense::click());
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
    let scale = if matches!(action, Utility::Pin) {
        ui.text_style_height(&egui::TextStyle::Button) * 0.6 / 17.
    } else {
        0.69
    };
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points
                .iter()
                .map(|&(x, y)| c + vec2(x, y) * scale)
                .collect(),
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
            "Pin across workspaces and lock position"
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
                egui::FontId::proportional(14.),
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

pub fn pin(ui: &mut Ui, selected: bool) -> bool {
    utility(ui, Utility::Pin, selected)
}
impl Windows {
    pub fn show_object(&mut self) {
        self.pane = None;
        self.is_editor_open = true;
    }
    pub fn reopen(&mut self) {
        self.is_list_open = true;
        self.is_editor_open = true;
        self.is_objects_open = true;
    }

    pub fn select_pane(&mut self, id: crate::room::PaneId) {
        self.pane = Some(id);
        self.is_editor_open = true;
    }
}

impl App {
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
        let rail = egui::Area::new("rail".into())
            .fixed_pos(origin)
            .movable(false)
            .show(ctx, |ui| {
                frame(ctx).inner_margin(3).show(ui, |ui| {
                    ui.set_width(23.);
                    ui.spacing_mut().item_spacing.y = 2.;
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
                            self.windows.reopen();
                        }
                    }
                });
            });
        let utilities = egui::Area::new("workspace utilities".into())
            .fixed_pos(screen.left_bottom() + vec2(12., -94.))
            .movable(false)
            .show(ctx, |ui| {
                frame(ctx).inner_margin(3).show(ui, |ui| {
                    ui.set_width(23.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    if utility(ui, Utility::File, self.windows.is_project_open) {
                        self.windows.is_project_open ^= true;
                    }
                    if utility(ui, Utility::Reset, false) {
                        self.windows.layout = Default::default();
                        self.windows.reopen();
                    }
                });
            });
        egui::Area::new("history".into())
            .anchor(
                if screen.width() < 900. && self.building() {
                    egui::Align2::CENTER_BOTTOM
                } else if screen.width() < 900. {
                    egui::Align2::RIGHT_TOP
                } else {
                    egui::Align2::CENTER_TOP
                },
                if screen.width() < 900. && self.building() {
                    vec2(0., -62.)
                } else {
                    vec2(-12., 12.)
                },
            )
            .show(ctx, |ui| {
                frame(ctx)
                    .inner_margin(5)
                    .show(ui, |ui| self.history_buttons(ui));
            });
        let compact = screen.width() < 900.;
        let height = if compact {
            (screen.height() * 0.38 - 46.).max(90.)
        } else {
            screen.height() - 86.
        };
        let mut layout = std::mem::take(&mut self.windows.layout);
        layout.targets = vec![rail.response.rect, utilities.response.rect];
        let left = rail.response.rect.right_top() + vec2(8., 0.);
        let right = |width: f32, dy: f32| pos2(screen.right() - width - 24., origin.y + dy);
        let building = self.building();
        let tab = self.tab;
        for (kind, list, editor, width) in [
            (Tab::Stage, "Scene", "Environment", 231_f32),
            (Tab::Lighting, "Lights", "Lighting", 345.),
            (Tab::Materials, "Surfaces", "Material", 305.),
            (Tab::Camera, "Saved views", "Camera", 267.),
        ] {
            let active = !building && tab == kind;
            let open = layout.show(
                ctx,
                list,
                None,
                active && self.windows.is_list_open,
                left,
                201.,
                height,
                |ui| self.list(ui, kind),
            );
            if active && !open {
                self.windows.is_list_open = false;
            }
            let width = if compact { width.min(276.) } else { width };
            let start = right(
                width,
                if compact {
                    screen.height() - height - 83.
                } else {
                    0.
                },
            );
            let open = layout.show(
                ctx,
                editor,
                if kind == Tab::Lighting && self.windows.pane.is_none() {
                    Some(self.lights.title(&self.s.lighting))
                } else {
                    None
                },
                active && self.windows.is_editor_open,
                start,
                width,
                height,
                |ui| {
                    ui.spacing_mut().slider_width = 110.;
                    if matches!(kind, Tab::Materials | Tab::Lighting)
                        && let Some((i, j)) = self.windows.pane
                    {
                        ui.strong("Window pane");
                        self.s.room.walls[i].openings[j]
                            .pane
                            .controls(ui, crate::room::glass());
                    } else {
                        if kind == Tab::Materials {
                            ui.strong(self.editors[self.s.is_study as usize].surface_name());
                        }
                        self.adjustments(ui, kind);
                    }
                },
            );
            if active && !open {
                self.windows.is_editor_open = false;
            }
        }
        let open = layout.show(
            ctx,
            "Builder",
            None,
            building && self.windows.is_list_open,
            left,
            184.,
            height,
            |ui| self.build_controls(ui, true),
        );
        if building && !open {
            self.windows.is_list_open = false;
        }
        let mut objects_top = 0.;
        if building {
            let snap = egui::Area::new("snap-settings".into())
                .anchor(egui::Align2::RIGHT_TOP, vec2(-8., 8.))
                .movable(false)
                .show(ctx, |ui| {
                    frame(ctx).inner_margin(3).show(ui, |ui| {
                        crate::builder::Builder::snap_controls(ui, &mut self.s.room)
                    });
                })
                .response
                .rect;
            objects_top = snap.bottom() + 8. - origin.y;
            layout.targets.push(snap);
        }
        let open = layout.show(
            ctx,
            "Objects",
            None,
            building && self.windows.is_objects_open,
            right(196., objects_top),
            196.,
            height - objects_top,
            |ui| self.object_list(ui, true),
        );
        if building && !open {
            self.windows.is_objects_open = false;
        }
        self.windows.is_project_open = layout.show(
            ctx,
            "Project",
            None,
            self.windows.is_project_open,
            left + vec2(0., 40.),
            260.,
            height,
            |ui| self.project_window(ui),
        );
        self.windows.layout = layout;
        if !self.building() {
            let mut builder = std::mem::take(&mut self.builder);
            builder.menu(ctx, self, false);
            self.builder = builder;
        }
    }
    fn list(&mut self, ui: &mut Ui, tab: Tab) {
        match tab {
            Tab::Stage => {
                self.build_controls(ui, false);
                self.object_list(ui, false);
            }
            Tab::Lighting => {
                if self
                    .lights
                    .list(ui, &mut self.s.lighting, self.windows.pane.is_none())
                {
                    self.windows.pane = None;

                    self.windows.is_editor_open = true;
                }
                if ui.button("Emissive surfaces…").clicked() {
                    self.tab = Tab::Materials;
                    self.windows.is_editor_open = true;
                }
            }
            Tab::Materials => {
                let prior = self.selected;
                let ed = &self.editors[self.s.is_study as usize];
                let old = (ed.objects.selected, ed.is_floor_selected);
                if self.s.is_figure_visible {
                    self.select_figure(ui);
                }
                let f = self.s.figures.get(self.selected).filter(|f| f.is_visible);
                self.editors[self.s.is_study as usize].surfaces(
                    ui,
                    &self.s.floor,
                    f.map(|f| &f.pose().material),
                    &mut self.windows.pane,
                );
                let ed = &self.editors[self.s.is_study as usize];
                if prior != self.selected || old != (ed.objects.selected, ed.is_floor_selected) {
                    self.selection = match ed.objects.selected {
                        Some(i) => vec![crate::selection::Item::Shape(i)],
                        None if ed.is_floor_selected => vec![],
                        None => vec![crate::selection::Item::Figure(self.selected)],
                    };
                }
            }
            Tab::Camera => self.nav.saved_views(ui, &mut self.s.camera),
        }
        if matches!(tab, Tab::Materials | Tab::Lighting) {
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
    }
}
