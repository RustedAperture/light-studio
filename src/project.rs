use crate::{
    App,
    camera::Camera,
    editor::Editor,
    lighting::{Emitter, MAX_LAMPS},
    models::Models,
    rig::SavedRig,
    scene::{Mannequin, Scene},
    shapes::Shape,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
};

const VERSION: u32 = 11;

// Use f64 on disk so centimetre conversion round-trips f32 mesh coordinates.
fn scale_lengths(value: &mut serde_json::Value, factor: f64) {
    use serde_json::Value;
    fn scale(v: &mut Value, k: f64) {
        if let Some(n) = v.as_f64() {
            *v = Value::from(n * k);
        } else if let Some(a) = v.as_array_mut() {
            for n in a {
                scale(n, k);
            }
        }
    }
    match value {
        Value::Object(map) => {
            let camera = map.contains_key("fov");
            if let Some(diameter) = map
                .get("size")
                .and_then(|v| v.get(0))
                .and_then(Value::as_f64)
                && let Some(width) = map.get_mut("ring_width")
            {
                if factor > 1. {
                    scale(width, diameter * factor * 0.5);
                } else if diameter > 0. {
                    scale(width, 2. / diameter);
                }
            }
            if let Some(width) = map.get_mut("caustic_size")
                && let Some(n) = width.as_f64()
            {
                let size = n * factor;
                if factor > 1. {
                    *width = Value::from(size);
                } else if (size - size.round()).abs() < 1e-6 && size > 0. {
                    *width = Value::from(size.round() as u64);
                } else {
                    *width = Value::Null;
                }
            }
            for (key, v) in map {
                match key.as_str() {
                    "outline" | "saved_outline" | "wall_height" | "grid" | "start" | "end"
                    | "position" | "target" | "radius" | "center" | "size" | "floor_size"
                    | "figure_position" | "translation" | "scatter_depth" | "fly_speed"
                    | "orbit_point" => scale(v, factor),
                    "height" if camera => scale(v, factor),
                    _ => scale_lengths(v, factor),
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                scale_lengths(v, factor);
            }
        }
        _ => {}
    }
}
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const BODY_CREDITS: &str = "BodyChan - BodyKun Posable Drawing Figures, supplied as CC0 1.0 https://creativecommons.org/publicdomain/zero/1.0/ . Converted to a T-pose and mapped to Light Studio pose controls.";

#[derive(Serialize, Deserialize, PartialEq)]
pub struct Project {
    version: u32,
    pub(crate) scene: Scene,
    active_model: Option<String>,
    rigs: BTreeMap<String, SavedRig>,
    credits: Option<String>,
    stages: [Vec<Shape>; 2],
    views: Vec<(String, Camera)>,
    #[serde(default = "crate::camera::default_speed")]
    fly_speed: f32,
    is_locked: bool,
    is_clean: bool,
}

pub mod pixels {
    use base64::{Engine, prelude::BASE64_STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;

    pub fn serialize<S: Serializer>(values: &[f32], s: S) -> Result<S::Ok, S::Error> {
        let bytes: Vec<u8> = values.iter().map(|v| (v * 255.).round() as u8).collect();
        s.serialize_str(&BASE64_STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<[f32]>, D::Error> {
        let bytes = BASE64_STANDARD
            .decode(String::deserialize(d)?)
            .map_err(D::Error::custom)?;
        if bytes.len() != crate::lighting::MASK_PIXELS {
            return Err(D::Error::custom("Invalid stencil size"));
        }
        Ok(bytes.into_iter().map(|v| v as f32 / 255.).collect())
    }
}

impl Project {
    pub fn capture(app: &App) -> Self {
        // Each model has one embedded asset. The renderer reuses its rig
        // to deform different instances, whose poses live in scene.figures.
        let rigs: BTreeMap<_, _> = app
            .r
            .models
            .iter()
            .filter_map(|(name, id)| {
                app.r.rigs.get(id).map(|rig| {
                    (
                        name.clone(),
                        SavedRig {
                            pose: Default::default(),
                            ..rig.snapshot()
                        },
                    )
                })
            })
            .collect();
        #[cfg(feature = "native")]
        let rigs = rigs
            .into_iter()
            .chain(app.r.static_sources.clone())
            .collect();
        Self {
            version: VERSION,
            scene: app.s.clone(),
            active_model: None,
            credits: Some(BODY_CREDITS.to_owned()),
            rigs,
            stages: app.editors.each_ref().map(|e| e.shapes().to_vec()),
            views: app.nav.views.clone(),
            fly_speed: app.nav.speed,
            is_locked: app.nav.is_locked,
            is_clean: app.nav.is_clean,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !(1..=VERSION).contains(&self.version) {
            return Err(format!("Unsupported project version {}.", self.version));
        }
        if self.rigs.keys().any(|n| {
            !crate::models::BUNDLED.iter().any(|(name, _)| name == n)
                && !crate::models::is_imported(n)
        }) || self.active_model.as_ref().is_some_and(|n| {
            !self.rigs.contains_key(n) && !crate::models::STATIC.iter().any(|(label, _)| label == n)
        }) || self.rigs.values().any(|r| !r.pose.is_valid())
            || self.scene.figures.len() > crate::scene::MAX_FIGURES
            || self.scene.figures.iter().any(|f| {
                !f.position.is_finite()
                    || !(0.1..=3.).contains(&f.scale)
                    || !f.poses.contains_key(&f.model)
                    || f.poses.iter().any(|(n, p)| {
                        !p.is_valid()
                            || (!self.rigs.contains_key(n)
                                && !crate::models::STATIC.iter().any(|(label, _)| label == n))
                    })
            })
        {
            return Err("Invalid mannequin or pose.".into());
        }
        if !crate::material::IOR_RANGE.contains(&self.scene.demo_ior)
            || !self.scene.figure_position.is_finite()
            || self.scene.static_materials.iter().any(|m| !m.is_valid())
            || !self.scene.floor.is_valid()
            || !self
                .scene
                .floor_size
                .to_array()
                .iter()
                .all(|x| crate::scene::FLOOR_RANGE.contains(x))
        {
            return Err("Invalid surface material.".into());
        }
        let mut names = std::collections::HashSet::new();
        if !(0.1..=15.).contains(&self.fly_speed)
            || !self.scene.camera.is_valid()
            || !self.scene.display.is_valid()
            || self
                .views
                .iter()
                .any(|(name, c)| name.trim().is_empty() || !names.insert(name) || !c.is_valid())
        {
            return Err("Invalid camera or saved view.".into());
        }
        if !self.scene.room.valid() {
            return Err("Invalid room".into());
        }
        let mut image_bytes = 0;
        for shape in self.stages.iter().flatten() {
            if let Some(image) = &shape.image {
                image_bytes += image.bytes();
                if !image.is_valid()
                    || shape.kind != crate::shapes::Kind::Plane
                    || image_bytes > crate::picture::PLANE_BUDGET
                {
                    return Err("Invalid plane image or images exceed 32 MiB.".into());
                }
            }
            if !shape.center.is_finite()
                || !shape.size.is_finite()
                || !shape.rotation.is_finite()
                || shape.rotation.abs().max_element() > 180.
                || shape.size.x.min(shape.size.y) < 0.02
                || (shape.kind != crate::shapes::Kind::Plane && shape.size.z < 0.02)
                || shape.size.max_element() > 5.
                || !shape.material.is_valid()
            {
                return Err("Invalid object dimensions or material.".into());
            }
            let mut checked = shape.clone();
            checked.constrain();
            if checked != *shape {
                return Err("Invalid object placement.".into());
            }
        }
        let l = &self.scene.lighting;
        let valid = |s: crate::lighting::Source| {
            (0.0..=1e8).contains(&s.intensity)
                && (0.0..=1.).contains(&s.gel_strength)
                && s.gel.into_iter().flatten().all(|v| (0.0..=1.).contains(&v))
                && (2000.0..=12000.).contains(&s.kelvin)
                && s.colour
                    .into_iter()
                    .flatten()
                    .all(|v| (0.0..=1.).contains(&v))
        };
        if !l.environment.is_valid()
            || !(-32.0..=32.).contains(&l.sky_stops)
            || !(0.0..=4.).contains(&l.ao_intensity)
            || !(0.25..=3.).contains(&l.backdrop_scale)
            || self.scene.depth > 8
            || !self.scene.samples.is_power_of_two()
            || self.scene.samples > (1 << crate::scene::MAX_SAMPLE_POWER)
            || !crate::scene::CAUSTIC_SIZES.contains(&self.scene.caustic_size)
            || l.lamps.len() > MAX_LAMPS
            || !valid(l.sun)
            || !valid(l.sky)
            || !(-180.0..=180.).contains(&l.azimuth)
            || !(0.0..=90.).contains(&l.elevation)
            || !(0.0..=15.).contains(&l.softness)
        {
            return Err("Invalid lighting settings.".into());
        }
        for lamp in &l.lamps {
            let ok = match &lamp.emitter {
                Emitter::Point => lamp.follow.is_none(),
                Emitter::Area {
                    size,
                    roll,
                    ring_width,
                    falloff,
                    ..
                } => {
                    size.is_finite()
                        && size.min_element() >= 0.05
                        && size.max_element() <= 5.
                        && (-180.0..=180.).contains(roll)
                        && (0.0..=1.).contains(falloff)
                        && (0.02..=1.).contains(ring_width)
                }
                Emitter::Spot { spread, stencil } => {
                    (5.0..=150.).contains(spread)
                        && stencil.as_ref().is_none_or(|m| {
                            (0.05..=4.).contains(&m.scale)
                                && m.offset.is_finite()
                                && m.offset.abs().max_element() <= 1.
                                && (-180.0..=180.).contains(&m.angle)
                        })
                }
            };
            if !(0.0..=1.).contains(&lamp.radius)
                || !(0.0..=1.).contains(&lamp.sharpness)
                || !valid(lamp.source)
                || !(-180.0..=180.).contains(&lamp.vertical_azimuth)
                || !(-180.0..=180.).contains(&lamp.spot_roll)
                || (lamp.is_manual && lamp.follow.is_some())
                || !lamp.position.is_finite()
                || !lamp.target.is_finite()
                || lamp.follow.is_some_and(|t| {
                    t.center(
                        &self.scene.figures,
                        self.stages.each_ref().map(Vec::as_slice),
                    )
                    .is_none()
                })
                || !ok
            {
                return Err("Invalid local light.".into());
            }
        }
        Ok(())
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Project exceeds 64 MiB.".into());
        }
        let mut data: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid project: {e}"))?;
        let version = data["version"].as_u64().ok_or("Invalid project version")?;
        if !(1..=VERSION as u64).contains(&version) || !data["scene"].is_object() {
            return Err("Invalid project structure or version".into());
        }
        if version == 10 {
            // Relative intensities have no calibrated equivalent. Keep the rig and its framing.
            let lighting = &mut data["scene"]["lighting"];
            if !lighting.is_object() {
                return Err("Missing lighting".into());
            }
            let defaults = crate::lighting::Lighting::default();
            for (key, source) in [("sun", defaults.sun), ("sky", defaults.sky)] {
                if !lighting[key].is_object() {
                    return Err("Missing source".into());
                }
                lighting[key]["intensity"] = source.intensity.into();
            }
            if let Some(lamps) = lighting["lamps"].as_array_mut() {
                for lamp in lamps {
                    if !lamp["source"].is_object() {
                        return Err("Missing lamp source".into());
                    }
                    let default = if lamp["emitter"] == "Point" {
                        crate::lighting::Lamp::point()
                    } else if lamp["emitter"].get("Area").is_some() {
                        crate::lighting::Lamp::area()
                    } else {
                        crate::lighting::Lamp::spot()
                    };
                    lamp["source"]["intensity"] = default.source.intensity.into();
                }
            }
            data["version"] = VERSION.into();
        } else if version < VERSION as u64 {
            data["scene"]["lighting"] = serde_json::json!(crate::lighting::Lighting::default());
            data["scene"]["camera"] = serde_json::json!(Camera::default());
            data["scene"]["is_greyscale"] = false.into();
            data["scene"]["display"] = serde_json::json!(crate::display::Display::default());
            data["views"] = serde_json::json!([]);
            data["fly_speed"] = crate::camera::default_speed().into();
            data["is_locked"] = false.into();
            data["is_clean"] = false.into();
            data["version"] = VERSION.into();
        } else {
            if data["length_unit"] != "cm" {
                return Err("Expected centimetres".into());
            }
            scale_lengths(&mut data, 1. / crate::scene::CM_PER_UNIT);
        }
        if let Some(display) = data["scene"]["display"].as_object_mut()
            && !display.contains_key("auto_stops")
            && let Some(stops) = display.get("stops").cloned()
        {
            display.insert("auto_stops".into(), stops);
            if display.get("is_auto").and_then(|v| v.as_bool()) == Some(true) {
                display.insert("stops".into(), 0.into());
                display.insert(
                    "shutter_seconds".into(),
                    crate::display::Display::DAYLIGHT_SECONDS.into(),
                );
            }
        }
        let project: Self =
            serde_json::from_value(data).map_err(|e| format!("Invalid project: {e}"))?;
        project.validate()?;
        Ok(project)
    }

    #[cfg(feature = "native")]
    pub fn with_object(mut self, path: &Path, limit: usize) -> Result<(String, Models), String> {
        use base64::{Engine, prelude::BASE64_STANDARD};
        let stem = path
            .file_stem()
            .ok_or("Missing FBX filename.")?
            .to_string_lossy();
        let format = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_uppercase();
        if !matches!(format.as_str(), "OBJ" | "FBX") {
            return Err("Choose an OBJ or FBX file.".into());
        }
        let label = format!("{format} · {stem}");
        let mut name = label.clone();
        let mut index = 2;
        while self.rigs.contains_key(&name) {
            name = format!("{label} ({index})");
            index += 1;
        }
        let mut source = vec![];
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut source))
            .map_err(|e| e.to_string())?;
        if source.len() as u64 > MAX_BYTES {
            return Err("Object exceeds project size limit.".into());
        }
        self.rigs.insert(
            name.clone(),
            SavedRig {
                human: BASE64_STANDARD.encode(source).into(),
                pose: Default::default(),
            },
        );
        self.scene.figures.push(Mannequin::new(&name));
        self.encoded()?;
        let models = Models::build(Some(&self.rigs), limit)?;
        if self.scene.figures.len() > models.capacity(limit) {
            return Err("Not enough GPU model space for another figure.".into());
        }
        Ok((name, models))
    }
    fn encoded(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let mut data = serde_json::to_value(self).map_err(|e| e.to_string())?;
        data["length_unit"] = "cm".into();
        scale_lengths(&mut data, crate::scene::CM_PER_UNIT);
        let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Project exceeds 64 MiB.".into());
        }
        Ok(bytes)
    }
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let bytes = self.encoded()?;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn apply(mut self, app: &mut App) -> Result<(), String> {
        #[cfg(not(feature = "native"))]
        if self
            .rigs
            .keys()
            .any(|name| crate::models::is_imported(name))
        {
            return Err(
                "Open projects with imported objects in the native Light Studio editor.".into(),
            );
        }
        let limit = app.r.model_limit;
        let models = Models::build(Some(&self.rigs), limit)?;
        if self.scene.figures.is_empty() && self.scene.is_figure_visible {
            let mut first = Mannequin::new(self.active_model.as_deref().unwrap_or("BodyChan"));
            first.position = self.scene.figure_position;
            for (name, r) in self.rigs {
                first.poses.insert(name, r.pose);
            }
            for (i, (name, _)) in crate::models::STATIC.iter().enumerate() {
                first.poses.entry(name.to_string()).or_default().material =
                    self.scene.static_materials[i];
            }
            self.scene.figures.push(first);
        }
        if self.scene.figures.len() > models.capacity(limit) {
            return Err("This scene needs more GPU mannequin storage.".into());
        }
        for f in &self.scene.figures {
            if !models.labels.iter().any(|(name, _)| name == &f.model) {
                return Err(format!(
                    "Missing {}. Install the matching local OBJ file in models/.",
                    f.model
                ));
            }
        }
        app.selected = 0;
        app.selection.clear();
        app.history = Default::default();
        app.r.install(models);
        for figure in &mut self.scene.figures {
            figure.constrain_ground(app.r.rig_for(&figure.model));
        }
        if self.scene.is_floor_finite && self.scene.room.outline.is_empty() {
            self.scene.room.toggle_floor(self.scene.floor_size);
        }
        self.scene.is_floor_finite = false;
        self.scene.is_optical = false;
        if !self.scene.is_figure_visible && !self.scene.figures.is_empty() {
            for f in &mut self.scene.figures {
                f.is_visible = false;
            }
            self.scene.is_figure_visible = true;
        }
        if self.scene.figures.first().is_some_and(|f| f.is_visible) {
            app.selection.push(crate::selection::Item::Figure(0));
        }
        app.s = self.scene;
        app.editors = self.stages.map(Editor::from_shapes);
        app.nav = Default::default();
        app.nav.views = self.views;
        app.nav.speed = self.fly_speed;
        app.nav.is_clean = self.is_clean;
        app.nav.is_locked = self.is_locked;
        app.reset_project_ui();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        lighting::{Lamp, MASK_PIXELS, Stencil},
        material::Material,
        shapes::{Kind, STUDY},
    };
    use glam::{Vec3, vec2, vec3};

    fn example() -> Project {
        let mut scene = Scene {
            is_study: true,
            is_optical: true,
            depth: 6,
            ..Default::default()
        };
        let mut mask = Stencil::new(
            "blinds.png".into(),
            (0..MASK_PIXELS).map(|i| (i % 256) as f32 / 255.).collect(),
        );
        mask.is_enabled = false;
        mask.offset = vec2(-0.1, 0.34);
        mask.angle = 49.;
        scene.lighting.lamps[0].emitter = Emitter::Spot {
            spread: 37.,
            stencil: Some(mask),
        };
        scene.lighting.lamps.push(Lamp::area());
        let mut angles = [Vec3::ZERO; 15];
        angles[3].z = 72.3;
        let rig = SavedRig {
            human: crate::models::test_rigs().next().unwrap().snapshot().human,
            pose: crate::rig::Pose {
                material: Material {
                    roughness: 0.4,
                    ..Material::new([0.3; 3])
                },
                angles,
                bones: vec![],
                translation: vec3(0.06, -0.45, 0.2),
                limits: false,
            },
        };
        Project {
            version: VERSION,
            scene,
            active_model: Some("BodyChan".into()),
            rigs: BTreeMap::from([("BodyChan".into(), rig)]),
            credits: None,
            stages: [vec![Shape::new(Kind::Cylinder, 0)], STUDY.to_vec()],
            views: vec![("Portrait".into(), Camera::default())],
            is_locked: true,
            fly_speed: 4.25,
            is_clean: true,
        }
    }

    #[test]
    fn portable_scene_preserves_both_stages_pose_and_mask_across_replacements() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Portrait.lightstudy");
        let mut project = example();
        project.scene.is_floor_finite = true;
        project.scene.floor_size = vec2(3.4, 2.5);
        project.scene.room.outline =
            vec![vec2(-2., -2.), vec2(2., -2.), vec2(2., 2.), vec2(-2., 1.)];
        project.scene.room.walls.push(crate::room::Wall {
            colours: [[0.68; 3]; 2],
            start: vec2(-1., -1.),
            end: vec2(1., -1.),
            openings: vec![crate::room::Opening {
                min: vec2(0.1, 0.),
                max: vec2(0.3, 0.8),
                is_door: true,
                pane: crate::room::glass(),
                is_open: false,
            }],
        });
        for (x, roughness) in [(0.4, 0.01), (0.7, 0.42)] {
            project.scene.room.walls[0]
                .openings
                .push(crate::room::Opening {
                    min: vec2(x, 0.25),
                    max: vec2(x + 0.2, 0.7),
                    is_door: false,
                    is_open: false,
                    pane: Material {
                        roughness,
                        ..crate::room::glass()
                    },
                });
        }
        project.scene.floor = Material::new([0.8, 0.05, 0.05]);
        project.scene.floor.diffuse_roughness = Some(0.36);
        project.scene.depth = 0;
        project.scene.figure_position = vec3(0.2, 0.1, -0.3);
        project.scene.camera.orbit_point = Some(vec3(0.2, 1.55, -0.5));
        project.active_model = Some("CG Male".into());
        project.scene.lighting.ao_intensity = 2.4;
        project.scene.lighting.backdrop_scale = 0.65;
        project.scene.lighting.lamps.push(Lamp::point());
        project.scene.lighting.lamps[0].radius = 0.34;
        project.scene.lighting.lamps[0].follow = Some(crate::lighting::AimTarget::Shape {
            is_study: true,
            index: 1,
        });
        let mut plane = Shape::new(Kind::Plane, 0);
        plane.rotation.y = 35.;
        plane.is_ground_ignored = true;
        plane.center.y = -0.12;
        let png = directory.path().join("cutout.png");
        image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 0, 0])
            .unwrap()
            .save(&png)
            .unwrap();
        plane.image = Some(crate::picture::Picture::import(&png, false).unwrap());
        std::fs::remove_file(png).unwrap();
        project.scene.lighting.environment = crate::picture::Environment {
            sky: crate::picture::Sky::Imported,
            image: Some(
                crate::picture::Picture::import(Path::new("assets/klippad_dawn_2.hdr"), true)
                    .unwrap(),
            ),
            rotation: 45.,
        };
        project.stages[1].push(plane);
        project.stages[1][0].material.reflectivity = 0.6;
        project.stages[1][0].material.scatter_intensity = 0.3;
        project.stages[1][0].material.coat = 0.8;
        project.stages[1][0].material.coat_ior = 1.65;
        project.stages[1][0].material.coat_colour = [0.5, 0.75, 1.];
        project.scene.display.stops = 1.3;
        project.scene.display.kelvin = 5300.;
        project.scene.display.tint = -0.25;
        project.scene.display.curve = crate::display::ToneCurve::Filmic;
        project.scene.lighting.sun.gel = Some([0.05, 0.4, 1.]);
        project.scene.lighting.sun.gel_strength = 0.6;
        project.scene.lighting.sky_stops = -1.2;
        project.stages[1][0].material.luminance = 200.;
        project.stages[1][0].material.emission_colour = [0.3, 0.05, 1.];
        project.scene.lighting.sun.colour = Some([0.8, 0.03, 1.]);
        project.stages[1][0].material.scatter_depth = 0.05;
        project.stages[1][0].material.light_absorption = 0.00003;
        project.stages[1][0].material.under_colour = Some([0.2, 0.8, 0.4]);
        let area = &mut project.scene.lighting.lamps[1];
        area.sharpness = 0.9;
        area.is_source_visible = false;
        if let Emitter::Area {
            is_ring,
            ring_width,
            falloff,
            ..
        } = &mut area.emitter
        {
            *is_ring = true;
            *ring_width = 0.12;
            *falloff = 0.7;
        }
        project.stages[0][0].material = Material {
            translucency: 0.75,
            tint_strength: 6.32,
            color: [0.3, 0.8, 1.],
            roughness: 0.14,
            ior: 1.333,
            ..Material::OBJECT
        };
        for (depth, size) in [(6, 2), (0, 24)] {
            project.scene.caustic_size = size;
            project.scene.samples = if depth == 0 { 1 } else { 4096 };
            project.scene.depth = depth;
            project.write(&path).unwrap();
            assert!(Project::read(&path).unwrap() == project);
        }
        project.stages[1][0].size.z = 9.;
        assert!(project.write(&path).is_err());
        assert_eq!(Project::read(&path).unwrap().scene.depth, 0);
    }

    #[test]
    fn physical_camera_project_units_and_validation() {
        let mut project = example();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lens.lightstudy");
        project.scene.camera.lens = Some(crate::camera::Lens {
            focal_mm: 200.,
            focus_m: 1.75,
            ..Default::default()
        });
        project.scene.display.iso = 400.;
        project.scene.display.shutter_seconds = 1. / 125.;
        project.scene.display.auto_stops = -2.;
        project.views[0].1 = project.scene.camera;
        project.write(&path).unwrap();
        let read = Project::read(&path).unwrap();
        assert_eq!(read.scene.camera.lens, project.scene.camera.lens);
        assert_eq!(read.views, project.views);
        assert_eq!(read.scene.display.iso, 400.);
        assert_eq!(read.scene.display.shutter_seconds, 1. / 125.);
        assert_eq!(read.scene.display.auto_stops, -2.);
        let mut old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (is_auto, trim, seconds) in [(true, 0., 0.001), (false, -14., 19.2)] {
            old["scene"]["display"] = serde_json::json!({"stops": -14., "is_auto": is_auto});
            std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
            let display = Project::read(&path).unwrap().scene.display;
            assert_eq!(display.auto_stops, -14.);
            assert_eq!(display.stops, trim);
            assert_eq!(display.shutter_seconds, seconds);
        }
        project.views[0].1.lens.as_mut().unwrap().sensor.x = 0.;
        assert!(project.validate().is_err());
    }

    #[test]
    fn version_ten_keeps_rig_and_framing_when_output_units_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.lightstudy");
        let mut original = example();
        original.version = 10;
        original.scene.lighting.sun.intensity = 4.7;
        original.scene.camera.orbit_point = Some(Vec3::X);
        std::fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
        let loaded = Project::read(&path).unwrap();
        assert!(loaded.views == original.views && loaded.scene.camera == original.scene.camera);
        assert!(loaded.scene.lighting.lamps == original.scene.lighting.lamps);
        assert_eq!(
            loaded.scene.lighting.sun.intensity,
            crate::lighting::Lighting::default().sun.intensity
        );
    }
    #[test]
    fn version_one_preserves_the_original_matte_surfaces() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Old.lightstudy");
        let mut value = serde_json::to_value(example()).unwrap();
        value["version"] = 1.into();
        let scene = value["scene"].as_object_mut().unwrap();
        let lights = scene["lighting"].as_object_mut().unwrap();
        for key in ["environment", "ao_intensity", "backdrop_scale"] {
            lights.remove(key);
        }
        scene.remove("samples");
        scene.remove("caustic_size");
        scene.remove("floor");
        scene.remove("is_floor_finite");
        scene.remove("floor_size");
        value["rigs"]["BodyChan"]
            .as_object_mut()
            .unwrap()
            .remove("material");
        value["stages"][1][0] = serde_json::json!({
            "kind":"Block","color":[0.5,0.2,0.1],"center":[0,1,0],"size":[1,1,1]
        });
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let restored = Project::read(&path).unwrap();
        assert_eq!(
            restored.stages[1][0].material,
            Material::new([0.5, 0.2, 0.1])
        );
        assert!(restored.scene.lighting == Default::default());
        assert!(restored.views.is_empty());
        assert_eq!(restored.scene.lighting.ao_intensity, 0.);
        assert_eq!(restored.scene.lighting.backdrop_scale, 1.);
        assert!(!restored.scene.is_floor_finite);
        assert_eq!(restored.scene.floor_size, vec2(4., 4.));
        assert_eq!(restored.scene.samples, 128);
        assert_eq!(restored.scene.caustic_size, 12);
        assert_eq!(restored.scene.floor.record(), [0.46, 0.48, 0.52, 1.]);
        assert_eq!(
            restored.rigs["BodyChan"].pose.material.record(),
            [0.39, 0.58, 0.74, 1.]
        );
    }

    #[test]
    fn copies_keep_separate_poses_sizes_and_materials() {
        let mut project = example();
        let first = Mannequin::new("BodyChan");
        let mut second = first.clone();
        second.scale = 0.82;
        second.position = Vec3::X;
        second.pose_mut().angles[3].z = 40.;
        second.pose_mut().limits = false;
        second.pose_mut().material = Material::new([0.2, 0.4, 0.6]);
        second.select("CG Female");
        second.select("BodyChan");
        project.scene.figures = vec![first, second];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("group.lightstudy");
        project.write(&path).unwrap();
        let restored = Project::read(&path).unwrap();
        let figures = &restored.scene.figures;
        assert!(figures == &project.scene.figures);
        assert!(figures[0].pose().limits && !figures[1].pose().limits);
        assert_ne!(figures[0].pose().angles, figures[1].pose().angles);
        assert_ne!(figures[0].pose().material, figures[1].pose().material);
        project.scene.figures[0].scale = 0.;
        assert!(project.write(&path).is_err());
    }

    #[test]
    fn unlimited_floor_restores_edited_outline_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("floor.lightstudy");
        let mut project = example();
        let mut room = Scene::new_studio().room;
        assert_eq!(room.outline.len(), 4);
        room.outline[0].x -= 0.5;
        let expected = room.outline.clone();
        room.toggle_floor(project.scene.floor_size);
        project.scene.room = room;
        project.write(&path).unwrap();
        let mut scene = Project::read(&path).unwrap().scene;
        assert!(scene.room.outline.is_empty());
        scene.room.toggle_floor(scene.floor_size);
        assert_eq!(scene.room.outline, expected);
    }

    #[test]
    fn renamed_manual_light_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("manual.lightstudy");
        let mut project = example();
        let lamp = &mut project.scene.lighting.lamps[0];
        lamp.name = "Key".into();
        lamp.toggle_aim();
        lamp.rotate(vec3(15., 20., 35.));
        let expected = lamp.record();
        project.write(&path).unwrap();
        let loaded = Project::read(&path).unwrap();
        let lamp = &loaded.scene.lighting.lamps[0];
        assert!(lamp.is_manual);
        assert_eq!(lamp.label(0), "Key");
        for (a, b) in expected.into_iter().zip(lamp.record()) {
            assert!((a - b).abs() < 1e-5);
        }
    }
    #[test]
    fn centimetres_round_trip_without_rescaling() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cm.lightstudy");
        let mut project = example();
        for scale in [1., 0.5] {
            project.scene.figure_position = vec3(0., 2.12 * scale, 0.);
            project.write(&path).unwrap();
            let data: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(data["length_unit"], "cm");
            assert!(
                (data["scene"]["figure_position"][1].as_f64().unwrap() - 190. * scale as f64).abs()
                    < 0.00001
            );
            project = Project::read(&path).unwrap();
            assert_eq!(project.scene.figure_position.y, 2.12 * scale);
        }
    }

    #[test]
    fn invalid_files_are_rejected_before_rendering() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("damaged.lightstudy");
        example().write(&path).unwrap();
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (key, bad) in [
            ("/version", serde_json::json!(VERSION + 1)),
            (
                "/scene/lighting/lamps/0/emitter/Spot/stencil/pixels",
                serde_json::json!("AA=="),
            ),
            ("/views/0/1/fov", serde_json::json!(0)),
            ("/scene/samples", serde_json::json!(0)),
            ("/scene/samples", serde_json::json!(127)),
            ("/scene/samples", serde_json::json!(8192)),
            ("/scene/floor_size", serde_json::json!([1., 0.])),
            ("/scene/floor/scatter_depth", serde_json::json!(-0.5)),
            ("/scene/floor/light_absorption", serde_json::json!(1.1)),
            ("/scene/floor/under_colour", serde_json::json!([1, -1, 0])),
            (
                "/scene/lighting/lamps/0/follow",
                serde_json::json!({"Mannequin": 999}),
            ),
            ("/scene/lighting/ao_intensity", serde_json::json!(4.1)),
            ("/scene/lighting/backdrop_scale", serde_json::json!(0)),
            ("/scene/lighting/lamps/0/sharpness", serde_json::json!(1.1)),
            (
                "/scene/lighting/lamps/1/emitter/Area/ring_width",
                serde_json::json!(0),
            ),
            (
                "/scene/lighting/lamps/1/emitter/Area/falloff",
                serde_json::json!(2),
            ),
            ("/scene/depth", serde_json::json!(15)),
            ("/scene/floor/tint_strength", serde_json::json!(16.01)),
            ("/scene/lighting/sun/colour", serde_json::json!([2, 0, 0])),
            ("/scene/floor/translucency", serde_json::json!(-0.2)),
            ("/scene/floor/reflectivity", serde_json::json!(1.1)),
            ("/scene/floor/scatter_intensity", serde_json::json!(2)),
            ("/scene/floor/coat", serde_json::json!(1.5)),
            ("/scene/caustic_size", serde_json::json!(0)),
            ("/scene/caustic_size", serde_json::json!(25)),
            ("/fly_speed", serde_json::json!(0)),
            ("/scene/lighting/lamps/0/radius", serde_json::json!(-1)),
            ("/stages/0/0/ior", serde_json::json!(0.0)),
            ("/scene/floor/roughness", serde_json::json!(1.1)),
            ("/rigs/BodyChan/material/color/0", serde_json::json!(-0.01)),
            ("/stages/0/0/specular", serde_json::json!(2)),
            ("/active_model", serde_json::json!("Missing")),
        ] {
            let old = value.pointer_mut(key).unwrap().take();
            *value.pointer_mut(key).unwrap() = bad;
            std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(Project::read(&path).is_err(), "{key}");
            *value.pointer_mut(key).unwrap() = old;
        }
        std::fs::write(&path, b"{").unwrap();
        assert!(Project::read(&path).is_err());
    }
}
