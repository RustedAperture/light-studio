use super::*;
use controls::{check, help, stack};
use material::{Material, PRESETS};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Param {
    Metalness,
    Roughness,
    Ior,
    Diffuse,
    Specular,
    Absorption,
    Transmission,
    Tint,
    Scatter,
    Radius,
    Coat,
    CoatRoughness,
    CoatIor,
    Luminance,
}
use Param::*;
impl Param {
    pub fn value(self, m: &mut Material) -> &mut f32 {
        match self {
            Metalness => &mut m.reflectivity,
            Roughness => &mut m.roughness,
            Ior => &mut m.ior,
            Diffuse => m.diffuse_roughness.get_or_insert(m.roughness),
            Specular => &mut m.specular,
            Absorption => &mut m.light_absorption,
            Transmission => &mut m.translucency,
            Tint => &mut m.tint_strength,
            Scatter => &mut m.scatter_intensity,
            Radius => &mut m.scatter_depth,
            Coat => &mut m.coat,
            CoatRoughness => &mut m.coat_roughness,
            CoatIor => &mut m.coat_ior,
            Luminance => &mut m.luminance,
        }
    }
    fn range(self) -> [f32; 2] {
        match self {
            Ior | CoatIor => [1., 4.],
            Tint => [0., 16.],
            Radius => [0., 0.5],
            Luminance => [0., 1e8],
            _ => [0., 1.],
        }
    }
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Colour {
    Base,
    Under,
    Finish,
    Emission,
}
impl Colour {
    fn read(self, m: &Material) -> [f32; 3] {
        match self {
            Self::Base => m.color,
            Self::Under => m.under_colour.unwrap_or(m.color),
            Self::Finish => m.coat_colour,
            Self::Emission => m.emission_colour,
        }
    }
    pub fn apply(self, m: &mut Material, linear: [f32; 3]) {
        match self {
            Self::Base => m.color = linear,
            Self::Under => m.under_colour = Some(linear),
            Self::Finish => m.coat_colour = linear,
            Self::Emission => m.emission_colour = linear,
        }
    }
}
#[derive(Default)]
pub struct Inspector {
    is_advanced: bool,
    strengths: HashMap<Param, f32>,
    surface: Option<(Option<Item>, Option<room::PaneId>)>,
}
impl App {
    pub fn selected_material(&mut self) -> &mut Material {
        if let Some((i, j)) = self.pane
            && let Some(o) = self
                .s
                .room
                .walls
                .get_mut(i)
                .and_then(|w| w.openings.get_mut(j))
            && !o.is_door
        {
            return &mut o.pane;
        }
        match self.selection.last().copied() {
            Some(Item::Shape(i)) => {
                &mut self.editors[self.s.is_study as usize].objects.items[i].material
            }
            Some(Item::Figure(i)) => &mut self.s.figures[i].pose_mut().material,
            None => &mut self.s.floor,
        }
    }
    pub fn surface_title(&mut self) -> String {
        if let Some(id) = self.pane {
            if let Some(n) = self.s.room.panes().position(|(p, _)| p == id) {
                return format!("Window {}", n + 1);
            }
            self.pane = None;
        }
        self.selection.last().map_or_else(
            || "Floor".into(),
            |&item| scene_panel::item_name(self, item),
        )
    }
    fn default_material(&self) -> Material {
        if self.pane.is_some() {
            return room::glass();
        }
        match self.selection.last() {
            Some(Item::Figure(_)) => Material::FIGURE,
            Some(Item::Shape(_)) => Material::OBJECT,
            None => Material::FLOOR,
        }
    }
}
fn tip(section: &str, key: &'static str) -> impl IntoElement {
    let text = match key {
        "Light absorption" => {
            "Darkens light travelling inside the material, especially along longer paths."
        }
        "Transmission tint" => {
            "Controls how strongly the base colour filters transmitted light. Zero leaves it untinted."
        }
        "Two-sided" => "Emit from the back of the surface as well as the front.",
        _ => return controls::setting_tip(controls::MATERIAL, section, key),
    };
    let title = format!("{section} · {key}");
    div().child(help(gpui::SharedString::from(title.clone()), title, text))
}
impl Studio {
    fn material_colour(
        &mut self,
        colour: Colour,
        section: &'static str,
        key: &'static str,
        m: &Material,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let select = self.colour_select(
            controls::ColourTarget::Material(colour),
            colour.read(m),
            key,
            w,
            cx,
        );
        row()
            .child(div().flex_1().child(key))
            .child(div().w(px(168.)).child(select))
            .child(tip(section, key))
    }
    pub fn material_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let target = (self.app.selection.last().copied(), self.app.pane);
        let inspector = &mut self.desk.surfaces;
        if inspector.surface != Some(target) {
            inspector.surface = Some(target);
            inspector.strengths.clear();
            self.desk
                .colours
                .retain(|target, _| !matches!(target, controls::ColourTarget::Material(_)));
        }
        let mut m = *self.app.selected_material();
        let current = PRESETS
            .iter()
            .find(|(_, v)| **v == m)
            .map_or("Custom", |(name, _)| name.as_str());
        let mut body =
            stack().child(
                row()
                    .child("Preset")
                    .child(div().flex_1().child(dropdown(
                        controls::selector("Preset", current.to_owned()),
                        PRESETS.iter().map(|(name, v)| (name.clone(), *v == m, *v)),
                        cx,
                        |s, preset, _, cx| {
                            s.desk.surfaces.strengths.clear();
                            s.edit(cx, |a| *a.selected_material() = preset);
                        },
                    )))
                    .child(icon_button("rotate-ccw", "Reset material", false).on_click(
                        cx.listener(|s, _, _, cx| {
                            s.desk.surfaces.strengths.clear();
                            s.edit(cx, |a| *a.selected_material() = a.default_material());
                        }),
                    )),
            );
        body = body.child(self.material_colour(Colour::Base, "Base", "Base colour", &m, w, cx));
        for (param, label, section, key) in [
            (Metalness, "Metalness", "Base", "Metalness"),
            (
                Roughness,
                "Roughness",
                "Surface",
                "Surface roughness (specular)",
            ),
            (Ior, "Dielectric IOR", "Surface", "Index of refraction"),
        ] {
            if param == Ior && m.reflectivity == 1. {
                continue;
            }
            body = body.child(
                row()
                    .child(
                        self.control(
                            Field::Finish(param),
                            label,
                            *param.value(&mut m),
                            param.range(),
                            w,
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(tip(section, key)),
            );
        }
        let is_advanced = self.desk.surfaces.is_advanced;
        let mut advanced = stack();
        if is_advanced {
            advanced = advanced.child(check(
                "Separate diffuse roughness",
                m.diffuse_roughness.is_some(),
                cx,
                |a, on| {
                    let mat = a.selected_material();
                    mat.diffuse_roughness = on.then_some(mat.roughness);
                },
            ));
            for (param, label, section) in [
                (Diffuse, "Diffuse roughness", "Base"),
                (Specular, "Specular weight", "Surface"),
                (Absorption, "Light absorption", "Surface"),
            ] {
                if param == Diffuse && m.diffuse_roughness.is_none() {
                    continue;
                }
                advanced = advanced.child(
                    row()
                        .child(
                            self.control(
                                Field::Finish(param),
                                label,
                                *param.value(&mut m),
                                param.range(),
                                w,
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(tip(section, label)),
                );
            }
        }
        body = body.child(controls::disclosure(
            "Advanced",
            is_advanced,
            advanced,
            cx,
            |d| &mut d.surfaces.is_advanced,
        ));
        for (param, title, default) in [
            (Transmission, "Transmission", 0.5),
            (Scatter, "Subsurface scattering", 0.65),
            (Coat, "Clear coat", 0.5),
            (Luminance, "Emission", 1.),
        ] {
            let value = *param.value(&mut m);
            let on = value > 0.;
            body = body.child(
                row()
                    .pt(px(3.))
                    .border_t_1()
                    .border_color(rgba(0xffffff1a))
                    .justify_between()
                    .child(heading(title))
                    .child(
                        Switch::new(title)
                            .xsmall()
                            .checked(on)
                            .color(rgb(GOLD))
                            .accessibility_label(title)
                            .on_change(cx.listener(move |s, on: &bool, _, cx| {
                                let strengths = &mut s.desk.surfaces.strengths;
                                let next = if *on {
                                    strengths.get(&param).copied().unwrap_or(default)
                                } else {
                                    strengths.insert(param, value);
                                    0.
                                };
                                s.edit(cx, |a| *param.value(a.selected_material()) = next);
                            })),
                    ),
            );
            if !on {
                continue;
            }
            let (section, sliders): (_, &[_]) = match param {
                Transmission => (
                    "Transmission",
                    &[
                        (Transmission, "Weight", "Transmission weight"),
                        (Tint, "Tint", "Transmission tint"),
                    ],
                ),
                Scatter => (
                    "Subsurface",
                    &[(Scatter, "Weight", "Weight"), (Radius, "Radius", "Radius")],
                ),
                Coat => (
                    "Clear coat",
                    &[
                        (Coat, "Strength", "Weight"),
                        (CoatRoughness, "Roughness", "Roughness"),
                        (CoatIor, "IOR", "IOR"),
                    ],
                ),
                _ => ("Emission", &[(Luminance, "Luminance", "Intensity")]),
            };
            if param != Transmission {
                let colour = match param {
                    Scatter => Colour::Under,
                    Coat => Colour::Finish,
                    _ => Colour::Emission,
                };
                body = body.child(self.material_colour(colour, section, "Colour", &m, w, cx));
            }
            for &(p, label, key) in sliders {
                body = body.child(
                    row()
                        .child(
                            self.control(
                                Field::Finish(p),
                                label,
                                *p.value(&mut m),
                                p.range(),
                                w,
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(tip(section, key)),
                );
            }
            if param == Scatter && m.under_colour.is_some() {
                body = body.child(action("Match base").on_click(cx.listener(|s, _, _, cx| {
                    s.edit(cx, |a| a.selected_material().under_colour = None)
                })));
            }
            if param == Luminance {
                body = body.child(
                    row()
                        .child(check("Two-sided", m.is_two_sided, cx, |a, v| {
                            a.selected_material().is_two_sided = v
                        }))
                        .child(tip(section, "Two-sided")),
                );
            }
        }
        body.child(controls::guide(
            controls::MATERIAL,
            self.desk.is_material_guide_open,
            cx,
            |d| &mut d.is_material_guide_open,
        ))
    }
}

#[test]
fn pane_material_edits_leave_the_floor_intact_and_undo_to_glass() {
    use glam::Vec2;
    let mut a = App::new().unwrap();
    a.choose(None, false);
    let floor = a.s.floor;
    a.s.room.walls = vec![room::Wall {
        start: Vec2::ZERO,
        end: Vec2::X * 5.,
        colours: [[0.5; 3]; 2],
        openings: vec![room::Opening {
            min: Vec2::splat(0.2),
            max: Vec2::splat(0.8),
            pane: room::glass(),
            is_door: false,
            is_open: false,
        }],
    }];
    a.pane = Some((0, 0));
    for (name, material) in PRESETS.iter() {
        a.begin_edit();
        *a.selected_material() = *material;
        a.adjust(Field::Finish(Ior), 1.62);
        a.finish_edit();
        let pane = a.s.room.walls[0].openings[0].pane;
        assert_eq!(
            pane,
            Material {
                ior: 1.62,
                ..*material
            },
            "{name}"
        );
        assert_eq!(a.s.floor, floor);
        a.undo();
        assert_eq!(a.s.room.walls[0].openings[0].pane, room::glass());
    }
}
