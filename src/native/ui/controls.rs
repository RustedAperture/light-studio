use super::*;
use gpui::component::input::{Input, InputEvent, InputState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Number(Field),
    Name(usize),
}
#[derive(Clone, Copy)]
pub struct Scrub {
    pub field: Field,
    pub start: f32,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub is_dragged: bool,
}
impl Field {
    fn is_locked(self, app: &App) -> bool {
        app.nav.is_locked
            && matches!(
                self,
                Self::OrthoHeight
                    | Self::Focal
                    | Self::SensorWidth
                    | Self::SensorHeight
                    | Self::Ratio
                    | Self::Zoom
                    | Self::Pivot(_)
            )
    }
    pub fn is_display_only(self, app: &App) -> bool {
        matches!(
            self,
            Self::Exposure | Self::Iso | Self::WhiteBalance | Self::Tint
        ) || (matches!(self, Self::Focus | Self::Aperture)
            && (app.nav.is_sharp_preview || app.s.camera.pupil_radius() == 0.))
    }
    fn is_light_output(self) -> bool {
        matches!(
            self,
            Field::Intensity | Field::Finish(surfaces::Param::Luminance)
        )
    }
    fn slider_step(self, value: f32) -> f32 {
        if self == Self::Exposure {
            return 1. / 3.;
        }
        if matches!(self, Self::Joint(..)) {
            return 0.5;
        }
        if matches!(self, Self::Bounces | Self::SamplePower) {
            return 1.;
        }
        if !self.is_light_output() {
            return 0.;
        }
        // Kit otherwise moves by 1% of the full range (one million) on an arrow key.
        if value >= 1e6 {
            10.
        } else if value >= 1e4 {
            1.
        } else {
            0.01
        }
    }
    fn factor(self) -> f32 {
        match self {
            Self::Pivot(_)
            | Self::OrthoHeight
            | Self::FlySpeed
            | Self::LightPos(_)
            | Self::Target(_)
            | Self::Dimension(_)
            | Self::Radius
            | Self::RingWidth
            | Self::Orbit(0)
            | Self::Position(_)
            | Self::Grid
            | Self::Size(_)
            | Self::WallHeight => M,
            Self::Scale => scene::STANDING_METRES,
            _ => 1.,
        }
    }
    fn display(self, value: f32) -> String {
        let shown = value * self.factor();
        let suffix = self.suffix();
        match self {
            Self::SamplePower => (1u32 << shown.round() as u32).to_string(),
            Self::Aperture => format!("f/{shown:.2}"),
            Self::Ratio => format!("{shown:.4}"),
            Self::Iso | Self::Temperature | Self::WhiteBalance | Self::Bounces => {
                format!("{shown:.0}{suffix}")
            }
            Self::Finish(_) | Self::Intensity => {
                if shown >= 100_000. {
                    return format!("{shown:.0}");
                }
                if shown > 0. && shown < 0.00001 {
                    return format!("{shown:.2e}");
                }
                let precision = if shown >= 10_000. {
                    2
                } else if shown >= 10. {
                    3
                } else {
                    5
                };
                let full = format!("{shown:.precision$}");
                let end = full
                    .trim_end_matches('0')
                    .len()
                    .max(full.len() - precision + 2);
                full[..end].into()
            }
            _ if suffix == "°" => format!("{shown:.1}°"),
            _ => format!("{shown:.2}{suffix}"),
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Self::StencilAngle
            | Self::Zoom
            | Self::Angles(_)
            | Self::Rotation(_)
            | Self::Joint(..)
            | Self::Azimuth
            | Self::Elevation
            | Self::Orbit(1 | 2)
            | Self::Beam
            | Self::SkyRotation
            | Self::SunSize => "°",
            Self::Temperature | Self::WhiteBalance => " K",
            Self::SensorWidth | Self::SensorHeight | Self::Focal => " mm",
            Self::Focus => " m",
            Self::Exposure => " EV",
            Self::FlySpeed => " m/s",
            _ if self.factor() != 1. => " m",
            _ => "",
        }
    }
}
impl Scrub {
    pub fn initial(&self) -> String {
        if self.field == Field::SamplePower {
            return self.field.display(self.value);
        }
        (self.value * self.field.factor()).to_string()
    }
    fn parse(&self, text: &str) -> Option<f32> {
        if self.field == Field::SamplePower {
            let count: u32 = text.parse().ok()?;
            return (count.is_power_of_two() && count <= 1 << scene::MAX_SAMPLE_POWER)
                .then(|| count.ilog2() as f32);
        }
        if self.field == Field::Ratio
            && let Some((a, b)) = text.split_once(':')
        {
            let a = a.trim().parse::<f32>().ok()?;
            let b = b.trim().parse::<f32>().ok()?;
            if a <= 0. || b <= 0. {
                return None;
            }
            let ratio = a / b;
            return (self.min..=self.max).contains(&ratio).then_some(ratio);
        }
        let value = text.parse::<f32>().ok()? / self.field.factor();
        value.is_finite().then(|| value.clamp(self.min, self.max))
    }
}
pub fn swatch(colour: [f32; 3]) -> gpui::Rgba {
    let [r, g, b] = colour.map(|v| {
        let v = v.clamp(0., 1.);
        if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    });
    gpui::Rgba { r, g, b, a: 1. }
}
pub fn colour_dot(colour: [f32; 3]) -> Div {
    div()
        .size(px(12.))
        .flex_shrink_0()
        .rounded_full()
        .bg(swatch(colour))
}
pub fn stack() -> Div {
    col().gap(px(3.)).w_full()
}
pub fn segments(
    id: &'static str,
    options: impl IntoIterator<Item = (impl Into<gpui::SharedString>, bool)>,
    cx: &Context<Studio>,
    select: impl Fn(&mut Studio, usize, &mut Context<Studio>) + 'static,
) -> gpui::component::button::ButtonGroup {
    use gpui::component::{Selectable, button::ButtonGroup};
    ButtonGroup::new(id)
        .xsmall()
        .w_full()
        .children(
            options
                .into_iter()
                .enumerate()
                .map(|(i, (label, is_selected))| {
                    Button::new((id, i))
                        .label(label)
                        .selected(is_selected)
                        .min_w_0()
                        .flex_1()
                        .px_0()
                        .when(is_selected, |b| {
                            b.bg(rgb(0x60472d)).text_color(rgb(0xffcc89))
                        })
                }),
        )
        .on_click(cx.listener(move |s, indices: &Vec<usize>, _, cx| select(s, indices[0], cx)))
}

pub fn check(
    id: &'static str,
    is_checked: bool,
    cx: &mut Context<Studio>,
    apply: impl Fn(&mut App, bool) + 'static,
) -> Div {
    row()
        .h(px(21.))
        .child(
            Switch::new(id)
                .xsmall()
                .color(rgb(GOLD))
                .checked(is_checked)
                .accessibility_label(id)
                .on_change(cx.listener(move |s, v: &bool, _, cx| s.edit(cx, |a| apply(a, *v)))),
        )
        .child(id)
}
impl Studio {
    pub fn begin_entry(
        &mut self,
        entry: Entry,
        value: String,
        scrub: Option<Scrub>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| InputState::new(w, cx).default_value(value.clone()));
        cx.subscribe_in(&state, w, move |s, input, event: &InputEvent, w, cx| {
            if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                || !s.desk.text.as_ref().is_some_and(|(_, v)| v == input)
            {
                return;
            }
            let new = input.read(cx).value();
            let name = new.trim();
            s.desk.text = None;
            if matches!(event, InputEvent::PressEnter { .. }) {
                s.focus.focus(w, cx);
            }
            if name != value && !name.is_empty() {
                match entry {
                    Entry::Number(field) => {
                        if let Some(x) = scrub.and_then(|d| d.parse(name)) {
                            s.edit(cx, |a| a.adjust(field, x));
                        } else if field == Field::SamplePower {
                            s.notice = Some(Notice::Info(format!(
                                "Samples must be a power of two from 1 to {}.",
                                1 << scene::MAX_SAMPLE_POWER
                            )));
                        }
                    }
                    Entry::Name(i) => s.edit(cx, |a| {
                        if let Some(lamp) = a.s.lighting.lamps.get_mut(i) {
                            lamp.name = name.chars().take(64).collect()
                        }
                    }),
                }
            }
            cx.notify();
        })
        .detach();
        state.update(cx, |s, cx| {
            s.focus(w, cx);
            s.select_all(w, cx);
        });
        self.desk.text = Some((entry, state));
        self.keys.clear();
        cx.notify();
    }
    pub fn entry(&self, entry: Entry) -> Option<Div> {
        let (key, state) = self.desk.text.as_ref()?;
        (*key == entry).then(|| div().flex_1().min_w_0().child(Input::new(state).xsmall()))
    }
    pub fn number(
        &self,
        field: Field,
        value: f32,
        [min, max]: [f32; 2],
        cx: &mut Context<Self>,
    ) -> Div {
        if let Some(input) = self.entry(Entry::Number(field)) {
            return input;
        }
        let suffix = field.suffix();
        let step = match suffix {
            _ if field == Field::SamplePower => 0.1,
            _ if field.is_light_output() => (value / 100.).max(0.01),
            _ if matches!(field, Field::Finish(_)) => 0.00001,
            " K" => 25.,
            "°" => 0.5,
            " m" | " m/s" => 0.01 / M,
            _ => (max - min).min(200.) / 200.,
        };
        let display = field.display(value);
        let number = row()
            .flex_1()
            .min_w_0()
            .justify_center()
            .bg(rgb(0x171719))
            .rounded(px(4.))
            .h(px(21.))
            .child(
                div()
                    .font_family(Theme::global(cx).mono_font_family.clone())
                    .text_size(px(12.))
                    .truncate()
                    .child(display),
            );
        if field.is_locked(&self.app) {
            return number.opacity(0.6);
        }
        number
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    s.drag = Some(Drag::Scrub(Scrub {
                        field,
                        start: e.position.x.into(),
                        value,
                        min,
                        max,
                        step,
                        is_dragged: false,
                    }));
                    cx.stop_propagation();
                }),
            )
    }
    pub fn fields(
        &self,
        items: &[(&'static str, Field, f32, [f32; 2])],
        cx: &mut Context<Self>,
    ) -> Div {
        let mut line = row().gap(px(5.));
        for &(name, field, value, limits) in items {
            let color = match name {
                "X" | "W" | "Dist" | "R" => 0xff8c80,
                "Y" | "H" | "Alt" | "G" => 0x83e3a6,
                "Z" | "Az" | "B" => 0x8ec5ff,
                _ => MUTED,
            };
            line = line.child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(div().text_color(rgb(color)).child(name))
                    .child(self.number(field, value, limits, cx)),
            );
        }
        line
    }
    pub fn axes(
        &self,
        field: fn(usize) -> Field,
        v: glam::Vec3,
        limits: [f32; 2],
        cx: &mut Context<Self>,
    ) -> Div {
        self.fields(
            &[
                ("X", field(0), v.x, limits),
                ("Y", field(1), v.y, limits),
                ("Z", field(2), v.z, limits),
            ],
            cx,
        )
    }
    pub fn control(
        &mut self,
        field: Field,
        label: &'static str,
        value: f32,
        [min, max]: [f32; 2],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let min = min.min(value);
        let max = max.max(value);
        let step = field.slider_step(value);
        let create = || {
            let slider = SliderState::new().min(min).max(max);
            let slider = if field.is_light_output() {
                let span = max.ln_1p();
                slider.mapping(gpui::base::ValueMapping::custom(
                    move |x| x.ln_1p() / span,
                    move |t| (t * span).exp_m1().min(max),
                ))
            } else if matches!(field, Field::Finish(_)) && min == 0. {
                slider.mapping(gpui::base::ValueMapping::custom(
                    move |x| (x / max).cbrt(),
                    move |t| (max * t.powi(3) * 100_000.).round() / 100_000.,
                ))
            } else if matches!(
                field,
                Field::FlySpeed
                    | Field::Focal
                    | Field::Focus
                    | Field::Iso
                    | Field::Aperture
                    | Field::OrthoHeight
            ) {
                slider.mapping(gpui::base::ValueMapping::Logarithmic)
            } else {
                slider
            };
            slider.step(step).default_value(value)
        };
        let slider = self.sliders.entry(field).or_insert_with(|| {
            let state = cx.new(|_| create());
            cx.subscribe(&state, move |s, _, e: &SliderEvent, cx| match e {
                SliderEvent::Change(v) => {
                    s.app.begin_edit();
                    s.drag = Some(Drag::Slider);
                    s.app.adjust(field, v.start());
                    s.submit(!field.is_display_only(&s.app));
                    cx.notify();
                }
                SliderEvent::Release(_) => s.release(cx),
            })
            .detach();
            state
        });
        if slider.read(cx).min_value() != min || slider.read(cx).max_value() != max {
            slider.update(cx, |s, _| *s = create());
        } else if slider.read(cx).value().start() != value {
            slider.update(cx, |s, cx| s.set_value(value, w, cx));
        }
        if slider.read(cx).step_value() != step {
            slider.update(cx, |s, cx| s.set_step(step, w, cx));
        }
        let bar = Slider::new(slider)
            .horizontal()
            .disabled(field.is_locked(&self.app))
            .accessibility_label(label);
        row()
            .h(px(23.))
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(12.))
                    .flex_shrink_0()
                    .mr_auto()
                    .child(label),
            )
            .child(div().w(px(90.)).min_w(px(38.)).mx(px(4.)).child(bar))
            .child(row().w(px(66.)).flex_shrink_0().child(self.number(
                field,
                value,
                [min, max],
                cx,
            )))
    }
}

pub fn dropdown<T: Clone + 'static>(
    button: Button,
    items: impl IntoIterator<Item = (String, bool, T)>,
    cx: &Context<Studio>,
    select: impl Fn(&mut Studio, T, &mut Window, &mut Context<Studio>) + 'static,
) -> impl IntoElement {
    let studio = cx.weak_entity();
    let entries = items.into_iter().collect::<Vec<_>>();
    let select = std::rc::Rc::new(select);
    button.dropdown_menu(move |mut menu, _, _| {
        for (label, selected, item) in &entries {
            let studio = studio.clone();
            let select = select.clone();
            let item = item.clone();
            menu = menu.item(
                PopupMenuItem::new(label.clone())
                    .checked(*selected)
                    .on_click(move |_, w, cx| {
                        let _ = studio.update(cx, |s, cx| select(s, item.clone(), w, cx));
                    }),
            );
        }
        menu
    })
}
pub fn selector(id: &'static str, label: impl Into<gpui::SharedString>) -> Button {
    Button::new(id)
        .label(label)
        .accessibility_label(id)
        .dropdown_caret(true)
        .xsmall()
        .w_full()
        .h(px(22.))
        .bg(rgb(0x171719))
        .rounded(px(4.))
}

pub const CAMERA: &str = include_str!("../../../docs/camera-tooltips.txt");
pub const LIGHT: &str = include_str!("../../../docs/light-tooltips.txt");
pub const MATERIAL: &str = include_str!("../../../docs/material-tooltips.txt");

pub fn help(
    id: impl Into<gpui::ElementId>,
    title: impl Into<String>,
    text: &'static str,
) -> impl IntoElement {
    let title = title.into();
    gpui::component::popover::Popover::new(id)
        .trigger(
            icon_button("circle-question-mark", "Help", false)
                .accessibility_label(format!("Help for {title}")),
        )
        .content(move |_, _, cx| {
            col()
                .w(px(232.))
                .text_size(px(13.))
                .child(
                    row()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_color(rgb(GOLD))
                                .child(title.clone()),
                        )
                        .child(
                            icon_button("x", "Close help", false)
                                .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                        ),
                )
                .child(text)
        })
}
fn settings(doc: &'static str) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    let mut section = "";
    doc.lines().filter_map(move |line| {
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            section = header.split(" |").next().unwrap();
        }
        let (name, text) = line.split_once(" — ")?;
        (!section.is_empty()).then_some((section, name, text))
    })
}
fn metric_label(name: &str) -> String {
    name.replace("(cm)", "(m)").replace("(cm/s)", "(m/s)")
}
pub fn setting_tip(doc: &'static str, group: &str, key: &str) -> Div {
    let entry = settings(doc).find(|(section, name, _)| {
        *section == group
            && (*name == key || name.strip_prefix(key).is_some_and(|s| s.starts_with(" (")))
    });
    div().when_some(entry, |d, (section, name, text)| {
        let title = format!("{section} · {}", metric_label(name));
        d.child(help(gpui::SharedString::from(title.clone()), title, text))
    })
}
pub fn disclosure(
    title: &'static str,
    is_open: bool,
    body: Div,
    cx: &mut Context<Studio>,
    state: fn(&mut Desk) -> &mut bool,
) -> impl IntoElement {
    gpui::component::collapsible::Collapsible::new()
        .motion_id(title)
        .open(is_open)
        .child(
            action(title)
                .ghost()
                .w_full()
                .aria_expanded(is_open)
                .icon(icon(
                    if is_open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                ))
                .on_click(cx.listener(move |s, _, _, cx| {
                    *state(&mut s.desk) = !is_open;
                    cx.notify();
                })),
        )
        .content(body)
}
pub fn guide(
    doc: &'static str,
    is_open: bool,
    cx: &mut Context<Studio>,
    state: fn(&mut Desk) -> &mut bool,
) -> impl IntoElement {
    let mut body = stack();
    if is_open {
        let mut previous = "";
        for (i, (section, name, text)) in settings(doc).enumerate() {
            if section != previous {
                body = body.child(heading(section));
                previous = section;
            }
            let label = metric_label(name);
            body = body.child(
                row()
                    .child(help(
                        ("setting-help", i),
                        format!("{section} · {label}"),
                        text,
                    ))
                    .child(div().flex_1().min_w_0().whitespace_normal().child(label)),
            );
        }
    }
    disclosure("Setting guide", is_open, body, cx, state)
}

use gpui::component::color_picker::{ColorPickerEvent, ColorPickerState, ColorSelect};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum ColourTarget {
    Shape,
    Material(surfaces::Colour),
    Light,
    Gel,
    Paint,
}
fn linear_rgb(colour: gpui::Hsla) -> [f32; 3] {
    let v: gpui::Rgba = colour.into();
    [v.r, v.g, v.b].map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4).clamp(0., 1.)
        }
    })
}
impl Studio {
    pub fn colour_select(
        &mut self,
        target: ColourTarget,
        colour: [f32; 3],
        label: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> ColorSelect {
        let value: gpui::Hsla = swatch(colour).into();
        let state = self.desk.colours.entry(target).or_insert_with(|| {
            let picker = cx.new(|cx| ColorPickerState::new(w, cx).default_value(value));
            let sliders = picker.read(cx).sliders();
            for slider in [
                sliders.hue().clone(),
                sliders.saturation().clone(),
                sliders.lightness().clone(),
                sliders.alpha().clone(),
            ] {
                cx.subscribe(&slider, |s, _, e: &SliderEvent, cx| match e {
                    SliderEvent::Change(_) => s.drag = Some(Drag::Slider),
                    SliderEvent::Release(_) => s.release(cx),
                })
                .detach();
            }
            cx.subscribe(&picker, move |s, _, event: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(Some(c)) = event else {
                    return;
                };
                let rgb = linear_rgb(*c);
                let paint = s.desk.build.paint;
                let a = &mut s.app;
                a.begin_edit();
                match target {
                    ColourTarget::Shape => {
                        if let Some(&Item::Shape(i)) = a.selection.last() {
                            a.editor_mut().objects.items[i].material.color = rgb;
                        }
                    }
                    ColourTarget::Material(key) => key.apply(a.selected_material(), rgb),
                    ColourTarget::Light | ColourTarget::Gel => {
                        if let Some(src) = a.source(a.lights.selected) {
                            if target == ColourTarget::Light {
                                src.colour = Some(rgb);
                                src.is_temperature = false;
                            } else {
                                src.gel = Some(rgb);
                            }
                        }
                    }
                    ColourTarget::Paint => match paint {
                        Some(room_tools::Paint::Wall(i, side)) => {
                            if let Some(wall) = a.s.room.walls.get_mut(i) {
                                wall.colours[side] = rgb;
                            }
                        }
                        Some(room_tools::Paint::Floor) => a.s.floor.color = rgb,
                        None => {}
                    },
                }
                let is_dragging = matches!(s.drag, Some(Drag::Slider));
                if !is_dragging {
                    a.finish_edit();
                }
                s.submit(is_dragging);
                cx.notify();
            })
            .detach();
            picker
        });
        if !state.read(cx).is_open() && state.read(cx).value() != Some(value) {
            state.update(cx, |s, cx| s.set_value(value, w, cx));
        }
        ColorSelect::new(state).xsmall().accessibility_label(label)
    }
}

#[test]
fn picker_preserves_linear_channels_through_srgb() {
    for colour in [[0., 0.003, 1.], [0.01, 0.37, 0.78], [0.5; 3]] {
        let restored = linear_rgb(swatch(colour).into());
        for (a, b) in restored.into_iter().zip(colour) {
            assert!((a - b).abs() < 1e-5);
        }
    }
}

#[test]
fn inspector_numbers_distinguish_small_material_changes_and_bright_lights() {
    for (field, value, expected) in [
        (Field::Finish(surfaces::Param::Radius), 0.00005, "0.00005"),
        (Field::Finish(surfaces::Param::Coat), 0.702, "0.702"),
        (Field::Finish(surfaces::Param::Ior), 1.5, "1.50"),
        (Field::Intensity, 0., "0.00"),
        (Field::Intensity, 1e8, "100000000"),
        (Field::Intensity, 463.16_f32 + 0.01, "463.17"),
        (Field::Intensity, 250.125, "250.125"),
        (Field::Intensity, 0.000001, "1.00e-6"),
    ] {
        assert_eq!(field.display(value), expected);
    }
}

#[test]
fn sample_entry_round_trips_supported_counts_and_rejects_other_values() {
    let mut input = Scrub {
        field: Field::SamplePower,
        start: 0.,
        value: 0.,
        min: 0.,
        max: scene::MAX_SAMPLE_POWER as f32,
        step: 0.1,
        is_dragged: false,
    };
    for power in 0..=scene::MAX_SAMPLE_POWER {
        input.value = power as f32;
        let count = (1u32 << power).to_string();
        assert_eq!(input.initial(), count);
        assert_eq!(input.parse(&count), Some(input.value));
    }
    for text in ["0", "3", "4.5", "-2", "8192", "NaN"] {
        assert_eq!(input.parse(text), None);
    }
}

#[test]
fn physical_camera_ratio_entry() {
    let input = Scrub {
        field: Field::Ratio,
        start: 0.,
        value: 1.5,
        min: 0.2,
        max: 5.,
        step: 0.01,
        is_dragged: false,
    };
    for (text, value) in [
        ("16:9", Some(16. / 9.)),
        ("2 : 3", Some(2. / 3.)),
        ("1.25", Some(1.25)),
        ("1:0", None),
        ("-3:-2", None),
    ] {
        assert_eq!(input.parse(text), value);
    }
}

#[test]
fn physical_camera_drag_uses_active_lens() {
    let mut app = App::new().unwrap();
    for sharp in [true, false] {
        app.nav.is_sharp_preview = sharp;
        for field in [Field::Focus, Field::Aperture] {
            assert_eq!(field.is_display_only(&app), sharp);
        }
        assert!(Field::Exposure.is_display_only(&app));
        assert!(!Field::Focal.is_display_only(&app));
    }
}
