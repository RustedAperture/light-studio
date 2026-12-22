use crate::{
    App,
    editor::{SceneIcon, scene_row},
    lighting::AimTarget,
};
use eframe::egui::{self, Ui, vec2};
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Item {
    Figure(usize),
    Shape(usize),
}

fn select(list: &mut Vec<Item>, item: Option<Item>, is_multi: bool) {
    if !is_multi || item.is_none() {
        list.clear()
    }
    if let Some(item) = item {
        if let Some(i) = list.iter().position(|v| *v == item) {
            list.remove(i);
        } else {
            list.push(item)
        }
    }
}
impl App {
    pub fn choose(&mut self, item: Option<Item>, is_multi: bool) {
        select(&mut self.selection, item, is_multi);
        let ed = &mut self.editors[self.s.is_study as usize];
        ed.is_floor_selected = false;
        ed.objects.selected = match self.selection.last() {
            Some(Item::Shape(i)) => Some(*i),
            Some(Item::Figure(i)) => {
                self.selected = *i;
                None
            }
            None => None,
        };
        self.windows.pane = None;
    }

    pub fn pick_object(&mut self, view: egui::Rect, p: egui::Pos2) -> Option<Item> {
        let camera = self.s.camera;
        let (origin, dir) = camera.ray(view, p);
        let mut best = f32::INFINITY;
        let mut hit = None;
        for (i, s) in self.editors[self.s.is_study as usize]
            .shapes()
            .iter()
            .enumerate()
        {
            if s.is_visible
                && let Some(t) = s.hit(origin, dir)
                && t < best
            {
                best = t;
                hit = Some(Item::Shape(i));
            }
        }
        for (i, f) in self
            .s
            .figures
            .iter()
            .enumerate()
            .filter(|(_, f)| self.s.is_figure_visible && f.is_visible)
        {
            if let Some(rig) = self.r.rig_for(&f.model) {
                rig.restore(f.pose());
                for (j, parent) in crate::rig::PARENT.iter().enumerate().skip(1) {
                    let point = |k| camera.project(view, f.position + rig.position(k) * f.scale);
                    if let (Some((a, scale)), Some((b, _))) = (point(j), point(*parent)) {
                        let t = (f.position + rig.position(j) * f.scale - origin).dot(dir);
                        if t < best
                            && crate::builder::segment(p, a, b)
                                < (scale * f.scale * if j <= 2 { 0.16 } else { 0.075 }).max(6.)
                        {
                            best = t;
                            hit = Some(Item::Figure(i));
                        }
                    }
                }
            } else if let Some((q, k)) = camera.project(view, f.center())
                && (q.x - p.x).abs() < k * f.scale * 0.3
                && (q.y - p.y).abs() < k * f.scale
                && (f.center() - origin).dot(dir) < best
            {
                best = (f.center() - origin).dot(dir);
                hit = Some(Item::Figure(i));
            }
        }
        hit
    }

    pub fn remove_selected(&mut self) {
        let mut items = std::mem::take(&mut self.selection);
        // Remove higher indices first so remaining selections and light targets stay valid.
        items.sort_unstable();
        for item in items.into_iter().rev() {
            let target = match item {
                Item::Shape(index) => {
                    self.editors[self.s.is_study as usize]
                        .objects
                        .items
                        .remove(index);
                    AimTarget::Shape {
                        index,
                        is_study: self.s.is_study,
                    }
                }
                Item::Figure(i) => {
                    self.s.figures.remove(i);
                    AimTarget::Mannequin(i)
                }
            };
            self.s.lighting.target_removed(target);
        }
        if self.s.figures.is_empty() {
            self.s.is_figure_visible = false;
        }
        self.selected = self.selected.min(self.s.figures.len().saturating_sub(1));
        self.choose(None, false);
    }

    pub fn object_list(&mut self, ui: &mut Ui, is_builder: bool) {
        ui.horizontal(|ui| {
            if is_builder {
                ui.label(format!("{} selected", self.selection.len()));
            } else {
                ui.strong("Objects");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("+", |ui| self.add_object_menu(ui, None))
                    .response
                    .on_hover_text("Add object");
                ui.add_enabled_ui(!self.selection.is_empty(), |ui| {
                    let (rect, r) = ui.allocate_exact_size(vec2(25., 24.), egui::Sense::click());
                    let p = ui.painter();
                    let c = rect.center();
                    let stroke = (1.5, ui.style().interact(&r).fg_stroke.color);
                    p.rect_stroke(
                        egui::Rect::from_center_size(c + vec2(0., 2.), vec2(10., 11.)),
                        2.,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    for (w, y) in [(7., -5.), (3., -7.)] {
                        p.line_segment([c + vec2(-w, y), c + vec2(w, y)], stroke);
                    }
                    if r.on_hover_text("Delete selection").clicked() {
                        self.remove_selected();
                    }
                });
            });
        });
        egui::Frame::new()
            .fill(crate::controls::WELL)
            .corner_radius(6)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                let mut click = None;
                let mut row = |ui: &mut Ui, item, icon, name: String, visible: &mut bool| {
                    ui.horizontal(|ui| {
                        let (rect, r) =
                            ui.allocate_exact_size(vec2(22., 30.), egui::Sense::click());
                        let c = rect.center();
                        let p = ui.painter();
                        let ink = if *visible {
                            crate::controls::TEXT
                        } else {
                            egui::Color32::GRAY
                        };
                        p.add(egui::epaint::EllipseShape::stroke(
                            c,
                            vec2(8., 5.),
                            (1.3, ink),
                        ));
                        p.circle_filled(c, 2.6, ink);
                        if !*visible {
                            p.line_segment([c - vec2(8., 8.), c + vec2(8., 8.)], (1.8, ink));
                        }
                        if r.on_hover_text(if *visible {
                            "Hide object"
                        } else {
                            "Show object"
                        })
                        .clicked()
                        {
                            *visible = !*visible;
                        }
                        let b = scene_row(ui, icon, &name, self.selection.contains(&item), None);
                        if b.clicked() || b.secondary_clicked() {
                            click = Some((item, b));
                        }
                    });
                };
                if self.s.is_figure_visible {
                    for (i, f) in self.s.figures.iter_mut().enumerate() {
                        row(
                            ui,
                            Item::Figure(i),
                            SceneIcon::Figure,
                            format!("{} {}", f.model, i + 1),
                            &mut f.is_visible,
                        );
                    }
                }
                let ed = &mut self.editors[self.s.is_study as usize];
                for (i, s) in ed.objects.items.iter_mut().enumerate() {
                    row(
                        ui,
                        Item::Shape(i),
                        SceneIcon::Shape(s.kind),
                        format!("{:?} {}", s.kind, i + 1),
                        &mut s.is_visible,
                    );
                }
                if !self.s.is_figure_visible && ed.shapes().is_empty() {
                    ui.weak("No objects");
                }
                if let Some((item, b)) = click {
                    self.choose(Some(item), b.clicked() && ui.input(|i| i.modifiers.command));
                    self.windows.show_object();
                    if b.secondary_clicked() {
                        self.builder
                            .edit_at(b.interact_pointer_pos().unwrap_or(b.rect.center()));
                    }
                }
            });
    }
}
#[test]
fn ctrl_click_toggles_items_and_void_clears_all() {
    let mut list = vec![Item::Figure(0)];
    select(&mut list, Some(Item::Shape(1)), true);
    assert_eq!(list.len(), 2);
    select(&mut list, Some(Item::Figure(0)), true);
    assert_eq!(list, [Item::Shape(1)]);
    select(&mut list, None, true);
    assert!(list.is_empty());
}
