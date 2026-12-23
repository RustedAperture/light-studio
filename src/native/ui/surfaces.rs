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
    Anisotropy,
    GrainRotation,
    Depth,
    Volume,
    VolumeG,
    Abbe,
    RadiusScale(usize),
    ScatterG,
    CoatAnisotropy,
    Fuzz,
    FuzzRoughness,
    Opacity,
    Thickness,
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
            Anisotropy => &mut m.effects.anisotropy,
            GrainRotation => &mut m.effects.rotation,
            Depth => &mut m.effects.depth_m,
            Volume => &mut m.effects.volume,
            VolumeG => &mut m.effects.volume_g,
            Abbe => &mut m.effects.abbe,
            RadiusScale(i) => &mut m.effects.radius_scale[i],
            ScatterG => &mut m.effects.scatter_g,
            CoatAnisotropy => &mut m.effects.coat_anisotropy,
            Fuzz => &mut m.effects.fuzz,
            FuzzRoughness => &mut m.effects.fuzz_roughness,
            Opacity => &mut m.effects.opacity,
            Thickness => &mut m.effects.thickness_mm,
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
            GrainRotation => [-180., 180.],
            Depth => [0.001, 100.],
            VolumeG | ScatterG => [-0.99, 0.99],
            Abbe => [1., 200.],
            RadiusScale(_) => [0.01, 10.],
            Thickness => [0.001, 1000.],
            Radius => [0., 0.5],
            Luminance => [0., 1e8],
            _ => [0., 1.],
        }
    }
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Colour {
    Base,
    Edge,
    Tint,
    Fibre,
    Under,
    Finish,
    Emission,
}
impl Colour {
    fn read(self, m: &Material) -> [f32; 3] {
        match self {
            Self::Base => m.color,
            Self::Edge => m.effects.edge_tint,
            Self::Tint => m.effects.tint.unwrap_or(m.color),
            Self::Fibre => m.effects.fuzz_colour,
            Self::Under => m.under_colour.unwrap_or(m.color),
            Self::Finish => m.coat_colour,
            Self::Emission => m.emission_colour,
        }
    }
    pub fn apply(self, m: &mut Material, linear: [f32; 3]) {
        match self {
            Self::Base => m.color = linear,
            Self::Edge => m.effects.edge_tint = linear,
            Self::Tint => m.effects.tint = Some(linear),
            Self::Fibre => m.effects.fuzz_colour = linear,
            Self::Under => m.under_colour = Some(linear),
            Self::Finish => m.coat_colour = linear,
            Self::Emission => m.emission_colour = linear,
        }
    }
}
#[derive(Default)]
pub struct Inspector {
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
impl Param {
    pub fn tip(self) -> Div {
        let (section, key) =
            match self {
                Metalness => ("Base", "Metalness"),
                Roughness => ("Surface", "Surface roughness (specular)"),
                Ior => ("Surface", "Index of refraction"),
                Diffuse => ("Base", "Diffuse roughness"),
                Specular => ("Surface", "Specular weight"),
                Absorption => return div().child(help(
                    "absorption",
                    "Light absorption",
                    "Darkens light travelling inside the material, especially along longer paths.",
                )),
                Anisotropy => ("Surface", "Anisotropy"),
                Transmission => ("Transmission", "Transmission weight"),
                Volume => ("Transmission", "Volume scattering"),
                VolumeG => ("Transmission", "Scattering anisotropy"),
                Scatter => ("Subsurface", "Weight"),
                ScatterG => ("Subsurface", "Anisotropy"),
                Coat => ("Clear coat", "Weight"),
                CoatIor => ("Clear coat", "IOR"),
                CoatRoughness => ("Clear coat", "Roughness"),
                CoatAnisotropy => ("Clear coat", "Anisotropy"),
                Fuzz => ("Fuzz", "Weight"),
                FuzzRoughness => ("Fuzz", "Roughness"),
                Opacity => ("Geometry", "Opacity"),
                _ => return div(),
            };
        controls::setting_tip(controls::MATERIAL, section, key)
    }
}
impl Studio {
    fn material_colour(
        &mut self,
        colour: Colour,
        label: &'static str,
        m: &Material,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let select = self.colour_select(
            controls::ColourTarget::Material(colour),
            colour.read(m),
            label,
            w,
            cx,
        );
        row()
            .h(px(26.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(row().gap(px(2.)).child(label).when(
                        matches!(colour, Colour::Base | Colour::Edge),
                        |d| {
                            d.child(controls::setting_tip(
                                controls::MATERIAL,
                                if colour == Colour::Base {
                                    "Base"
                                } else {
                                    "Surface"
                                },
                                label,
                            ))
                        },
                    )),
            )
            .child(
                div()
                    .w(px(if colour == Colour::Edge { 94. } else { 114. }))
                    .child(select),
            )
    }
    fn material_value(
        &mut self,
        m: &Material,
        param: Param,
        label: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut copy = *m;
        let value = *param.value(&mut copy);
        let field = Field::Finish(param);
        if matches!(
            param,
            GrainRotation | Depth | Radius | Thickness | Abbe | Luminance
        ) {
            return row().child(div().flex_1().child(label)).child(
                row()
                    .w(px(110.))
                    .child(self.number(field, value, param.range(), cx)),
            );
        }
        self.control(field, label, value, param.range(), w, cx)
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
        let m = *self.app.selected_material();
        let current = PRESETS
            .iter()
            .find(|(_, v)| **v == m)
            .map_or("Custom", |(name, _)| name.as_str());
        let mut body =
            stack().child(
                row()
                    .justify_between()
                    .child("Preset")
                    .child(div().w(gpui::relative(0.55)).child(dropdown(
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
        macro_rules! value {
            ($p:expr,$label:literal) => {
                self.material_value(&m, $p, $label, w, cx)
            };
        }
        macro_rules! colour {
            ($p:ident,$label:literal) => {
                self.material_colour(Colour::$p, $label, &m, w, cx)
            };
        }
        body = body
            .child(colour!(Base, "Base colour"))
            .child(value!(Metalness, "Metalness"))
            .child(value!(Roughness, "Roughness"));
        if m.reflectivity < 1. {
            body = body.child(value!(Ior, "Dielectric IOR"));
        }
        let mut body = stack().gap_0().child(body.py(px(10.)));
        for (id, param, default) in [
            ("Diffuse", None, 0.),
            ("Anisotropy", None, 0.),
            ("Transmission", Some(Transmission), 0.5),
            ("Subsurface scattering", Some(Scatter), 0.65),
            ("Clear coat", Some(Coat), 0.5),
            ("Fuzz", Some(Fuzz), 0.5),
            ("Thin-walled", Some(Opacity), 1.),
            ("Emission", Some(Luminance), 10.),
        ] {
            let switch = param.map(|p| {
                let mut copy = m;
                let strength = *p.value(&mut copy);
                let is_enabled = if p == Opacity {
                    m.effects.is_thin
                } else {
                    strength > 0. && (p != Scatter || m.scatter_depth > 0.)
                };
                controls::toggle(
                    id,
                    id,
                    is_enabled,
                    cx.listener(move |s, on: &bool, _, cx| {
                        if p == Opacity {
                            s.edit(cx, |a| a.selected_material().effects.is_thin = *on);
                            return;
                        }
                        let strengths = &mut s.desk.surfaces.strengths;
                        let next = if *on {
                            strengths.get(&p).copied().unwrap_or(default)
                        } else {
                            strengths.insert(p, strength);
                            0.
                        };
                        s.edit(cx, |a| {
                            let m = a.selected_material();
                            *p.value(m) = next;
                            if p == Scatter && *on && m.scatter_depth == 0. {
                                m.scatter_depth = 0.001 / M;
                            }
                        });
                    }),
                )
                .into_any_element()
            });
            let mut effect = stack().text_size(px(11.5)).pl(px(10.)).pb(px(10.));
            if self.desk.folds.get(id).copied().unwrap_or(false) {
                effect = match id {
                    "Diffuse" => effect
                        .child(check(
                            "Separate diffuse roughness",
                            m.diffuse_roughness.is_some(),
                            cx,
                            |a, on| {
                                let mat = a.selected_material();
                                mat.diffuse_roughness = on.then_some(mat.roughness);
                            },
                        ))
                        .child(value!(Diffuse, "Diffuse roughness"))
                        .child(value!(Specular, "Specular weight"))
                        .child(value!(Absorption, "Light absorption"))
                        .child(colour!(Edge, "Metallic edge tint")),
                    "Anisotropy" => effect
                        .child(value!(Anisotropy, "Anisotropy"))
                        .child(value!(GrainRotation, "Rotation")),
                    "Transmission" => {
                        let advanced = stack()
                            .child(value!(Depth, "Depth"))
                            .child(value!(Volume, "Volume scattering"))
                            .child(value!(VolumeG, "Scattering anisotropy"))
                            .child(check("Dispersion", m.effects.is_dispersive, cx, |a, on| {
                                a.selected_material().effects.is_dispersive = on
                            }))
                            .child(value!(Abbe, "Abbe number"));
                        effect
                            .child(value!(Transmission, "Weight"))
                            .child(colour!(Tint, "Tint"))
                            .child(self.desk.group(
                                "transmission-advanced",
                                "Advanced",
                                true,
                                false,
                                advanced,
                                cx,
                            ))
                    }
                    "Subsurface scattering" => {
                        let mut channels = row().child("RGB radius scale");
                        for (i, c) in [0xff8c80, 0x83e3a6, 0x8ec5ff].into_iter().enumerate() {
                            let param = RadiusScale(i);
                            channels =
                                channels.child(row().min_w_0().flex_1().text_color(rgb(c)).child(
                                    self.number(
                                        Field::Finish(param),
                                        m.effects.radius_scale[i],
                                        param.range(),
                                        cx,
                                    ),
                                ));
                        }
                        let advanced = stack()
                            .child(channels)
                            .child(value!(ScatterG, "Anisotropy"));
                        effect
                            .child(value!(Scatter, "Weight"))
                            .child(colour!(Under, "Colour"))
                            .child(value!(Radius, "Radius"))
                            .child(self.desk.group(
                                "scatter-advanced",
                                "Advanced",
                                true,
                                false,
                                advanced,
                                cx,
                            ))
                    }
                    "Clear coat" => {
                        let advanced = value!(CoatAnisotropy, "Anisotropy");
                        effect
                            .child(colour!(Finish, "Colour"))
                            .child(value!(Coat, "Strength"))
                            .child(value!(CoatRoughness, "Roughness"))
                            .child(value!(CoatIor, "IOR"))
                            .child(self.desk.group(
                                "coat-advanced",
                                "Advanced",
                                true,
                                false,
                                advanced,
                                cx,
                            ))
                    }
                    "Fuzz" => effect
                        .child(value!(Fuzz, "Weight"))
                        .child(colour!(Fibre, "Colour"))
                        .child(value!(FuzzRoughness, "Roughness")),
                    "Thin-walled" => effect
                        .child(value!(Opacity, "Opacity"))
                        .child(value!(Thickness, "Sheet thickness")),
                    "Emission" => effect
                        .child(colour!(Emission, "Colour"))
                        .child(value!(Luminance, "Intensity"))
                        .child(check("Two-sided", m.is_two_sided, cx, |a, v| {
                            a.selected_material().is_two_sided = v
                        })),
                    _ => unreachable!(),
                };
            }
            body = body.child(
                self.desk
                    .group_with(id, id, false, false, effect, switch, cx),
            );
        }
        body.child(controls::guide(
            &self.desk,
            "surfaces-guide",
            controls::MATERIAL,
            cx,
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
