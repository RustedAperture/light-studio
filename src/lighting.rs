use glam::{Vec2, Vec3, vec3};
use std::{f32::consts::PI, sync::Arc};

pub const LUMA: Vec3 = vec3(0.2126, 0.7152, 0.0722);
use crate::scene::METRES_PER_UNIT;

pub const MAX_LAMPS: usize = 8;
pub const LAMP_FLOATS: usize = 28;
pub const MASK_PIXELS: usize = 256 * 256;

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Source {
    pub is_enabled: bool,
    pub intensity: f32,
    pub kelvin: f32,
    #[serde(default, deserialize_with = "read_colour")]
    pub colour: Option<[f32; 3]>,
    #[serde(default)]
    pub is_temperature: bool,
    #[serde(default, deserialize_with = "read_colour")]
    pub gel: Option<[f32; 3]>,
    #[serde(default)]
    pub gel_strength: f32,
    #[serde(default)]
    pub is_gel_bypassed: bool,
}

fn read_colour<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[f32; 3]>, D::Error> {
    use serde::{Deserialize, de::Error};
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Linear([f32; 3]),
        Hex(String),
    }
    match Option::<Input>::deserialize(d)? {
        None => Ok(None),
        Some(Input::Linear(rgb)) => Ok(Some(rgb)),
        Some(Input::Hex(text)) => {
            let hex = text.strip_prefix('#').unwrap_or(&text);
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(D::Error::custom("Expected sRGB #RRGGBB"));
            }
            let packed = u32::from_str_radix(hex, 16).map_err(D::Error::custom)?;
            Ok(Some([16, 8, 0].map(|shift| {
                let c = ((packed >> shift) & 255u32) as f32 / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            })))
        }
    }
}

impl Source {
    pub(crate) fn new(intensity: f32, kelvin: f32) -> Self {
        Self {
            is_enabled: true,
            intensity,
            kelvin,
            colour: None,
            is_temperature: false,
            gel: None,
            gel_strength: 0.,
            is_gel_bypassed: false,
        }
    }

    pub fn is_rgb(self) -> bool {
        self.colour.is_some() && !self.is_temperature
    }

    #[cfg(feature = "native")]
    pub fn set_colour(&mut self, colour: [f32; 3]) {
        self.colour = Some(colour);
        self.is_temperature = false;
    }

    pub fn tint(self) -> Vec3 {
        if self.is_rgb()
            && let Some(rgb) = self.colour
        {
            return Vec3::from_array(rgb);
        }
        // Approximate blackbody colours in linear RGB, with a neutral daylight white point.
        const RAMP: [Vec3; 11] = [
            vec3(1., 0.14, 0.008),
            vec3(1., 0.42, 0.16),
            vec3(1., 0.65, 0.38),
            vec3(1., 0.81, 0.64),
            vec3(1., 0.94, 0.88),
            vec3(0.90, 0.92, 1.),
            vec3(0.77, 0.84, 1.),
            vec3(0.68, 0.78, 1.),
            vec3(0.61, 0.73, 1.),
            vec3(0.56, 0.69, 1.),
            vec3(0.52, 0.66, 1.),
        ];
        let x = (self.kelvin / 1000. - 2.).clamp(0., 10.);
        let i = (x as usize).min(RAMP.len() - 2);
        RAMP[i].lerp(RAMP[i + 1], x - i as f32)
    }

    pub fn emission(self) -> Vec3 {
        if !self.is_enabled {
            return Vec3::ZERO;
        }
        let tint = self.tint();
        let y = tint.dot(LUMA);
        if y <= 0. {
            return Vec3::ZERO;
        }
        let gel = self
            .gel
            .filter(|_| !self.is_gel_bypassed)
            .map(Vec3::from_array)
            .unwrap_or(Vec3::ONE);
        tint / y * self.intensity * Vec3::ONE.lerp(gel, self.gel_strength)
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stencil {
    pub name: String,
    #[serde(with = "crate::project::pixels")]
    pub pixels: Arc<[f32]>,
    pub is_enabled: bool,
    pub offset: Vec2,
    pub scale: f32,
    pub angle: f32,
}

impl Stencil {
    pub fn new(name: String, pixels: Vec<f32>) -> Self {
        assert_eq!(pixels.len(), MASK_PIXELS);
        Self {
            name,
            pixels: pixels.into(),
            is_enabled: true,
            offset: Vec2::ZERO,
            scale: 1.,
            angle: 0.,
        }
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Emitter {
    Point,
    Spot {
        spread: f32,
        stencil: Option<Stencil>,
    },
    Area {
        size: Vec2,
        roll: f32,
        #[serde(default)]
        falloff: f32,
        #[serde(default)]
        is_ring: bool,
        #[serde(default = "ring_width")]
        ring_width: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum AimTarget {
    Mannequin(usize),
    Shape { is_study: bool, index: usize },
}

impl AimTarget {
    pub fn center(
        self,
        figures: &[crate::scene::Mannequin],
        stages: [&[crate::shapes::Shape]; 2],
    ) -> Option<Vec3> {
        match self {
            Self::Mannequin(i) => figures.get(i).map(|f| f.center()),
            Self::Shape { is_study, index } => {
                stages[is_study as usize].get(index).map(|s| s.center)
            }
        }
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lamp {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub is_manual: bool,
    #[serde(default)]
    pub spot_roll: f32,
    // At vertical aim the target vector cannot encode the panel or stencil heading.
    #[serde(default)]
    pub vertical_azimuth: f32,
    #[serde(default)]
    pub follow: Option<AimTarget>,
    #[serde(default = "show_source")]
    pub is_source_visible: bool,
    #[serde(default)]
    pub sharpness: f32,
    #[serde(default)]
    pub is_two_sided: bool,
    #[serde(default)]
    pub is_luminance: bool,
    pub source: Source,
    #[serde(default)]
    pub radius: f32,
    pub position: Vec3,
    pub target: Vec3,
    pub emitter: Emitter,
}

fn show_source() -> bool {
    true
}
fn ring_width() -> f32 {
    0.24
}

#[derive(Clone, Copy, PartialEq)]
pub struct LampOrbit {
    pub distance: f32,
    pub altitude: f32,
    pub azimuth: f32,
}

fn direction(azimuth: f32, altitude: f32) -> Vec3 {
    let (x, z) = azimuth.to_radians().sin_cos();
    let (y, h) = altitude.to_radians().sin_cos();
    // At the poles a tiny negative cosine would flip the panel and stencil.
    let h = h.max(0.);
    vec3(x * h, y, z * h)
}

impl LampOrbit {
    pub fn position(self, target: Vec3) -> Vec3 {
        target + self.distance * direction(self.azimuth, self.altitude)
    }
}

// Integral of the shader edge profile over a uniform emitter. For an
// annulus the radial area term cancels by symmetry about the band centre.
fn profile_mean(falloff: f32, ring: bool) -> f32 {
    if falloff == 0. {
        return 1.;
    }
    let profile = |p: f32| (1. - falloff + falloff * p) * (-9. * falloff.powi(4) * (1. - p)).exp();
    let edge = |i: usize| 1. - ((i as f32 + 0.5) / 32.).powi(2);
    (0..32)
        .map(|i| {
            if ring {
                profile(edge(i))
            } else {
                (0..32).map(|j| profile(edge(i) * edge(j))).sum::<f32>() / 32.
            }
        })
        .sum::<f32>()
        / 32.
}

impl Lamp {
    pub fn label(&self, index: usize) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let kind = match self.emitter {
            Emitter::Point => "Point",
            Emitter::Spot { .. } => "Spot",
            Emitter::Area { .. } => "Area",
        };
        format!("{kind} {}", index + 1)
    }
    pub fn move_to(&mut self, position: Vec3) {
        if self.is_manual {
            self.target += position - self.position;
        }
        self.position = position;
    }
    pub fn toggle_aim(&mut self) {
        self.follow = None;
        self.is_manual = !self.is_manual;
    }
    pub fn rotate(&mut self, angles: Vec3) {
        let distance = self.position.distance(self.target).max(0.01);
        self.vertical_azimuth = angles.y;
        self.target = self.position - distance * direction(angles.y, -angles.x);
        if let Emitter::Area { roll, .. } = &mut self.emitter {
            *roll = angles.z;
        } else {
            self.spot_roll = angles.z;
        }
    }

    pub fn orbit(&self) -> LampOrbit {
        let offset = self.position - self.target;
        LampOrbit {
            distance: offset.length(),
            altitude: offset.y.atan2(offset.x.hypot(offset.z)).to_degrees(),
            azimuth: if offset.x == 0. && offset.z == 0. {
                self.vertical_azimuth
            } else {
                offset.x.atan2(offset.z).to_degrees()
            },
        }
    }

    pub fn spot() -> Self {
        Self {
            name: String::new(),
            is_manual: false,
            spot_roll: 0.,
            vertical_azimuth: 0.,
            follow: None,
            is_source_visible: true,
            sharpness: 0.,
            is_two_sided: false,
            is_luminance: false,
            source: Source::new(15., 4300.),
            radius: 0.095,
            position: vec3(0.70525, 1.959, 1.5),
            target: Vec3::Y,
            emitter: Emitter::Spot {
                spread: 74.,
                stencil: None,
            },
        }
    }

    pub fn point() -> Self {
        Self {
            source: Source::new(190., 4300.),
            emitter: Emitter::Point,
            position: vec3(0.9, 1.35, 0.75),
            ..Self::spot()
        }
    }

    pub fn area() -> Self {
        Self {
            name: String::new(),
            is_manual: false,
            spot_roll: 0.,
            vertical_azimuth: 0.,
            follow: None,
            is_source_visible: true,
            sharpness: 0.,
            is_two_sided: false,
            is_luminance: false,
            source: Source::new(48., 5600.),
            radius: 0.,
            position: vec3(-1.2, 2., 1.),
            target: Vec3::Y,
            emitter: Emitter::Area {
                size: Vec2::new(1., 0.75),
                roll: 0.,
                is_ring: false,
                ring_width: ring_width(),
                falloff: 0.5,
            },
        }
    }

    pub fn stencil(&self) -> Option<&Stencil> {
        match &self.emitter {
            Emitter::Spot { stencil, .. } => stencil.as_ref(),
            Emitter::Area { .. } | Emitter::Point => None,
        }
    }

    fn axis(&self) -> Vec3 {
        if matches!(self.emitter, Emitter::Point) {
            return Vec3::NEG_Z;
        }
        (self.target - self.position)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z)
    }

    pub fn panel_axes(&self) -> (Vec3, Vec3) {
        let axis = self.axis();
        let right = axis.cross(Vec3::Y).try_normalize().unwrap_or_else(|| {
            let (s, c) = self.vertical_azimuth.to_radians().sin_cos();
            vec3(c, 0., -s)
        });
        let up = right.cross(axis);
        if let Emitter::Area {
            size,
            roll,
            is_ring,
            ..
        } = self.emitter
        {
            let size = if is_ring { Vec2::splat(size.x) } else { size };
            let (s, c) = roll.to_radians().sin_cos();
            ((right * c + up * s) * size.x, (up * c - right * s) * size.y)
        } else {
            let (s, c) = self.spot_roll.to_radians().sin_cos();
            (right * c + up * s, up * c - right * s)
        }
    }

    pub fn record(&self) -> [f32; LAMP_FLOATS] {
        let (right, up) = self.panel_axes();
        let spread = match self.emitter {
            Emitter::Spot { spread, .. } => (spread.to_radians() * 0.5).tan(),
            Emitter::Area { .. } => 0.,
            // The shader reserves zero for panels and positive cone slopes for spots.
            Emitter::Point => -1.,
        };
        let mut data = [0.; LAMP_FLOATS];
        data[0..4].copy_from_slice(&self.position.extend(spread).to_array());
        // The shader divides by squared distance in mesh units. Convert cd once here.
        let unit_area = METRES_PER_UNIT.powi(2);
        let conversion = match self.emitter {
            Emitter::Point => 1. / (4. * PI * unit_area),
            Emitter::Spot { .. } => 1. / unit_area,
            Emitter::Area {
                is_ring,
                ring_width,
                falloff,
                ..
            } => {
                let fraction = if is_ring {
                    PI * 0.25 * (1. - (1. - ring_width).powi(2))
                } else {
                    1.
                };
                if self.is_luminance {
                    right.cross(up).length() * fraction
                } else {
                    1. / (PI
                        * unit_area
                        * profile_mean(falloff, is_ring)
                        * if self.is_two_sided { 2. } else { 1. })
                }
            }
        };
        data[4..7].copy_from_slice(&(conversion * self.source.emission()).to_array());
        data[11] = f32::from(self.is_two_sided && matches!(self.emitter, Emitter::Area { .. }));
        data[7] = self.radius;
        data[24] = self.sharpness;
        if let Emitter::Area {
            falloff,
            is_ring,
            ring_width,
            ..
        } = self.emitter
        {
            data[25] = falloff;
            if is_ring {
                data[26] = (1. - ring_width).max(1e-7);
            }
        }
        data[27] = f32::from(self.is_source_visible);
        data[8..11].copy_from_slice(&self.axis().to_array());
        data[12..15].copy_from_slice(&right.to_array());
        data[16..19].copy_from_slice(&up.to_array());
        if let Some(mask) = self.stencil().filter(|m| m.is_enabled) {
            let (s, c) = mask.angle.to_radians().sin_cos();
            data[20..24].copy_from_slice(&[
                mask.offset.x,
                mask.offset.y,
                c / mask.scale,
                s / mask.scale,
            ]);
        }
        data
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lighting {
    #[serde(default)]
    pub ao_intensity: f32,
    #[serde(default = "default_backdrop_scale")]
    pub backdrop_scale: f32,
    pub sun: Source,
    pub sky: Source,
    #[serde(default)]
    pub sky_stops: f32,
    #[serde(default)]
    pub is_backdrop_hidden: bool,
    #[serde(default)]
    pub is_sky_normalized: bool,
    #[serde(default)]
    pub environment: crate::picture::Environment,
    pub azimuth: f32,
    pub elevation: f32,
    pub softness: f32,
    pub lamps: Vec<Lamp>,
}

fn default_backdrop_scale() -> f32 {
    1.
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            ao_intensity: 0.,
            backdrop_scale: default_backdrop_scale(),
            sun: Source::new(1.7, 5900.),
            sky_stops: 0.,
            is_backdrop_hidden: false,
            is_sky_normalized: false,
            sky: Source::new(0.22, 6500.),
            environment: crate::picture::Environment {
                sky: crate::picture::Sky::Desert,
                rotation: -76.,
                ..Default::default()
            },
            azimuth: -60.,
            elevation: 46.,
            softness: 0.53,
            lamps: vec![Lamp::spot()],
        }
    }
}

impl Lighting {
    pub fn active_lamps(&self) -> impl Iterator<Item = &Lamp> {
        self.lamps
            .iter()
            .filter(|lamp| lamp.source.is_enabled && lamp.source.intensity > 0.)
    }

    pub fn follow_targets(
        &mut self,
        figures: &[crate::scene::Mannequin],
        stages: [&[crate::shapes::Shape]; 2],
    ) {
        for lamp in &mut self.lamps {
            if let Some(center) = lamp.follow.and_then(|t| t.center(figures, stages)) {
                lamp.target = center;
            }
        }
    }

    pub fn target_removed(&mut self, removed: AimTarget) {
        use AimTarget::{Mannequin, Shape};
        for lamp in &mut self.lamps {
            let (index, deleted) = match (&mut lamp.follow, removed) {
                (Some(Mannequin(i)), Mannequin(j)) => (i, j),
                (
                    Some(Shape { is_study, index }),
                    Shape {
                        is_study: stage,
                        index: j,
                    },
                ) if *is_study == stage => (index, j),
                _ => continue,
            };
            if *index == deleted {
                lamp.follow = None;
            } else if *index > deleted {
                *index -= 1;
            }
        }
    }

    pub fn sun_direction(&self) -> Vec3 {
        direction(self.azimuth, self.elevation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_rotation_retains_heading() {
        for mut lamp in [Lamp::spot(), Lamp::area()] {
            lamp.toggle_aim();
            for pitch in [-90., 90.] {
                lamp.rotate(vec3(pitch, 45., 0.));
                assert_eq!(lamp.orbit().azimuth, 45.);
                let right = lamp.panel_axes().0;
                assert!(
                    right
                        .normalize()
                        .abs_diff_eq(vec3(1., 0., -1.).normalize(), 1e-5)
                );
                lamp.rotate(vec3(pitch * 0.99, lamp.orbit().azimuth, 0.));
                assert!(lamp.panel_axes().0.abs_diff_eq(right, 1e-5));
            }
        }
    }

    #[test]
    fn detached_lights_preserve_direction_and_roll() {
        for mut lamp in [Lamp::spot(), Lamp::area()] {
            lamp.follow = Some(AimTarget::Mannequin(0));
            let initial = lamp.record();
            lamp.toggle_aim();
            assert_eq!(lamp.record(), initial);
            assert!(lamp.follow.is_none() && lamp.is_manual);
            lamp.rotate(vec3(20., 45., 30.));
            let (u, v) = lamp.panel_axes();
            let axis = lamp.axis();
            lamp.move_to(vec3(3., 1., 2.));
            assert!(lamp.axis().abs_diff_eq(axis, 1e-5));
            assert!(lamp.panel_axes().0.abs_diff_eq(u, 1e-5));
            assert!(lamp.panel_axes().1.abs_diff_eq(v, 1e-5));
            lamp.toggle_aim();
            let target = lamp.target;
            lamp.move_to(Vec3::ZERO);
            assert_eq!(lamp.target, target);
        }
    }

    #[test]
    fn tracking_survives_reindexing_and_keeps_the_last_aim_when_deleted() {
        let mut lights = Lighting::default();
        lights.lamps.push(Lamp::area());
        let shape = |is_study, index| AimTarget::Shape { is_study, index };
        lights.lamps[0].follow = Some(shape(true, 1));
        lights.lamps[1].follow = Some(AimTarget::Mannequin(1));
        let mut study = crate::shapes::STUDY.to_vec();
        let mut figures = vec![crate::scene::Mannequin::new("BodyChan"); 2];
        lights.follow_targets(&figures, [&[], &study]);
        assert_eq!(lights.lamps[0].target, study[1].center);
        lights.target_removed(shape(false, 0));
        assert_eq!(lights.lamps[0].follow, Some(shape(true, 1)));
        study.remove(0);
        figures.remove(0);
        lights.target_removed(shape(true, 0));
        lights.target_removed(AimTarget::Mannequin(0));
        study[0].center += Vec3::Z;
        figures[0].position = Vec3::X;
        figures[0].scale = 2.;
        figures[0].pose_mut().translation = Vec3::NEG_Z;
        lights.follow_targets(&figures, [&[], &study]);
        assert_eq!(lights.lamps[0].target, study[0].center);
        assert_eq!(lights.lamps[1].target, vec3(1., 2., -2.));
        lights.target_removed(shape(true, 0));
        lights.follow_targets(&figures, [&[], &crate::shapes::STUDY]);
        assert_eq!(lights.lamps[0].follow, None);
        assert_eq!(lights.lamps[0].target, study[0].center);
    }

    #[test]
    fn lamp_orbit_tracks_world_edits_and_rotates_around_the_aim_target() {
        for mut lamp in [Lamp::spot(), Lamp::area()] {
            let target = vec3(1.5, 1., -2.);
            lamp.target = target;
            assert!(
                lamp.orbit()
                    .position(target)
                    .abs_diff_eq(lamp.position, 1e-6)
            );
            lamp.position = target + vec3(-3., 4., 0.);
            let mut orbit = lamp.orbit();
            assert_eq!(orbit.distance, 5.);
            assert!((orbit.altitude - 53.1301).abs() < 0.001);
            assert_eq!(orbit.azimuth, -90.);
            orbit.azimuth = 0.;
            assert!(
                orbit
                    .position(target)
                    .abs_diff_eq(target + vec3(0., 4., 3.), 1e-6)
            );
            orbit.distance = 2.;
            for (altitude, axis) in [(90., Vec3::Y), (-90., Vec3::NEG_Y), (0., Vec3::Z)] {
                orbit.altitude = altitude;
                assert_eq!(orbit.position(target), target + axis * 2.);
            }
            lamp.position = target;
            let mut coincident = lamp.orbit();
            coincident.distance = 1.;
            assert_eq!(coincident.position(target), target + Vec3::Z);
        }
    }

    #[test]
    fn light_and_stencil_switches_preserve_the_projection() {
        let mut lamp = Lamp::spot();
        let mut mask = Stencil::new("window".into(), vec![1.; MASK_PIXELS]);
        mask.offset = Vec2::new(0.25, -0.1);
        mask.scale = 0.5;
        mask.angle = 90.;
        lamp.emitter = Emitter::Spot {
            spread: 90.,
            stencil: Some(mask),
        };
        let initial = lamp.record();
        assert!((initial[3] - 1.).abs() < 1e-6);
        assert_eq!(&initial[20..22], &[0.25, -0.1]);
        assert!((initial[23] - 2.).abs() < 1e-6);
        lamp.source.is_enabled = false;
        assert_eq!(&lamp.record()[4..7], &[0.; 3]);
        lamp.source.is_enabled = true;
        for is_enabled in [false, true] {
            if let Emitter::Spot {
                stencil: Some(s), ..
            } = &mut lamp.emitter
            {
                s.is_enabled = is_enabled;
            }
            let record = lamp.record();
            assert_eq!(&record[..20], &initial[..20]);
            if is_enabled {
                assert_eq!(record, initial);
            } else {
                assert_eq!(&record[20..24], &[0.; 4]);
            }
        }
    }

    #[test]
    fn hex_decodes_once() {
        let mut data = serde_json::to_value(Lamp::spot().source).unwrap();
        data["gel"] = "#0080ff".into();
        let source: Source = serde_json::from_value(data).unwrap();
        let linear = source.gel.unwrap();
        assert!((linear[1] - 0.21586).abs() < 1e-5);
        let decoded: Source =
            serde_json::from_value(serde_json::to_value(source).unwrap()).unwrap();
        assert_eq!(linear, decoded.gel.unwrap());
    }

    #[test]
    fn panel_area_and_sides() {
        let mut lamp = Lamp::area();
        assert_eq!(lamp.record()[25], 0.5);
        // The uniform-panel flux formula below assumes no edge attenuation.
        if let Emitter::Area { falloff, .. } = &mut lamp.emitter {
            *falloff = 0.;
        }
        for (two_sided, luminance) in [(false, false), (true, false), (false, true)] {
            lamp.is_two_sided = two_sided;
            lamp.is_luminance = luminance;
            for width in [1., 2.] {
                if let Emitter::Area { size, .. } = &mut lamp.emitter {
                    *size = Vec2::new(width, 1.);
                }
                let value = Vec3::from_slice(&lamp.record()[4..7]).dot(LUMA) / width;
                let expected = if luminance {
                    lamp.source.intensity
                } else {
                    lamp.source.intensity
                        / (PI * width * METRES_PER_UNIT.powi(2) * if two_sided { 2. } else { 1. })
                };
                assert!((value - expected).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn gel_attenuates_after_luminance_normalization() {
        let mut s = Source::new(100., 3000.);
        s.colour = Some([1.; 3]);
        s.gel = Some([0.5, 1., 1.]);
        s.gel_strength = 0.5;
        assert_eq!(s.emission(), vec3(75., 100., 100.));
        s.is_gel_bypassed = true;
        assert_eq!(s.emission(), Vec3::splat(100.));
        s.is_gel_bypassed = false;
        assert_eq!(s.emission(), vec3(75., 100., 100.));
        s.gel_strength = 0.;
        for is_temperature in [true, false, true, false] {
            s.is_temperature = is_temperature;
            assert!((s.emission().dot(LUMA) - 100.).abs() < 1e-4);
        }
        s.colour = Some([0.; 3]);
        assert_eq!(s.emission(), Vec3::ZERO);
    }

    #[test]
    fn point_emission_is_isotropic_even_at_zero_radius() {
        let mut light = Lamp::point();
        light.source.intensity = 400. * std::f32::consts::PI;
        for radius in [0., 0.15] {
            light.radius = radius;
            let data = light.record();
            assert!(data[3] < 0.);
            assert_eq!(data[7], radius);
            let intensity = Vec3::from_slice(&data[4..7]).dot(vec3(0.2126, 0.7152, 0.0722));
            for (cm, lux) in [(100., 100.), (200., 25.)] {
                let d = cm / (190. / 2.12);
                assert!((intensity / (d * d) - lux).abs() < 0.0001);
            }
            light.target += Vec3::X;
            assert_eq!(light.record(), data);
        }
    }

    #[test]
    fn spot_radius_and_beam_angle_are_independent() {
        let mut lamp = Lamp::spot();
        lamp.source.colour = Some([0.1, 0.4, 0.8]);
        lamp.source.is_temperature = true;
        assert_ne!(lamp.source.tint(), Vec3::new(0.1, 0.4, 0.8));
        lamp.source.is_temperature = false;
        lamp.position = Vec3::ZERO;
        for (spread, radius) in [(30.0_f32, 0.), (90., 0.01), (90., 0.35)] {
            lamp.radius = radius;
            lamp.emitter = Emitter::Spot {
                spread,
                stencil: None,
            };
            let record = lamp.record();
            let emitted = Vec3::from_slice(&record[4..7]);
            assert!(
                (emitted.dot(LUMA) * METRES_PER_UNIT.powi(2) - lamp.source.intensity).abs() < 1e-5
            );
            assert_eq!(emitted.z, 8. * emitted.x);
            assert_eq!(record[7], lamp.radius);
            assert!((record[3] - (spread.to_radians() * 0.5).tan()).abs() < 1e-5);
        }
    }

    #[test]
    fn ring_emission_uses_the_width_as_diameter_and_keeps_panel_dimensions() {
        let mut lamp = Lamp::area();
        lamp.sharpness = 0.7;
        lamp.is_source_visible = false;
        if let Emitter::Area {
            is_ring,
            ring_width,
            falloff,
            ..
        } = &mut lamp.emitter
        {
            *is_ring = true;
            *ring_width = 0.25;
            *falloff = 0.6;
        }
        let (u, v) = lamp.panel_axes();
        assert!((u.length() - v.length()).abs() < 1e-6);
        assert_eq!(&lamp.record()[24..], &[0.7, 0.6, 0.75, 0.]);
        if let Emitter::Area { is_ring, .. } = &mut lamp.emitter {
            *is_ring = false;
        }
        assert!((lamp.panel_axes().1.length() - 0.75).abs() < 1e-6);
        assert_eq!(lamp.record()[26], 0.);
    }

    #[test]
    fn vertical_lamps_have_an_orthogonal_frame_after_roll() {
        for target in [Vec3::ZERO, Vec3::Y, Vec3::NEG_Y] {
            let mut lamp = Lamp::area();
            lamp.position = Vec3::ZERO;
            lamp.target = target;
            lamp.emitter = Emitter::Area {
                size: Vec2::new(2., 0.75),
                roll: 37.,
                is_ring: false,
                ring_width: ring_width(),
                falloff: 0.,
            };
            let data = lamp.record();
            let normal = Vec3::from_slice(&data[8..]);
            let u = Vec3::from_slice(&data[12..]);
            let v = Vec3::from_slice(&data[16..]);
            assert!((u.length() - 2.).abs() < 1e-5 && (v.length() - 0.75).abs() < 1e-5);
            assert!(v.cross(u).normalize().distance(normal) < 1e-5);
        }
    }
}
