use crate::GOLD;
use eframe::egui::{self, Color32, Response, RichText, Stroke, Ui, vec2};
pub const SELECTED: Color32 = Color32::from_rgb(96, 71, 45);
pub const TEXT: Color32 = Color32::from_rgb(227, 225, 223);
pub const WELL: Color32 = Color32::from_rgb(23, 23, 25);

pub fn theme(style: &mut egui::Style) {
    style.spacing.button_padding = vec2(5., 2.);
    style.spacing.item_spacing = vec2(4., 3.);
    style.spacing.interact_size = vec2(28., 19.);
    style.spacing.slider_rail_height = 4.;
    style.spacing.scroll.bar_width = 5.;
    style.spacing.scroll.floating_width = 3.;
    for (kind, size) in [
        (egui::TextStyle::Body, 13.),
        (egui::TextStyle::Button, 13.),
        (egui::TextStyle::Heading, 15.),
        (egui::TextStyle::Small, 12.),
        (egui::TextStyle::Monospace, 12.),
    ] {
        style.text_styles.get_mut(&kind).unwrap().size = size;
    }
    let v = &mut style.visuals;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke.color = GOLD;
    v.extreme_bg_color = WELL;
    v.window_fill = Color32::from_rgb(33, 33, 36);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 5],
        blur: 20,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(21, 11, 3, 56),
    };
    v.popup_shadow = v.window_shadow;
    v.window_stroke = Stroke::new(1_f32, Color32::from_white_alpha(26));
    v.widgets.noninteractive.bg_stroke = v.window_stroke;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 5.into();
        w.expansion = 0.;
        w.bg_stroke = Stroke::NONE;
        w.weak_bg_fill = SELECTED;
        w.fg_stroke.color = GOLD;
    }
    v.widgets.inactive.fg_stroke.color = TEXT;
    v.widgets.inactive.weak_bg_fill = WELL;
    v.widgets.inactive.bg_fill = Color32::from_rgb(87, 85, 86);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
}

pub fn switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), egui::FontId::proportional(13.), TEXT);
    let width = if label.is_empty() {
        28.
    } else {
        text.size().x + 32.
    };
    let (rect, mut r) = ui.allocate_exact_size(vec2(width, 19.), egui::Sense::click());
    if r.clicked() {
        *value = !*value;
        r.mark_changed();
    }
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let t = ui.ctx().animate_bool(r.id, *value);
    let track = egui::Rect::from_center_size(rect.left_center() + vec2(14., 0.), vec2(27., 15.));
    let fill = if *value {
        GOLD
    } else {
        Color32::from_rgb(86, 84, 86)
    };
    let p = ui.painter();
    p.rect_filled(track, 8., fill);
    if r.hovered() || r.has_focus() {
        p.rect_stroke(track.expand(1.), 9., (1., GOLD), egui::StrokeKind::Outside);
    }
    p.circle_filled(
        track.left_center() + vec2(7.5 + 12. * t, 0.),
        5.5,
        if *value { WELL } else { TEXT },
    );
    p.galley(
        rect.left_center() + vec2(32., -text.size().y / 2.),
        text,
        TEXT,
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn section(ui: &mut Ui, label: &str, active: bool) -> bool {
    ui.separator();
    let mut open = active;
    ui.horizontal(|ui| {
        ui.set_min_height(19.);
        let text = RichText::new(label).color(if active { GOLD } else { TEXT });
        if ui
            .add(egui::Label::new(text).sense(egui::Sense::click()))
            .clicked()
        {
            open = !open;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            switch(ui, &mut open, "").on_hover_text(label);
        });
    });
    open
}

pub fn slider(ui: &mut Ui, slider: egui::Slider<'_>) -> Response {
    let layer = ui.layer_id();
    let start = ui
        .ctx()
        .graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0));
    let response = ui
        .scope(|ui| {
            ui.visuals_mut().selection.bg_fill = GOLD;
            ui.add(slider)
        })
        .inner;
    let radius = if response.hovered() || response.has_focus() {
        6.5
    } else {
        5.5
    };
    // egui uses the same fill for the inactive thumb and rail. Tint just this slider's thumb.
    ui.ctx().graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            for index in start..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(index), |shape| {
                    if let egui::Shape::Circle(thumb) = &mut shape.shape {
                        thumb.fill = GOLD.gamma_multiply(thumb.fill.a() as f32 / 255.);
                        thumb.radius = radius;
                        thumb.stroke = Stroke::NONE;
                    }
                });
            }
        }
    });
    response
}

pub fn slider_row(ui: &mut Ui, title: impl FnOnce(&mut Ui), widget: egui::Slider<'_>) {
    row(ui, title, |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 79.).max(52.);
        ui.spacing_mut().interact_size.x = 72.;
        ui.spacing_mut().button_padding.x = 3.;
        slider(ui, widget);
    });
}

pub fn row(ui: &mut Ui, title: impl FnOnce(&mut Ui), content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(19.);
        ui.spacing_mut().item_spacing.x = 4.;
        let width = ui.available_width().min(320.);
        ui.allocate_ui_with_layout(
            vec2(width * 0.46, 19.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width * 0.46);
                title(ui)
            },
        );
        ui.spacing_mut().item_spacing.x = 6.;
        content(ui);
    });
}

pub fn list_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(WELL)
        .corner_radius(6)
        .inner_margin(2)
}
pub fn delete_selection(ui: &mut Ui, is_enabled: bool) -> bool {
    ui.add_enabled_ui(is_enabled, |ui| {
        let (rect, r) = ui.allocate_exact_size(vec2(20., 19.), egui::Sense::click());
        let p = ui.painter();
        let c = rect.center();
        let stroke = (1.5, ui.style().interact(&r).fg_stroke.color);
        p.rect_stroke(
            egui::Rect::from_center_size(c + vec2(0., 2.), vec2(9., 9.)),
            2.,
            stroke,
            egui::StrokeKind::Inside,
        );
        for (w, y) in [(6., -4.), (2.5, -6.)] {
            p.line_segment([c + vec2(-w, y), c + vec2(w, y)], stroke);
        }

        r.on_hover_text("Delete selection").clicked()
    })
    .inner
}
