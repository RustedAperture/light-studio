use serde::{Deserialize, Serialize};

pub(crate) static PRESETS: std::sync::LazyLock<std::collections::BTreeMap<String, Material>> =
    std::sync::LazyLock::new(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../docs/material-presets.json")).unwrap();
        serde_json::from_value(data["presets"].clone()).unwrap()
    });

pub const LAYER_ROWS: usize = 12;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Effects {
    pub edge_tint: [f32; 3],
    pub anisotropy: f32,
    pub rotation: f32,
    pub tint: Option<[f32; 3]>,
    pub depth_m: f32,
    pub volume: f32,
    pub volume_g: f32,
    pub is_dispersive: bool,
    pub abbe: f32,
    pub radius_scale: [f32; 3],
    pub scatter_g: f32,
    pub coat_anisotropy: f32,
    pub fuzz: f32,
    pub fuzz_colour: [f32; 3],
    pub fuzz_roughness: f32,
    pub is_thin: bool,
    pub opacity: f32,
    pub thickness_mm: f32,
}
impl Effects {
    const DEFAULT: Self = Self {
        edge_tint: [1.; 3],
        anisotropy: 0.,
        rotation: 0.,
        tint: None,
        depth_m: 1.,
        volume: 0.,
        volume_g: 0.,
        is_dispersive: false,
        abbe: 50.,
        radius_scale: [1.; 3],
        scatter_g: 0.,
        coat_anisotropy: 0.,
        fuzz: 0.,
        fuzz_colour: [1.; 3],
        fuzz_roughness: 0.5,
        is_thin: false,
        opacity: 1.,
        thickness_mm: 1.,
    };
    fn is_default(&self) -> bool {
        *self == Self::DEFAULT
    }
    fn is_valid(self) -> bool {
        (-180.0..=180.).contains(&self.rotation)
            && (0.001..=100.).contains(&self.depth_m)
            && (1.0..=200.).contains(&self.abbe)
            && (0.001..=1000.).contains(&self.thickness_mm)
            && self
                .radius_scale
                .into_iter()
                .all(|v| (0.01..=10.).contains(&v))
            && [self.volume_g, self.scatter_g]
                .into_iter()
                .all(|v| (-0.99..=0.99).contains(&v))
            && self
                .edge_tint
                .into_iter()
                .chain(self.tint.into_iter().flatten())
                .chain(self.fuzz_colour)
                .chain([
                    self.anisotropy,
                    self.volume,
                    self.coat_anisotropy,
                    self.fuzz,
                    self.fuzz_roughness,
                    self.opacity,
                ])
                .all(|v| (0.0..=1.).contains(&v))
    }
}
impl Default for Effects {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(from = "StoredMaterial")]
pub struct Material {
    #[serde(skip_serializing_if = "Effects::is_default")]
    pub effects: Effects,
    pub color: [f32; 3],
    pub emission_colour: [f32; 3],
    pub luminance: f32,
    pub is_two_sided: bool,
    pub roughness: f32,
    pub diffuse_roughness: Option<f32>,
    pub reflectivity: f32,
    pub translucency: f32,
    pub tint_strength: f32,
    pub specular: f32,
    pub ior: f32,
    pub scatter_depth: f32,
    pub scatter_intensity: f32,
    pub light_absorption: f32,
    pub under_colour: Option<[f32; 3]>,
    pub coat: f32,
    pub coat_roughness: f32,
    pub coat_ior: f32,
    pub coat_colour: [f32; 3],
}

#[derive(Deserialize, Default)]
enum LegacyFinish {
    #[default]
    Standard,
    #[serde(alias = "Mirror")]
    Reflective,
    Glass,
}

#[derive(Deserialize)]
struct StoredMaterial {
    #[serde(default)]
    effects: Effects,
    emission_colour: Option<[f32; 3]>,
    luminance: Option<f32>,
    is_two_sided: Option<bool>,
    color: [f32; 3],
    #[serde(default)]
    finish: LegacyFinish,
    tint: Option<[f32; 3]>,
    optical_roughness: Option<f32>,
    roughness: Option<f32>,
    diffuse_roughness: Option<f32>,
    reflectivity: Option<f32>,
    translucency: Option<f32>,
    tint_strength: Option<f32>,
    specular: Option<f32>,
    ior: Option<f32>,
    scatter_depth: Option<f32>,
    scatter_intensity: Option<f32>,
    light_absorption: Option<f32>,
    under_colour: Option<[f32; 3]>,
    coat: Option<f32>,
    coat_roughness: Option<f32>,
    coat_ior: Option<f32>,
    coat_colour: Option<[f32; 3]>,
}

impl From<StoredMaterial> for Material {
    fn from(old: StoredMaterial) -> Self {
        let mut m = Self::new(old.color);
        m.effects = old.effects;
        m.emission_colour = old.emission_colour.unwrap_or([1.; 3]);
        m.luminance = old.luminance.unwrap_or(0.);
        m.is_two_sided = old.is_two_sided.unwrap_or(false);
        m.diffuse_roughness = old.diffuse_roughness;
        m.roughness = old.roughness.unwrap_or(m.roughness);
        m.ior = old.ior.unwrap_or(m.ior);
        m.tint_strength = old.tint_strength.unwrap_or(1.);
        m.under_colour = old.under_colour;
        m.light_absorption = old.light_absorption.unwrap_or(0.);
        m.scatter_depth = old.scatter_depth.unwrap_or(0.);
        m.scatter_intensity = old.scatter_intensity.unwrap_or(m.scatter_intensity);
        m.specular = old.specular.unwrap_or(m.specular);
        m.coat = old.coat.unwrap_or(0.);
        m.coat_ior = old.coat_ior.unwrap_or(m.ior);
        m.coat_colour = old.coat_colour.unwrap_or([1.; 3]);
        m.coat_roughness = old.coat_roughness.unwrap_or(m.coat_roughness);
        m.reflectivity = old.reflectivity.unwrap_or(0.);
        m.translucency = old.translucency.unwrap_or(0.);
        if !matches!(old.finish, LegacyFinish::Standard) {
            m.color = old.tint.unwrap_or([1.; 3]);
            m.roughness = old.optical_roughness.unwrap_or(0.);
            if matches!(old.finish, LegacyFinish::Glass) {
                m.translucency = 1.;
                m.scatter_depth = 0.;
            } else {
                m.reflectivity = 1.;
                m.scatter_intensity = 0.65 * (m.scatter_depth / 0.02).min(1.);
                if m.scatter_depth == 0. {
                    m.scatter_intensity = 0.65;
                }
            }
        }
        m
    }
}

pub const IOR_RANGE: std::ops::RangeInclusive<f32> = 1.0..=4.;
pub const fn glass_index() -> f32 {
    1.5
}

impl Material {
    pub const OBJECT: Self = Self::new([0.72; 3]);
    pub const FIGURE: Self = Self::new([0.64; 3]);
    pub const FLOOR: Self = Self::new([0.48; 3]);

    pub const fn new(color: [f32; 3]) -> Self {
        Self {
            effects: Effects::DEFAULT,
            color,
            emission_colour: [1.; 3],
            luminance: 0.,
            is_two_sided: false,
            ior: glass_index(),
            scatter_depth: 0.,
            light_absorption: 0.,
            under_colour: None,
            roughness: 1.,
            diffuse_roughness: None,
            reflectivity: 0.,
            translucency: 0.,
            tint_strength: 1.,
            specular: 1.,
            scatter_intensity: 0.65,
            coat: 0.,
            coat_roughness: 0.12,
            coat_ior: 1.5,
            coat_colour: [1.; 3],
        }
    }
    pub fn original_figure() -> Self {
        Self::new([0.39, 0.58, 0.74])
    }
    pub fn original_floor() -> Self {
        Self::new([0.46, 0.48, 0.52])
    }

    pub fn is_valid(self) -> bool {
        self.effects.is_valid()
            && (0.0..=1e8).contains(&self.luminance)
            && (0.0..=0.5).contains(&self.scatter_depth)
            && (0.0..=16.).contains(&self.tint_strength)
            && IOR_RANGE.contains(&self.ior)
            && IOR_RANGE.contains(&self.coat_ior)
            && self
                .color
                .into_iter()
                .chain(self.under_colour.into_iter().flatten())
                .chain(self.emission_colour)
                .chain(self.coat_colour)
                .chain(self.diffuse_roughness)
                .chain([
                    self.roughness,
                    self.reflectivity,
                    self.translucency,
                    self.specular,
                    self.scatter_intensity,
                    self.light_absorption,
                    self.coat,
                    self.coat_roughness,
                ])
                .all(|v| (0.0..=1.).contains(&v))
    }

    pub fn emission(self) -> glam::Vec3 {
        let rgb = glam::Vec3::from_array(self.emission_colour);
        let y = rgb.dot(crate::lighting::LUMA);
        if y > 0. {
            rgb / y * self.luminance
        } else {
            glam::Vec3::ZERO
        }
    }
    pub fn layers(self) -> [[f32; 4]; LAYER_ROWS] {
        let e = self.effects;
        let unit = crate::scene::METRES_PER_UNIT;
        let tint = e.tint.unwrap_or(self.color);
        let density = if e.tint.is_some() {
            unit / e.depth_m
        } else {
            self.tint_strength
        };
        let [r, g, b] = self.under_colour.unwrap_or(self.color);
        [
            [r, g, b, self.light_absorption],
            [
                self.reflectivity,
                self.translucency,
                self.specular,
                self.scatter_intensity,
            ],
            [self.scatter_depth, self.coat, self.coat_roughness, density],
            self.emission().extend(self.is_two_sided.into()).to_array(),
            glam::Vec3::from_array(self.coat_colour)
                .extend(self.coat_ior)
                .to_array(),
            [self.diffuse_roughness.unwrap_or(self.roughness), 0., 0., 0.],
            [e.edge_tint[0], e.edge_tint[1], e.edge_tint[2], e.anisotropy],
            [tint[0], tint[1], tint[2], e.tint.is_some().into()],
            [
                e.volume * unit / e.depth_m,
                e.volume_g,
                if e.is_dispersive { 1. / e.abbe } else { 0. },
                e.rotation.to_radians(),
            ],
            [
                e.radius_scale[0],
                e.radius_scale[1],
                e.radius_scale[2],
                e.scatter_g,
            ],
            [e.fuzz_colour[0], e.fuzz_colour[1], e.fuzz_colour[2], e.fuzz],
            [
                e.fuzz_roughness,
                e.coat_anisotropy,
                if e.is_thin { e.opacity } else { 1. },
                if e.is_thin {
                    e.thickness_mm / (1000. * unit)
                } else {
                    0.
                },
            ],
        ]
    }

    pub fn record(self) -> [f32; 4] {
        let [r, g, b] = self.color;
        [r, g, b, self.roughness]
    }

    pub fn kind(self) -> f32 {
        if self.translucency == 0. {
            0.
        } else if self.effects.is_thin {
            3.
        } else {
            2.
        }
    }
}

#[test]
fn material_effects_round_trip_and_pack_in_scene_units() {
    let mut m = Material::OBJECT;
    m.translucency = 0.8;
    m.effects = Effects {
        is_thin: true,
        thickness_mm: 2.5,
        opacity: 0.35,
        rotation: 90.,
        anisotropy: 0.8,
        coat_anisotropy: 0.4,
        tint: Some([0.7, 0.3, 1.]),
        depth_m: 0.25,
        is_dispersive: true,
        abbe: 20.,
        volume: 0.5,
        volume_g: -0.2,
        radius_scale: [1., 0.5, 2.],
        scatter_g: 0.2,
        fuzz: 0.25,
        ..Effects::default()
    };
    let loaded: Material = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(loaded, m);
    assert!(loaded.is_valid());
    let unit = crate::scene::METRES_PER_UNIT;
    let rows = loaded.layers();
    assert_eq!(loaded.kind(), 3.);
    assert_eq!(rows[6][3], 0.8);
    assert_eq!(rows[7], [0.7, 0.3, 1., 1.]);
    assert_eq!(
        rows[8],
        [2. * unit, -0.2, 0.05, std::f32::consts::FRAC_PI_2]
    );
    assert_eq!(rows[9], [1., 0.5, 2., 0.2]);
    assert_eq!(rows[10][3], 0.25);
    assert_eq!(rows[11], [0.5, 0.4, 0.35, 2.5 / (1000. * unit)]);
    m.effects.is_thin = false;
    assert_eq!(m.kind(), 2.);
    assert_eq!(m.layers()[11], [0.5, 0.4, 1., 0.]);
    m.effects.abbe = 0.;
    assert!(!m.is_valid());
}
