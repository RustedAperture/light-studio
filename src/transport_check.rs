#[cfg(feature = "native")]
pub mod camera;
mod reference;
use crate::{
    lighting::Lamp,
    material::Material,
    picture::{Picture, Sky},
    renderer::Renderer,
    scene::Scene,
    shapes::{Kind, Shape},
};
use glam::{Vec3, vec3};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn render(r: &mut Renderer, s: &Scene, shapes: &[Shape], size: [u32; 2]) -> Result<Vec<[f32; 4]>> {
    for _ in 0..s.samples {
        r.render(s, shapes, size, false);
    }
    let pixels = r.read_linear()?;
    if pixels.len() != size[0] as usize * size[1] as usize {
        return Err("Unexpected history dimensions".into());
    }
    for (i, v) in pixels.iter().enumerate() {
        if v[3] != s.samples as f32 || !v.iter().all(|x| x.is_finite()) {
            return Err(format!("invalid history at pixel {i}: {v:?}").into());
        }
    }
    Ok(pixels)
}
fn check_adaptive(r: &mut Renderer, mut scene: Scene) -> Result<()> {
    scene.camera = scene.camera.relative_to(vec3(12., 0., 0.), 1.);
    scene.samples = 64;
    r.set_adaptive(true);
    for _ in 0..scene.samples {
        r.render(&scene, &[], [8, 8], false);
    }
    let adaptive = r.read_linear()?;
    r.set_adaptive(false);
    let full = render(r, &scene, &[], [8, 8])?;
    for (a, b) in adaptive.iter().zip(&full) {
        let count = (a[3].to_bits() >> 16).checked_sub(256).unwrap_or_default();
        if !(33..64).contains(&count)
            || a[..3]
                .iter()
                .zip(b)
                .any(|(x, y)| !x.is_finite() || (x - y).abs() > 1e-5)
        {
            return Err(format!("Adaptive sky mismatch at {count} samples: {a:?} vs {b:?}").into());
        }
    }
    println!("verified adaptive sky sampling, revisits and full-quality reset");
    Ok(())
}

fn check_shape_query(r: &mut Renderer) -> Result<()> {
    use crate::renderer::SHAPE_QUERY_THRESHOLD;
    let scene = Scene {
        samples: 4,
        depth: 1,
        is_figure_visible: false,
        ..Default::default()
    };
    let mut shapes = Vec::new();
    for (i, kind) in [Kind::Block, Kind::Plane, Kind::Sphere, Kind::Cylinder]
        .into_iter()
        .enumerate()
    {
        let mut shape = Shape::new(kind, i);
        shape.center = vec3((i as f32 - 1.5) * 0.75, 0.85, 0.);
        shape.rotation = vec3(10., 35., 15.);
        shapes.push(shape);
    }
    let mut far = shapes[0].clone();
    far.center.x = 1_000.;
    shapes.resize(SHAPE_QUERY_THRESHOLD - 1, far);
    shapes.swap(1, SHAPE_QUERY_THRESHOLD - 2);
    shapes.swap(2, SHAPE_QUERY_THRESHOLD / 2);
    shapes.swap(3, SHAPE_QUERY_THRESHOLD / 4);
    let direct = render(r, &scene, &shapes, [96, 64])?;
    // An identical opaque surface leaves the nearest hit and its ID unchanged.
    shapes.push(shapes[0].clone());
    let accelerated = render(r, &scene, &shapes, [96, 64])?;
    shapes[SHAPE_QUERY_THRESHOLD - 2].center.y += 1.5;
    let moved = render(r, &scene, &shapes, [96, 64])?;
    shapes.pop();
    let restored = render(r, &scene, &shapes, [96, 64])?;
    let difference = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .map(|(x, y)| (x - y).abs() / (1. + x.abs()))
            .fold(0_f32, f32::max)
    };
    let error = difference(&direct, &accelerated).max(difference(&moved, &restored));
    if error > 0.001 || difference(&moved, &accelerated) < 0.01 {
        return Err(format!(
            "Shape traversal mismatch or missed edit (maximum scaled error {error})"
        )
        .into());
    }
    println!("verified shape traversal across edits and pipeline switches");
    Ok(())
}

pub fn run(r: &mut Renderer) -> Result<()> {
    println!("{:?}", r.gpu.adapter.get_info());
    let backend = if r.is_hardware_enabled() {
        check_shape_query(r)?;
        "ray-query"
    } else {
        "compute"
    };
    let dir = std::path::Path::new("references").join(backend);
    std::fs::create_dir_all(&dir)?;
    let mut s = Scene {
        samples: 4,
        is_floor_finite: true,
        floor_size: glam::Vec2::splat(0.1),
        is_figure_visible: false,
        ..Default::default()
    };
    s.lighting.environment.sky = Sky::Imported;
    s.lighting.environment.image = Some(Picture::panorama(
        "white".into(),
        image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_pixel(2, 1, image::Rgb([1.; 3]))),
    )?);
    s.lighting.sky.colour = Some([0.125, 0.25, 1.]);
    s.lighting.sky.intensity = 2. * vec3(0.125, 0.25, 1.).dot(crate::lighting::LUMA);
    s.lighting.lamps.clear();
    for px in render(r, &s, &[], [8, 8])? {
        if px
            .iter()
            .zip([0.25, 0.5, 2., 4.])
            .any(|(x, y)| (x - y).abs() > 1e-5)
        {
            return Err(format!("linear sky: {px:?}").into());
        }
    }
    check_adaptive(r, s.clone())?;
    check_lamp_occlusion(r, s.clone())?;
    check_tinted_coat(r, s.clone(), &dir)?;
    check_subsurface(r, s.clone(), &dir)?;
    check_caustics(r, &dir)?;
    check_sky_detail(r, s.clone(), &dir)?;
    check_sequence(r)?;
    let coats = [
        [0., 1.5, 0., -4.],
        [1., 1., 0., -4.],
        [0.5, 1.5, 0., -4.],
        [1., 1.5, 0., -4.],
    ];
    let values = r.probe(&coats, 64)?;
    for (i, [weight, ior, _, _]) in coats.into_iter().enumerate() {
        let broadened =
            (0.3_f64.powi(4) + 2. * (1. - 1. / f64::from(ior)) * 0.7_f64.powi(4)).powf(0.25);
        let expected = 0.3 + f64::from(weight) * (broadened - 0.3);
        let actual = values[coats.len() + i * 64][0];
        if (f64::from(actual) - expected).abs() > 1e-5 {
            return Err(format!("Coat IOR {ior} expected {expected}, got {actual}").into());
        }
    }
    check_sampling(r)?;
    check_boundaries(r, s.clone(), &dir)?;
    check_interfaces(r, s.clone())?;
    s.lighting.sky_stops = 1.;
    if render(r, &s, &[], [8, 8])?
        .iter()
        .any(|px| (px[2] - 4.).abs() > 1e-5)
    {
        return Err("Sky stop mismatch".into());
    }
    s.lighting.is_backdrop_hidden = true;
    if render(r, &s, &[], [8, 8])?.iter().any(|px| px[2] != 0.) {
        return Err("Backdrop still visible".into());
    }
    s.display.is_auto = true;
    r.render(&s, &[], [8, 8], false);
    let black = r.export()?;
    if image::open(&black)?
        .to_rgb8()
        .as_raw()
        .iter()
        .any(|v| *v > 0)
    {
        return Err("Auto exposure black mismatch".into());
    }
    std::fs::remove_file(black)?;
    println!("{backend}: linear HDR, sky stops, hidden backdrop and black auto exposure verified");
    check_transport(r)?;
    photometry(r)?;
    let mut s = Scene {
        samples: 128,
        is_figure_visible: false,
        depth: 1,
        ..Default::default()
    };
    s.camera = s.camera.relative_to(vec3(0., 0.36, -0.38), 1.);
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.intensity = 0.055;
    s.lighting.lamps = vec![Lamp::point()];
    let lamp = &mut s.lighting.lamps[0];
    lamp.position = vec3(-1.2, 2.65, 3.45);
    lamp.radius = 0.;
    lamp.source.intensity = 280.;
    let mut objects: Vec<_> = [0.24, 0.42, 0.68]
        .into_iter()
        .enumerate()
        .map(|(i, roughness)| {
            let mut obj = Shape::new(Kind::Sphere, i);
            obj.size = Vec3::splat(1.04);
            obj.center = vec3((i as f32 - 1.) * 1.18, 0.52, 1.76);
            obj.material = Material {
                roughness,
                ..Material::new([0.15, 0.042, 0.018])
            };
            obj
        })
        .collect();
    for name in ["bodykun", "point", "spot", "gel", "glass", "mirror"] {
        if name == "spot" {
            let mut spot = Lamp::spot();
            spot.target = objects[1].center;
            spot.position = vec3(0., 2.7, 3.8);
            spot.radius = 0.;
            s.lighting.lamps = vec![spot];
        }
        if name == "gel" {
            let source = &mut s.lighting.lamps[0].source;
            source.gel = Some([0.08, 0.65, 1.]);
            source.gel_strength = 0.95;
        }
        if name == "glass" {
            s.lighting = Default::default();
            for obj in &mut objects {
                obj.material = Material {
                    translucency: 1.,
                    roughness: obj.material.roughness,
                    ..Material::new([1.; 3])
                };
            }
            objects[0].material.roughness = 0.;
            objects[2].kind = Kind::Block;
            objects[2].size.z = 0.38;
            s.caustic_size = 4;
        }
        if name == "mirror" {
            objects[2].kind = Kind::Sphere;
            objects[2].size.z = 1.04;
            for (obj, roughness) in objects.iter_mut().zip([0., 0.42, 1.]) {
                obj.material = Material {
                    reflectivity: 1.,
                    roughness,
                    ..Material::new([1.; 3])
                };
            }
        }
        if matches!(name, "point" | "spot") {
            let mut isolated = s.clone();
            isolated.samples = 4;
            isolated.depth = 0;
            isolated.lighting.sky.is_enabled = false;
            let mut mirror = objects[1].clone();
            mirror.material = Material {
                reflectivity: 1.,
                roughness: 1.,
                ..Material::new([1.; 3])
            };
            let pixels = render(r, &isolated, &[mirror], [112, 64])?;
            if pixels[32 * 112 + 56][0] <= 0. {
                return Err(format!("Missing {name} reflection at maximum roughness").into());
            }
        }
        let pixels = if name == "bodykun" {
            let mut study = s.clone();
            study.is_figure_visible = true;
            study.camera = crate::camera::Camera::default().relative_to(vec3(0., -0.51, 3.26), 1.);
            study.lighting.lamps[0].position = vec3(-1.4, 2.8, 2.25);
            let mut figure = crate::scene::Mannequin::new("BodyKun");
            figure.pose_mut().material = Material {
                roughness: 0.36,
                ..Material::new([0.032, 0.084, 0.14])
            };
            study.figures = vec![figure];
            render(r, &study, &[], [672, 384])?
        } else {
            render(r, &s, &objects, [672, 384])?
        };
        std::fs::write(
            dir.join(format!("{name}.rgba32f")),
            bytemuck::cast_slice(&pixels),
        )?;
        std::fs::rename(r.export()?, dir.join(format!("{name}.png")))?;
        if name == "gel" {
            s.display.is_clipping_visible = true;
            r.render(&s, &objects, [672, 384], false);
            let clean = r.export()?;
            if std::fs::read(&clean)? != std::fs::read(dir.join("gel.png"))? {
                return Err("Clipping overlay leaked into PNG".into());
            }
            std::fs::remove_file(clean)?;
            for (output, stops, is_auto) in [("plus-one", 1., false), ("auto", 0., true)] {
                s.display.is_auto = is_auto;
                *s.display.compensation() = stops;
                r.render(&s, &objects, [672, 384], false);
                if r.samples != s.samples || r.read_linear()? != pixels {
                    return Err("Display changed transport".into());
                }
                std::fs::rename(r.export()?, dir.join(format!("{output}.png")))?;
            }
            s.display = Default::default();
        }
        println!("saved {name}");
    }
    s.lighting.lamps.clear();
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.intensity = 0.025;
    let mut panel = Shape::new(Kind::Plane, 0);
    panel.center = vec3(0., 1.46, 1.54);
    panel.size = vec3(2., 0.18, 0.);
    panel.material = Material {
        luminance: 20.,
        emission_colour: [1., 0.28, 0.05],
        is_two_sided: true,
        ..Material::new([0.; 3])
    };
    objects.push(panel);
    let glow = render(r, &s, &objects, [672, 384])?;
    if !glow.iter().any(|p| p[0] > 20.) {
        return Err("Emitting surface missing".into());
    }
    std::fs::rename(r.export()?, dir.join("glow.png"))?;
    println!("verified emissive panel");
    let mut study = Scene {
        samples: 64,
        figures: vec![crate::scene::Mannequin::new("BodyKun")],
        ..Default::default()
    };
    study.lighting.lamps.clear();
    study.lighting.sky.intensity = 0.02;
    study.lighting.sun.is_enabled = false;
    study.figures[0].pose_mut().material = Material {
        luminance: 1.8,
        emission_colour: [0.03, 0.4, 1.],
        ..Material::new([0.1; 3])
    };
    for angle in [0., 55.] {
        study.figures[0].pose_mut().angles[3].z = 90. - angle;
        let pixels = render(r, &study, &[], [448, 448])?;
        if !pixels.iter().any(|p| p[2] > 1.) {
            return Err("Missing mesh emission".into());
        }
        std::fs::rename(r.export()?, dir.join(format!("mesh-{angle}.png")))?;
    }
    println!("verified posed mesh emission");
    study.figures[0].pose_mut().material = Material {
        translucency: 1.,
        roughness: 0.42,
        tint_strength: 0.,
        ..Material::new([1.; 3])
    };
    study.lighting = Default::default();
    study.caustic_size = 4;
    study.samples = 128;
    let frosted = render(r, &study, &[], [448, 448])?;
    std::fs::write(
        dir.join("frosted-bodykun.rgba32f"),
        bytemuck::cast_slice(&frosted),
    )?;
    std::fs::rename(r.export()?, dir.join("frosted-bodykun.png"))?;
    println!("verified frosted mesh");
    measure_noise(r, &mut study, &dir)?;
    Ok(())
}

fn check_transport(r: &Renderer) -> Result<()> {
    const LANES: usize = 4096;
    let values = r.probe(&[[0.; 4]], 64)?;
    for (pixel, expected) in values[1..3].iter().zip([
        [
            0.25 / std::f32::consts::PI,
            0.5 / std::f32::consts::PI,
            0.75 / std::f32::consts::PI,
            1.,
        ],
        [
            0.04,
            0.96 / 1.04,
            0.25 / std::f32::consts::PI,
            (-1_f32).exp(),
        ],
    ]) {
        if !pixel
            .iter()
            .zip(expected)
            .all(|(x, y)| (x - y).abs() <= 1e-5)
        {
            return Err(format!("Analytic probe expected {expected:?}, got {pixel:?}").into());
        }
    }
    let mut fixtures = Vec::new();
    for rough in [0., 0.1, 0.42, 0.75, 1.] {
        for (eta, angles) in [
            (0., &[0., 45., 80.][..]),
            (2. / 3., &[0., 45., 80.]),
            (1.5, &[0., 41.7, 41.9, 45., 80.]),
            (1., &[45.]),
        ] {
            for &angle in angles {
                let mut coarse = reference::integrate(rough, angle, eta, 512);
                let mut fine = reference::integrate(rough, angle, eta, 1024);
                for resolution in [2048, 4096] {
                    if (0..4).all(|i| (fine[i] - coarse[i]).abs() < 0.001) {
                        break;
                    }
                    coarse = fine;
                    fine = reference::integrate(rough, angle, eta, resolution);
                }
                fixtures.push((rough, angle, eta, coarse, fine));
            }
        }
    }
    let count = fixtures.len();
    for samples in [16., 64.] {
        let cases: Vec<_> = fixtures
            .iter()
            .map(|&(rough, angle, eta, _, _)| {
                [rough as f32, angle.to_radians() as f32, eta as f32, samples]
            })
            .collect();
        let data = r.probe(&cases, LANES as u32)?;
        let mut retry = Vec::new();
        let (flux, checks) = data[cases.len()..].split_at(cases.len() * LANES);
        for ((case, rows), checks) in fixtures
            .into_iter()
            .zip(flux.chunks_exact(LANES))
            .zip(checks.chunks_exact(LANES))
        {
            let (rough, angle, eta, coarse, fine) = case;
            if checks.iter().any(|row| row[0] != 0. || !row[1].is_finite())
                || !rows.iter().flatten().all(|x| x.is_finite())
            {
                return Err(format!("Invalid camera or photon event {case:?}").into());
            }
            let compensated = checks[0][1] as f64 * (fine[0] + fine[1]);
            let mut ok = (compensated - 1.).abs() < 0.005;
            if !ok {
                println!(
                    "Compensation mismatch angle={angle} rough={rough} eta={eta} total={compensated}"
                );
            }
            let mut loss = 0.;
            for k in 0..5 {
                let batches: Vec<_> = rows
                    .chunks_exact(LANES / 16)
                    .map(|b| {
                        b.iter()
                            .map(|row| {
                                if k == 4 {
                                    (row[0] + row[1]) as f64
                                } else {
                                    row[k] as f64
                                }
                            })
                            .sum::<f64>()
                            / b.len() as f64
                    })
                    .collect();
                let mean = batches.iter().sum::<f64>() / 16.;
                let se =
                    (batches.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (16. * 15.)).sqrt();
                let channel = |v: [f64; 4]| if k == 4 { v[0] + v[1] } else { v[k] };
                let target = channel(fine);
                let error = (target - channel(coarse)).abs();
                let limit = error + 4. * se + 0.0001;
                if (mean - target).abs() > limit
                    || se > 0.005
                    || error > 0.001
                    || (k == 4 && mean > 1. + limit)
                {
                    println!(
                        "retry rough={rough} angle={angle} eta={eta} channel={k} measured={mean} target={target} se={se} quadrature={error}"
                    );
                    ok = false;
                }
                if k == 4 {
                    loss = 1. - mean;
                }
            }
            if !ok {
                retry.push(case);
            } else if angle == 0. {
                println!(
                    "rough={rough} eta={eta} single scatter loss={loss:.5} compensated={compensated:.5}"
                );
            }
        }
        if retry.is_empty() {
            println!("{count} transport probes verified");
            return Ok(());
        }
        fixtures = retry;
    }
    Err(format!("{} unresolved transport probes", fixtures.len()).into())
}

fn photometry(r: &mut Renderer) -> Result<()> {
    use std::f32::consts::PI;
    let mut s = Scene {
        samples: 32,
        depth: 0,
        is_floor_finite: true,
        floor_size: glam::Vec2::splat(0.1),
        ..Default::default()
    };
    s.lighting.sky.is_enabled = false;
    s.lighting.sun.is_enabled = false;
    let mut wall = Shape::new(Kind::Plane, 0);
    wall.center = vec3(0., 1.14, 0.);
    wall.size = vec3(4., 4., 0.);
    wall.material = Material {
        roughness: 0.,
        specular: 0.,
        ..Material::new([1.; 3])
    };
    let measure = |renderer: &mut Renderer, scene: &Scene, shapes: &[Shape]| -> Result<f32> {
        let pixels = render(renderer, scene, shapes, [128, 128])?;
        let mut total = 0.;
        for y in 62..66 {
            for x in 62..66 {
                total += Vec3::from_slice(&pixels[128 * y + x]).dot(crate::lighting::LUMA);
            }
        }
        Ok(total * PI / 16.)
    };
    let mut point = Lamp::point();
    point.source.intensity = 400. * PI;
    point.radius = 0.;
    for (cm, lux) in [(100., 100.), (200., 25.)] {
        point.position = wall.center + Vec3::Z * (cm / crate::scene::CM_PER_UNIT as f32);
        s.lighting.lamps = vec![point.clone()];
        let actual = measure(r, &s, std::slice::from_ref(&wall))?;
        println!("Point at {cm} cm: {actual} lux");
        if (actual / lux - 1.).abs() > 0.004 {
            return Err("Incorrect point falloff".into());
        }
    }
    let mut lamp = Lamp::area();
    lamp.is_luminance = true;
    lamp.source.intensity = 10.;
    lamp.source.colour = Some([1.; 3]);
    lamp.position = wall.center + vec3(0.9, 0., 1.);
    lamp.target = lamp.position - Vec3::Z;
    if let crate::lighting::Emitter::Area { size, .. } = &mut lamp.emitter {
        *size = glam::Vec2::splat(0.5);
    }
    let mut panel = Shape::new(Kind::Plane, 1);
    panel.center = lamp.position;
    panel.size = vec3(0.5, 0.5, 0.);
    panel.rotation.y = 180.;
    panel.material.luminance = lamp.source.intensity;
    s.lighting.lamps = vec![lamp];
    s.samples = 128;
    let direct = measure(r, &s, std::slice::from_ref(&wall))?;
    s.lighting.lamps.clear();
    let glow = measure(r, &s, &[wall, panel])?;
    println!("Lamp {direct} lux, emissive rectangle {glow} lux");
    if direct <= 0. || (glow / direct - 1.).abs() > 0.03 {
        return Err("Panel irradiance mismatch".into());
    }
    Ok(())
}

fn check_interfaces(r: &mut Renderer, mut s: Scene) -> Result<()> {
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.colour = Some([1.; 3]);
    s.lighting.sky.intensity = 1.;
    s.caustic_size = 2;
    s.samples = 32;
    let mut slab = Shape::new(Kind::Block, 0);
    slab.center = vec3(0., 1.14, 0.);
    slab.size = vec3(4., 4., 0.8);
    slab.material = Material {
        translucency: 1.,
        roughness: 0.,
        ..Material::new([1.; 3])
    };
    let mut inner = slab.clone();
    inner.size.z = 0.4;
    inner.material.ior = 1.33;
    let mut sheet = slab.clone();
    sheet.kind = Kind::Plane;
    sheet.size.z = 0.;
    for shapes in [vec![sheet], vec![slab.clone()], vec![slab, inner]] {
        let pixels = render(r, &s, &shapes, [16, 16])?;
        let centre = pixels[8 * 16 + 8];
        if (centre[0] - 1.).abs() > 1e-5 {
            return Err(format!("Lossless glass mismatch: {centre:?}").into());
        }
    }
    println!("verified sheet and nested glass in unit sky");
    Ok(())
}

// Estimate error against the next 1024 samples, excluding the timed prefix.
fn measure_noise(r: &mut Renderer, scene: &mut Scene, dir: &std::path::Path) -> Result<()> {
    use std::time::{Duration, Instant};
    scene.samples = 4096;
    let start = Instant::now();
    loop {
        for _ in 0..4 {
            r.render(scene, &[], [448, 448], false);
        }
        r.gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        if start.elapsed() >= Duration::from_secs(1) || r.samples >= 3072 {
            break;
        }
    }
    let elapsed = start.elapsed();
    let n = r.samples;
    let timed = r.read_linear()?;
    std::fs::rename(r.export()?, dir.join("one-second.png"))?;
    for _ in 0..1024 {
        r.render(scene, &[], [448, 448], false);
    }
    let final_pixels = r.read_linear()?;
    let mut squared = 0_f64;
    for (a, b) in timed.iter().zip(&final_pixels) {
        if a[3] != n as f32 || b[3] != (n + 1024) as f32 {
            return Err("Non-finite path in timed frame".into());
        }
        let diff = Vec3::from_slice(a) - Vec3::from_slice(b);
        squared += (diff.dot(crate::lighting::LUMA) as f64 * (n + 1024) as f64 / 1024.).powi(2);
    }
    println!(
        "Frosted mesh {n} samples in {:.3}s, linear luminance RMSE {:.6} against subsequent 1024 samples",
        elapsed.as_secs_f64(),
        (squared / timed.len() as f64).sqrt()
    );
    std::fs::rename(r.export()?, dir.join("converged.png"))?;
    Ok(())
}

fn check_boundaries(r: &mut Renderer, mut s: Scene, dir: &std::path::Path) -> Result<()> {
    s.lighting.sky.colour = Some([1.; 3]);
    s.lighting.sky.intensity = 1.;
    s.lighting.sun.is_enabled = false;
    s.lighting.environment.image = Some(Picture::panorama(
        "uniform".into(),
        image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_pixel(
            128,
            64,
            image::Rgb([1.; 3]),
        )),
    )?);
    s.caustic_size = 2;
    s.samples = 16;
    let mut shell = Shape::new(Kind::Sphere, 0);
    shell.center = vec3(0., 1.14, 5.);
    shell.size = Vec3::splat(2.);
    shell.material = Material {
        ior: 1.,
        roughness: 0.,
        translucency: 1.,
        light_absorption: 0.5,
        ..Material::new([1.; 3])
    };
    let mut rotated = shell.clone();
    rotated.kind = Kind::Block;
    rotated.rotation.z = 90.;
    rotated.size = vec3(0.4, 2., 1.);
    rotated.center.x = 0.6;
    let center = render(r, &s, &[rotated], [128, 64])?[32 * 128 + 64][0];
    println!(
        "Rotated glass interior measured={center} expected={}",
        (-0.5_f32).exp()
    );
    if (center - (-0.5_f32).exp()).abs() > 0.001 {
        return Err("Incorrect initial medium inside rotated glass".into());
    }
    let mut interior = s.clone();
    interior.is_figure_visible = true;
    let mut figure = crate::scene::Mannequin::new("BodyChan");
    figure.position = vec3(0., 0., 4.9);
    figure.pose_mut().material = Material {
        light_absorption: 0.9,
        ..shell.material
    };
    figure.pose_mut().angles[3].z = 35.;
    interior.figures = vec![figure.clone()];
    let base = render(r, &interior, &[], [192, 108])?;
    interior.figures[0] = crate::scene::Mannequin::new("BodyKun");
    interior.figures[0].position.x = 10.;
    interior.figures.push(figure);
    let center = 54 * 192 + 96;
    for is_visible in [false, true] {
        interior.figures[0].is_visible = is_visible;
        let copy = render(r, &interior, &[], [192, 108])?;
        println!(
            "Interior BodyChan first_visible={is_visible} base={} relocated={}",
            base[center][0], copy[center][0]
        );
        if base[center][0] >= 0.99
            || base
                .iter()
                .zip(&copy)
                .any(|(a, b)| (a[0] - b[0]).abs() > 1e-5)
        {
            return Err("Relocated glass mesh changed interior absorption".into());
        }
    }
    std::fs::rename(r.export()?, dir.join("interior-copy.png"))?;
    let mut tinted = shell.clone();
    tinted.center.x += 0.55;
    tinted.material = Material {
        ior: 1.,
        roughness: 0.,
        translucency: 1.,
        light_absorption: 0.25,
        ..Material::new([0.08, 0.52, 0.95])
    };
    render(r, &s, &[tinted], [384, 216])?;
    std::fs::rename(r.export()?, dir.join("interior.png"))?;
    let mut bubble = shell.clone();
    bubble.size = Vec3::ONE;
    bubble.material.light_absorption = 0.;
    let mut valid = true;
    for (objects, distance) in [(vec![shell.clone()], 1_f32), (vec![bubble, shell], 0.4995)] {
        let pixel = render(r, &s, &objects, [8, 8])?[36][0];
        println!("Interior: {pixel} expected {}", (-distance).exp());
        valid &= (pixel - (-distance).exp()).abs() < 1e-5;
    }
    let mut wall = Shape::new(Kind::Plane, 0);
    wall.center = vec3(0., 1.14, 0.);
    wall.size = vec3(4., 4., 0.);
    wall.material = Material {
        specular: 0.,
        ..Material::new([1.; 3])
    };
    let mut sheet = wall.clone();
    sheet.center.z = 0.02;
    sheet.material = Material {
        ior: 1.,
        roughness: 0.,
        translucency: 1.,
        ..Material::new([1.; 3])
    };
    s.samples = 64;
    for depth in [0, 1] {
        s.depth = depth;
        for objects in [vec![wall.clone()], vec![wall.clone(), sheet.clone()]] {
            let pixels = render(r, &s, &objects, [64, 64])?;
            let mean = pixels.iter().map(|p| p[0] as f64).sum::<f64>() / pixels.len() as f64;
            println!("Sky depth={depth} surfaces={} mean={mean}", objects.len());
            valid &= (mean - 1.).abs() < 0.005;
        }
    }
    for angle in [40_f32, 45.] {
        let cases = [0., 0.5, 1.].map(|strength| [strength, angle.to_radians(), 0., -1.]);
        let rows = r.probe(&cases, 64)?;
        for (i, case) in cases.iter().enumerate() {
            let samples = &rows[3 + i * 64..3 + (i + 1) * 64];
            let theta = f64::from(angle).to_radians();
            let c = theta.cos();
            let f = reference::fresnel(c, 1.5);
            let branch = if f == 1. { 1. } else { f * f64::from(case[0]) };
            let alpha = 0.25;
            let g = 2. / (1. + (1. + (alpha * theta.tan()).powi(2)).sqrt());
            let pdf = branch * g / (4. * c * std::f64::consts::PI * alpha * alpha);
            let value = pdf * g / c;
            println!(
                "Reflection angle={angle} strength={} actual={:?} expected={pdf},{value}",
                case[0], samples[0]
            );
            valid &= (f64::from(samples[0][0]) - pdf).abs() < 1e-5
                && (f64::from(samples[0][1]) - value).abs() < 1e-5;
            if f == 1. {
                valid &= samples
                    .iter()
                    .all(|v| v[2] == 0. && (v[3] - 1.).abs() < 1e-5);
            }
        }
    }
    if !valid {
        return Err("Boundary regression".into());
    }
    Ok(())
}

fn check_sampling(r: &Renderer) -> Result<()> {
    let cases = [
        [0., 1., 0., -2.],
        [1., 1., 0., -2.],
        [0.36, 0.65, 0., -2.],
        [1., 0.5, 0., -2.],
        [1., 0.1, 0., -2.],
    ];
    const LANES: usize = 4096;
    let data = r.probe(&cases, LANES as u32)?;
    let (evaluated, sampled) = data[cases.len()..].split_at(cases.len() * LANES);
    let mean = |rows: &[[f32; 4]], k: usize| {
        rows.iter().map(|v| f64::from(v[k])).sum::<f64>() / LANES as f64
    };
    let variance = |rows: &[[f32; 4]], k: usize| {
        rows.iter()
            .map(|v| (f64::from(v[k]) - 1.).powi(2))
            .sum::<f64>()
            / LANES as f64
    };
    let pi = std::f64::consts::PI;
    for ((case, eval), samples) in cases
        .iter()
        .zip(evaluated.chunks_exact(LANES))
        .zip(sampled.chunks_exact(LANES))
    {
        let rough = f64::from(case[0]);
        let c = f64::from(case[1]);
        let sin = (1. - c * c).sqrt();
        let a = 1. / (1. + rough * (0.5 - 2. / (3. * pi)));
        let avg = a * (1. + rough * (2. / 3. - 28. / (15. * pi)));
        let g = sin * (c.acos() - sin * c) + (2. / 3.) * (sin / c * (1. - sin.powi(3)) - sin);
        let single = a * (1. + rough * g / pi);
        let grey = 0.5 * single + 0.5 * avg / (1. + avg) * (1. - single);
        println!(
            "rough={rough} cosine={c} grey={} white={} valid={} pdf={} sampled={} mass={} variance cosine={} CLTC={}",
            mean(eval, 0),
            mean(eval, 1),
            mean(eval, 2),
            mean(eval, 3),
            mean(samples, 0),
            mean(samples, 1),
            variance(eval, 1),
            variance(samples, 0)
        );
        if (mean(eval, 0) - grey).abs() > 0.001
            || (mean(eval, 1) - 1.).abs() > 0.002
            || eval.iter().any(|v| {
                !v.iter().all(|x| x.is_finite())
                    || v[2] != 1.
                    || (f64::from(v[3]) - 0.5 / pi).abs() > 1e-5
            })
        {
            return Err(format!("EON or bounded GGX mismatch at {case:?}").into());
        }
        if (mean(samples, 0) - 1.).abs() > 0.003
            || (mean(samples, 1) - 1.).abs() > 0.003
            || samples
                .iter()
                .any(|v| v[2] < 0. || v[3] <= 0. || !v.iter().all(|x| x.is_finite()))
        {
            return Err(format!("Diffuse sampling energy or density mismatch at {case:?}").into());
        }
        if c < 0.6 && variance(samples, 0) >= variance(eval, 1) {
            return Err("No grazing variance reduction".into());
        }
    }
    Ok(())
}

fn check_sequence(r: &Renderer) -> Result<()> {
    let data = r.probe(&[[0., 0., 0., -3.]; 64], 256)?;
    let sequences = &data[64..64 + 256 * 64];
    let mut worst = 0;
    for bits in [6, 7, 8] {
        let count = 1 << bits;
        let mut squared = 0.;
        for pixel in sequences.chunks_exact(256) {
            let hits = pixel[..count]
                .iter()
                .filter(|p| p[0] + 0.7 * p[1] < 0.8)
                .count();
            squared += (hits as f64 / count as f64 - 0.45).powi(2);
            for x in 0..=bits {
                for y in 0..=bits - x {
                    let z = bits - x - y;
                    let mut bins = [0u16; 256];
                    for p in &pixel[..count] {
                        let cell = |i: usize, b: usize| (p[i] * (1usize << b) as f32) as usize;
                        let index = (cell(0, x) << (y + z)) + (cell(1, y) << z) + cell(2, z);
                        bins[index] += 1;
                        worst =
                            worst.max(bins[index].saturating_sub(if bits == 7 { 2 } else { 1 }));
                    }
                }
            }
        }
        println!(
            "Subpixel edge {count} spp RMSE {:.6}",
            (squared / 64.).sqrt()
        );
    }
    if worst != 0 {
        return Err(format!("3D sample strata overfilled by {worst}").into());
    }
    Ok(())
}

fn check_caustics(r: &mut Renderer, dir: &std::path::Path) -> Result<()> {
    let mut scene = Scene {
        samples: 64,
        depth: 0,
        is_figure_visible: false,
        caustic_size: 2,
        ..Default::default()
    };
    scene.camera = scene.camera.relative_to(vec3(0., 0.69, 2.5), 1.);
    scene.floor = Material {
        specular: 0.,
        roughness: 1.,
        ..Material::new([0.6; 3])
    };
    scene.lighting.lamps.clear();
    scene.lighting.sky.is_enabled = false;
    scene.lighting.elevation = 30.;
    scene.lighting.azimuth = 0.;
    scene.lighting.softness = 0.;
    scene.lighting.sun.colour = Some([1.; 3]);
    let mut sphere = Shape::new(Kind::Sphere, 0);
    sphere.center = scene.lighting.sun_direction() * 0.7;
    sphere.size = Vec3::splat(0.38);
    sphere.material = Material {
        ior: 1.5,
        translucency: 1.,
        roughness: 0.,
        ..Material::new([1.; 3])
    };
    let mut focus = scene.clone();
    focus.lighting.azimuth = -70.;
    focus.lighting.elevation = 52.;
    focus.lighting.softness = 0.53;
    focus.lighting.sky.is_enabled = true;
    focus.lighting.sky.intensity = 0.10;
    focus.lighting.sun.intensity = 2.;
    focus.floor.color = [0.36, 0.23, 0.15];
    focus.camera = focus.camera.relative_to(vec3(0., 0.04, 0.78), 1.);
    let mut lens = sphere.clone();
    lens.size = Vec3::splat(0.53);
    lens.center = vec3(-0.17, 0.285, 0.05);
    lens.material.color = [0.13, 0.65, 0.9];
    lens.material.tint_strength = 2.5;
    render(r, &focus, std::slice::from_ref(&lens), [480, 300])?;
    std::fs::rename(r.export()?, dir.join("floor-focus.png"))?;
    focus.floor.specular = 1.;
    focus.floor.reflectivity = 1.;
    focus.floor.roughness = 0.58;
    focus.lighting.sky.is_enabled = false;
    let glossy = render(r, &focus, std::slice::from_ref(&lens), [480, 300])?;
    std::fs::rename(r.export()?, dir.join("floor-glossy.png"))?;
    focus.caustic_size = 0;
    let fallback = render(r, &focus, &[lens], [480, 300])?;
    let brighter = glossy
        .iter()
        .zip(&fallback)
        .filter(|(a, b)| a[2] > b[2] + 0.01)
        .count();
    println!("Glossy floor pixels above analytic fallback: {brighter}");
    sphere.material.ior = 1.;
    let measure = |r: &mut Renderer, s: &Scene, shapes: &[Shape]| -> Result<f64> {
        let pixels = render(r, s, shapes, [96, 64])?;
        let mut total = 0.;
        for y in 49..51 {
            for x in 44..52 {
                total += f64::from(pixels[y * 96 + x][0]);
            }
        }
        Ok(total / 16.)
    };
    let mut valid = true;
    for (rough, intensity) in [(0., 2.), (1., 2.), (1., 1_000_000.)] {
        scene.floor.roughness = rough;
        scene.lighting.sun.intensity = intensity;
        let direct = measure(r, &scene, &[])?;
        let transmitted = measure(r, &scene, std::slice::from_ref(&sphere))?;
        println!(
            "Floor roughness={rough} lux={intensity} direct={direct} photons={transmitted} ratio={}",
            transmitted / direct
        );
        valid &= direct > 0. && (transmitted / direct - 1.).abs() < 0.025;
    }
    let mut split = scene.clone();
    split.floor.roughness = 0.;
    split.floor.diffuse_roughness = Some(1.);
    let expected = measure(r, &scene, &[])?;
    let actual = measure(r, &split, &[])?;
    let focused = measure(r, &split, std::slice::from_ref(&sphere))?;
    println!(
        "Independent diffuse roughness direct={} photons={}",
        actual / expected,
        focused / expected
    );
    if (actual / expected - 1.).abs() > 1e-5 || (focused / expected - 1.).abs() > 0.025 {
        return Err("Diffuse response follows specular roughness".into());
    }
    let mut glossy_scene = scene.clone();
    glossy_scene.floor.reflectivity = 1.;
    glossy_scene.floor.specular = 1.;
    glossy_scene.floor.roughness = 0.58;
    glossy_scene.lighting.sun.intensity = 2.;
    let direct = measure(r, &glossy_scene, &[])?;
    glossy_scene.floor.diffuse_roughness = Some(0.);
    let independent = measure(r, &glossy_scene, &[])?;
    if (independent / direct - 1.).abs() > 1e-5 {
        return Err("Glossy response follows diffuse roughness".into());
    }
    let through = measure(r, &glossy_scene, std::slice::from_ref(&sphere))?;
    println!("Glossy index-matched ratio={}", through / direct);
    if brighter < 10 || direct <= 0. || (through / direct - 1.).abs() > 0.03 {
        return Err("Glossy floor photon response mismatch".into());
    }
    scene.lighting.sun.intensity = 2.;
    for samples in [4, 16, 64, 256] {
        scene.samples = samples;
        let reference = render(r, &scene, &[], [96, 64])?;
        let pixels = render(r, &scene, std::slice::from_ref(&sphere), [96, 64])?;
        let mut squared = 0.;
        for y in 49..51 {
            for x in 44..52 {
                let i = y * 96 + x;
                squared += f64::from(pixels[i][0] / reference[i][0] - 1.).powi(2);
            }
        }
        println!(
            "Floor {samples} spp relative RMSE {:.6}",
            (squared / 16.).sqrt()
        );
    }
    if !valid {
        return Err("Index-matched floor caustic changed illumination".into());
    }
    Ok(())
}

fn check_sky_detail(r: &mut Renderer, mut s: Scene, dir: &std::path::Path) -> Result<()> {
    s.depth = 0;
    s.samples = 32;
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.intensity = 1.;
    s.lighting.sky.colour = Some([1.; 3]);
    s.lighting.environment.rotation = 0.;
    let mut wall = Shape::new(Kind::Plane, 0);
    wall.center = vec3(0., 1.14, 0.);
    wall.size = vec3(8., 8., 0.);
    wall.material = Material {
        roughness: 0.,
        specular: 0.,
        ..Material::new([1.; 3])
    };
    for (column, rotation, name) in [(0, 0., "seam"), (256, 90., "rotated")] {
        s.lighting.environment.rotation = rotation;
        let mut sky = image::Rgb32FImage::from_pixel(1024, 512, image::Rgb([0.125; 3]));
        sky.put_pixel(column, 256, image::Rgb([65536.; 3]));
        s.lighting.environment.image = Some(Picture::panorama(
            name.into(),
            image::DynamicImage::ImageRgb32F(sky),
        )?);
        let pixels = render(r, &s, std::slice::from_ref(&wall), [192, 108])?;
        std::fs::rename(r.export()?, dir.join(format!("sky-{name}.png")))?;
        // For an equatorial texel facing the normal, projected solid angle
        // equals the squared angular pitch to second order.
        let expected = 0.125 + (65536. - 0.125) * std::f64::consts::PI / 512_f64.powi(2);
        let mean = pixels.iter().map(|p| f64::from(p[0])).sum::<f64>() / pixels.len() as f64;
        let error = (pixels
            .iter()
            .map(|p| (f64::from(p[0]) - expected).powi(2))
            .sum::<f64>()
            / pixels.len() as f64)
            .sqrt();
        println!("Sky {name} expected={expected} mean={mean} RMSE={error}");
        if (mean - expected).abs() > 0.01 || error > 0.15 {
            return Err("Unresolved bright sky texel".into());
        }
    }
    // Editing a plane must preserve its texture address after a variable-size sky table.
    let file = dir.join("red-plane.png");
    image::RgbImage::from_pixel(2, 2, image::Rgb([255, 0, 0])).save(&file)?;
    wall.center.z = 2.; // Keep the entire plane in front of the finite floor.
    wall.image = Some(Picture::import(&file, false)?);
    std::fs::remove_file(file)?;
    for width in [7.5, 8.] {
        wall.size.x = width;
        let pixels = render(r, &s, std::slice::from_ref(&wall), [32, 32])?;
        if let Some((index, pixel)) = pixels
            .iter()
            .enumerate()
            .find(|(_, p)| p[0] <= 0. || p[1] != 0. || p[2] != 0.)
        {
            return Err(format!("Plane after sky table, pixel {index} was {pixel:?}").into());
        }
    }
    s.floor = wall.material;
    s.floor_size = glam::Vec2::splat(40.);
    s.lighting.environment.rotation = 0.;
    for peak in [0., 4194304.] {
        let mut sky = image::Rgb32FImage::new(1024, 512);
        sky.put_pixel(512, 0, image::Rgb([peak; 3]));
        s.lighting.environment.image = Some(Picture::panorama(
            "pole".into(),
            image::DynamicImage::ImageRgb32F(sky),
        )?);
        let pixels = render(r, &s, &[], [128, 64])?;
        let strip = &pixels[52 * 128..];
        let mean = strip.iter().map(|v| f64::from(v[0])).sum::<f64>() / strip.len() as f64;
        // At the pole the first row is clamped through half a texel and
        // tapers linearly over the next one. Its first moment is 13/24.
        let pitch = std::f64::consts::PI / 512.;
        let expected = f64::from(peak) * pitch.powi(3) * 13. / (24. * std::f64::consts::PI);
        println!("Polar sky expected={expected} mean={mean}");
        if (mean - expected).abs() > 0.02 * expected {
            return Err("Polar sky energy mismatch".into());
        }
    }
    Ok(())
}

fn check_subsurface(r: &mut Renderer, mut s: Scene, dir: &std::path::Path) -> Result<()> {
    s.depth = 0;
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.is_enabled = false;
    s.samples = 128;
    let mut lamp = Lamp::area();
    lamp.is_luminance = true;
    lamp.source.intensity = 1.;
    lamp.source.colour = Some([1.; 3]);
    lamp.position = vec3(0., 1.14, 0.);
    lamp.target = vec3(0., 1.14, 1.);
    if let crate::lighting::Emitter::Area { size, .. } = &mut lamp.emitter {
        *size = glam::Vec2::splat(4.);
    }
    s.lighting.lamps = vec![lamp];
    let mut slab = Shape::new(Kind::Block, 0);
    slab.center = vec3(0., 1.14, 0.6);
    slab.size = vec3(3., 3., 0.01);
    slab.material = Material {
        ior: 1.,
        specular: 0.,
        roughness: 0.,
        scatter_depth: 0.1,
        scatter_intensity: 1.,
        ..Material::new([1.; 3])
    };
    let mut objects = vec![];
    for i in 0..3 {
        let mut tile = slab.clone();
        tile.center.x = (i as f32 - 1.) * 1.22;
        tile.size = vec3(1.1, 1.65, [0.01, 0.1, 0.4][i]);
        objects.push(tile);
    }
    // A dense scattering view exercises both the queue and its inline overflow path.
    let mut preview = s.clone();
    preview.samples = 1;
    let size = [801, 501];
    let reference = render(r, &preview, &objects, size)?;
    r.render(&preview, &objects, size.map(|v| 2 * v), true);
    if r.read_linear()? != reference {
        return Err("Moving and stationary subsurface samples differ".into());
    }
    preview.samples = 2;
    r.render(&preview, &objects, size, false);
    if r.read_linear()? != reference {
        return Err("Queued and inline subsurface samples differ".into());
    }
    render(r, &s, &objects, [384, 216])?;
    std::fs::rename(r.export()?, dir.join("scattering.png"))?;
    let mut previous = 1.;
    let mut valid = true;
    for thickness in [0.01, 0.1, 0.4] {
        slab.size.z = thickness;
        let pixels = render(r, &s, std::slice::from_ref(&slab), [64, 64])?;
        let mut mean = 0.;
        for y in 28..36 {
            for x in 28..36 {
                mean += pixels[y * 64 + x][0] / 64.;
            }
        }
        let ballistic = (-thickness / slab.material.scatter_depth).exp();
        println!("SSS thickness={thickness} outgoing={mean} unscattered={ballistic}");
        valid &= mean <= previous + 0.01 && mean >= ballistic - 0.015;
        previous = mean;
    }
    slab.kind = Kind::Plane;
    slab.size.z = 0.;
    let pixels = render(r, &s, &[slab], [64, 64])?;
    let transmitted = pixels[31 * 64..33 * 64].iter().map(|v| v[0]).sum::<f32>() / 128.;
    println!("Virtual sheet outgoing={transmitted}");
    valid &= (0.89..=1.01).contains(&transmitted);
    let cases = [[1., 0., 0., -5.], [1.5, 0., 0., -5.], [1.5, 2., 0., -5.]];
    let samples = r.probe(&cases, 4096)?;
    for (params, rows) in cases.iter().zip(samples[cases.len()..].chunks_exact(4096)) {
        let ior = f64::from(params[0]);
        let absorption = f64::from(params[1]);
        let f = if ior == 1. {
            0.
        } else {
            -1.44 / (ior * ior) + 0.71 / ior + 0.668 + 0.0636 * ior
        };
        let virtual_scale = 1. + 4. * (1. + f) / (3. * (1. - f));
        for (k, ratio) in [0., 1., 4.].into_iter().enumerate() {
            let albedo = 10. / (10. + ratio * absorption);
            let tau = (3. * (1. - albedo)).sqrt();
            let expected = 0.5 * albedo * ((-tau).exp() + (-virtual_scale * tau).exp());
            let measured = rows.iter().map(|v| f64::from(v[k])).sum::<f64>() / rows.len() as f64;
            println!("Dipole IOR={ior} channel={k} measured={measured} expected={expected}");
            valid &= (measured - expected).abs() < 0.002;
        }
    }
    if !valid {
        return Err("Subsurface transmission outside energy bounds".into());
    }
    Ok(())
}

fn check_tinted_coat(r: &mut Renderer, mut s: Scene, dir: &std::path::Path) -> Result<()> {
    s.lighting.sky.is_enabled = false;
    s.lighting.sun.colour = Some([1.; 3]);
    s.lighting.sun.intensity = 2.;
    s.lighting.softness = 0.;
    s.lighting.elevation = 0.;
    s.samples = 8;
    s.depth = 0;
    let mut wall = Shape::new(Kind::Plane, 0);
    wall.center = vec3(0., 1.14, 2.);
    wall.size = vec3(5., 5., 0.);
    wall.material = Material {
        roughness: 0.,
        coat: 1.,
        coat_colour: [0.25, 0.5, 1.],
        specular: 0.,
        ..Material::new([1.; 3])
    };
    let mut valid = true;
    for (ior, degrees) in [
        (1.5_f32, 0_f32),
        (1., 60.),
        (1.5, 60.),
        (1.5, 85.),
        (2., 85.),
    ] {
        wall.material.coat_ior = ior;
        s.lighting.azimuth = degrees;
        let p = render(r, &s, std::slice::from_ref(&wall), [128, 128])?[64 * 128 + 64];
        let internal = (degrees.to_radians().sin() / ior).asin();
        let exponent = 0.5 * (1. + 1. / internal.cos());
        println!("Coat {degrees} degrees IOR={ior} red/blue={}", p[0] / p[2]);
        if p[2] <= 0.
            || (p[0] / p[2] - 0.25_f32.powf(exponent)).abs() > 1e-4
            || (p[1] / p[2] - 0.5_f32.powf(exponent)).abs() > 1e-4
        {
            valid = false;
        }
    }
    wall.material.coat_ior = 1.5;
    let mut dark = s.clone();
    dark.lighting.sun.is_enabled = false;
    let mut panel = wall.clone();
    panel.material.luminance = 1.;
    panel.material.coat_colour = [0.25, 0., 1.];
    let visible = render(r, &dark, std::slice::from_ref(&panel), [128, 128])?[64 * 128 + 64];
    panel.center += vec3(0.2, 0., 1.);
    panel.rotation.y = 180.;
    panel.size = vec3(0.04, 0.04, 0.);
    let mut receiver = wall.clone();
    receiver.material.coat = 0.;
    let reflected = render(r, &dark, &[receiver, panel], [128, 128])?[64 * 128 + 64];
    println!("Coated emission visible={visible:?} reflected={reflected:?}");
    valid &= (visible[0] - 0.5).abs() < 1e-5
        && visible[1] == 0.
        && (visible[2] - 1.).abs() < 1e-5
        && reflected[2] > 0.
        && reflected[1] == 0.
        && (0.494..0.499).contains(&(reflected[0] / reflected[2]));
    if !valid {
        return Err("Coat optical path mismatch".into());
    }
    let mut black = wall.clone();
    black.material = Material {
        ior: 1.,
        color: [0.; 3],
        coat_roughness: 0.,
        specular: 1.,
        ..wall.material
    };
    s.lighting.azimuth = 0.;
    s.lighting.softness = 10.;
    s.samples = 64;
    for ior in [1., 1.5] {
        black.material.coat_ior = ior;
        let pixels = render(r, &s, std::slice::from_ref(&black), [64, 64])?;
        let mut highlight = 0.;
        for y in 28..36 {
            for x in 28..36 {
                let pixel = pixels[64 * y + x];
                if (pixel[2] - pixel[0]).abs() > 1e-5 {
                    return Err("Coat tinted its own reflection".into());
                }
                highlight += pixel[0];
            }
        }
        println!(
            "Coat IOR={ior} black substrate highlight={}",
            highlight / 64.
        );
        if (ior == 1.) != (highlight == 0.) {
            return Err("Independent coat IOR mismatch".into());
        }
    }
    let mut ball = Shape::new(Kind::Sphere, 0);
    ball.center = vec3(0., 1.14, 1.);
    ball.size = Vec3::splat(2.);
    ball.material = Material {
        specular: 1.,
        roughness: 0.45,
        coat_roughness: 0.24,
        ..wall.material
    };
    s.lighting.azimuth = -35.;
    s.lighting.elevation = 28.;
    s.lighting.softness = 5.;
    s.lighting.sky.is_enabled = true;
    s.lighting.sky.intensity = 0.15;
    s.samples = 128;
    for (name, colour) in [("clear", [1.; 3]), ("tinted", wall.material.coat_colour)] {
        ball.material.coat_colour = colour;
        render(r, &s, std::slice::from_ref(&ball), [320, 240])?;
        std::fs::rename(r.export()?, dir.join(format!("coat-{name}.png")))?;
    }
    Ok(())
}

fn check_lamp_occlusion(r: &mut Renderer, mut s: Scene) -> Result<()> {
    s.camera = s.camera.relative_to(vec3(0., 0.69, 2.5), 1.);
    s.is_floor_finite = false;
    s.caustic_size = 2;
    s.samples = 4;
    s.depth = 0;
    s.floor = Material {
        reflectivity: 1.,
        roughness: 0.02,
        ..Material::new([1.; 3])
    };
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.colour = Some([0., 0., 1.]);
    s.lighting.sky.intensity = 10.;
    let mut panel = Lamp::area();
    panel.position = vec3(0., 0.2, -1.1);
    panel.target = panel.position + Vec3::Z;
    panel.source.colour = Some([1., 0., 0.]);
    if let crate::lighting::Emitter::Area { size, .. } = &mut panel.emitter {
        *size = glam::Vec2::splat(1.);
    }
    s.lighting.lamps = vec![panel];
    let mut lens = Shape::new(Kind::Sphere, 0);
    lens.center = vec3(0., 0.108, -0.6);
    lens.size = Vec3::splat(0.2);
    lens.material = Material {
        ior: 1.,
        translucency: 1.,
        roughness: 0.,
        ..Material::new([1.; 3])
    };
    let index = 50 * 96 + 48;
    let base = render(r, &s, &[], [96, 64])?[index];
    let through = render(r, &s, &[lens], [96, 64])?[index];
    println!("Finite source reflection direct={base:?} through={through:?}");
    if base[0] <= 0. || through[2] > base[2] + 1e-4 {
        return Err("Sky leaked through a finite emitter".into());
    }
    Ok(())
}

pub fn reuse(r: &mut Renderer) -> Result<()> {
    use crate::renderer::Reuse;
    let dir = std::path::Path::new("references").join(if r.is_hardware_enabled() {
        "ray-query"
    } else {
        "compute"
    });
    std::fs::create_dir_all(&dir)?;
    let mut s = Scene {
        is_figure_visible: false,
        depth: 2,
        samples: 8,
        caustic_size: 0,
        ..Default::default()
    };
    s.lighting.sky.is_enabled = false;
    s.lighting.sun.is_enabled = false;
    s.lighting.lamps = vec![Lamp::area()];
    s.lighting.lamps[0].source.intensity = 24.;
    s.lighting.lamps[0].position = vec3(-1.4, 2.6, 2.1);
    s.lighting.lamps[0].target = vec3(0., 0.6, 1.);
    let mut wall = Shape::new(Kind::Plane, 0);
    wall.size = vec3(8., 6., 0.);
    wall.center = vec3(0., 1.14, 0.);
    wall.material = Material {
        roughness: 0.,
        specular: 0.,
        ..Material::new([0.68; 3])
    };
    let mut ball = Shape::new(Kind::Sphere, 1);
    ball.size = Vec3::splat(1.4);
    ball.center = vec3(-0.58, 0.7, 1.);
    ball.material = Material {
        roughness: 0.42,
        ..Material::new([0.65, 0.10, 0.025])
    };
    let mut small = ball.clone();
    small.center = vec3(0.6, 0.48, 1.45);
    small.size = Vec3::splat(0.96);
    small.material.color = [0.09, 0.36, 0.65];
    for name in ["bounce", "caustic", "smooth", "cylinder"] {
        let mut shapes = vec![wall.clone(), ball.clone(), small.clone()];
        if name != "bounce" {
            shapes.pop();
            shapes[1].center = vec3(-0.42, 1.14, 0.76);
            shapes[1].size = Vec3::splat(0.94);
            if name == "cylinder" {
                shapes[1].kind = Kind::Cylinder;
                shapes[1].size = vec3(0.78, 1.65, 0.78);
            }
            shapes[1].material = Material {
                roughness: if name == "caustic" { 0.42 } else { 0. },
                translucency: 1.,
                ior: 1.5,
                ..Material::new([0.2, 0.78, 1.])
            };
            s.lighting.lamps.clear();
            s.lighting.sun.is_enabled = true;
            s.lighting.sun.intensity = 3.;
            s.lighting.azimuth = -40.;
            s.lighting.elevation = if name == "cylinder" { 0. } else { 12. };
            s.lighting.softness = 0.53;
            s.depth = 0;
        }
        let mut reference = Vec::new();
        let mut caustic_reference = None;
        let mut baseline_mean = 0.;
        for (mode, label) in [
            (Reuse::Off, "base"),
            (Reuse::Path, "pt"),
            (Reuse::Bidirectional, "bdpt"),
            (Reuse::Unified, "unified"),
        ] {
            r.set_reuse(mode);
            s.samples = 1;
            render(r, &s, &shapes, [320, 192])?;
            let mut elapsed = [0.; 3];
            let mut preview = Vec::new();
            for time in &mut elapsed {
                s.samples = 8;
                let t = std::time::Instant::now();
                preview = render(r, &s, &shapes, [320, 192])?;
                *time = t.elapsed().as_secs_f64() * 1e3;
                std::fs::rename(r.export()?, dir.join(format!("{label}-{name}-8.png")))?;
                s.samples = 1;
                render(r, &s, &shapes, [320, 192])?;
            }
            elapsed.sort_by(f64::total_cmp);
            s.samples = 128;
            let pixels = render(r, &s, &shapes, [320, 192])?;
            std::fs::rename(r.export()?, dir.join(format!("{label}-{name}-128.png")))?;
            let mean = pixels.iter().map(|p| f64::from(p[1])).sum::<f64>() / pixels.len() as f64;
            if mode == Reuse::Off {
                baseline_mean = mean;
                reference = pixels.clone();
            }
            if mode == Reuse::Bidirectional && name != "bounce" {
                caustic_reference = Some(pixels.clone());
            }
            let mse = preview
                .iter()
                .zip(caustic_reference.as_ref().unwrap_or(&reference))
                .map(|(a, b)| f64::from(a[1] - b[1]).powi(2))
                .sum::<f64>()
                / preview.len() as f64;
            println!(
                "{label} {name} green={mean:.6} 8-pass RMSE={:.6} ms={elapsed:.2?}",
                mse.sqrt()
            );
            if mean <= 0. || (mode == Reuse::Path && (mean / baseline_mean - 1.).abs() > 0.015) {
                return Err("Path replay changed mean energy".into());
            }
            if mode.is_bidirectional()
                && name == "cylinder"
                && pixels
                    .iter()
                    .zip(&reference)
                    .filter(|(p, b)| p[2] > b[2] + 0.25)
                    .count()
                    < 100
            {
                return Err("Missing cylinder caustic on the wall".into());
            }
            if name == "bounce" && mode == Reuse::Path {
                let mut moved = s.clone();
                moved.samples = 3;
                render(r, &moved, &shapes, [96, 64])?;
                moved.lighting.lamps[0].position.x += 1.5;
                let edited = render(r, &moved, &shapes, [96, 64])?;
                r.set_reuse(Reuse::Off);
                r.set_reuse(mode);
                let fresh = render(r, &moved, &shapes, [96, 64])?;
                if edited != fresh {
                    return Err("Stale lamp history".into());
                }
                moved.camera = moved.camera.relative_to(vec3(0.2, 0., 0.), 1.);
                let edited = render(r, &moved, &shapes, [96, 64])?;
                r.set_reuse(Reuse::Off);
                r.set_reuse(mode);
                if edited != render(r, &moved, &shapes, [96, 64])? {
                    return Err("Stale camera history".into());
                }
                println!("Lamp and camera edits matched fresh accumulation");
            }
        }
    }
    for mode in [Reuse::Bidirectional, Reuse::Unified] {
        r.set_reuse(mode);
        check_connections(r)?;
    }
    check_pose_reuse(r, &dir)
}

fn check_pose_reuse(r: &mut Renderer, dir: &std::path::Path) -> Result<()> {
    use crate::renderer::Reuse;
    let mut s = Scene {
        figures: vec![crate::scene::Mannequin::new("BodyKun")],
        depth: 0,
        samples: 32,
        caustic_size: 2,
        ..Default::default()
    };
    s.camera = s.camera.relative_to(vec3(0., 0.1, 1.), 1.);
    s.lighting.lamps.clear();
    s.lighting.sky.intensity = 0.13;
    s.lighting.sun.intensity = 4.;
    s.lighting.azimuth = -45.;
    s.lighting.elevation = 0.;
    s.lighting.softness = 1.;
    s.figures[0].pose_mut().material = Material {
        roughness: 0.5,
        specular: 0.,
        ..Material::new([0.65; 3])
    };
    let mut glass = Shape::new(Kind::Cylinder, 0);
    glass.center = vec3(-0.33, 1.05, 0.42);
    glass.size = vec3(0.52, 2.1, 0.52);
    glass.material = Material {
        roughness: 0.,
        ior: 1.3,
        translucency: 1.,
        tint_strength: 3.,
        ..Material::new([0.08, 0.76, 1.])
    };
    let shapes = [glass];
    for (mode, label) in [(Reuse::Off, "base"), (Reuse::Bidirectional, "bdpt")] {
        r.set_reuse(mode);
        render(r, &s, &shapes, [352, 320])?;
        std::fs::rename(r.export()?, dir.join(format!("{label}-figure.png")))?;
    }
    s.caustic_size = 0;
    s.samples = 3;
    render(r, &s, &shapes, [96, 96])?;
    s.figures[0].pose_mut().angles[3].z = 45.;
    let edited = render(r, &s, &shapes, [96, 96])?;
    r.set_reuse(Reuse::Off);
    r.set_reuse(Reuse::Bidirectional);
    let fresh = render(r, &s, &shapes, [96, 96])?;
    let error = edited
        .iter()
        .zip(&fresh)
        .map(|(a, b)| (a[1] - b[1]).abs())
        .sum::<f32>()
        / edited.len() as f32;
    println!("Fresh pose vs edited mean absolute green difference {error}");
    if error > 1e-5 {
        return Err("Stale pose history".into());
    }
    Ok(())
}

fn check_connections(r: &mut Renderer) -> Result<()> {
    let mut s = Scene {
        depth: 0,
        is_figure_visible: false,
        samples: 128,
        caustic_size: 2,
        ..Default::default()
    };
    // Exercise room bounds alongside the grid, projection and vertex connection uniforms.
    s.room.outline = vec![
        glam::vec2(-4., -4.),
        glam::vec2(4., -4.),
        glam::vec2(4., 4.),
        glam::vec2(-4., 4.),
    ];
    s.camera = s.camera.relative_to(vec3(0., 0.69, 2.5), 1.);
    s.floor = Material {
        specular: 0.,
        roughness: 0.,
        ..Material::new([0.65; 3])
    };
    s.lighting.sky.is_enabled = false;
    s.lighting.lamps.clear();
    s.lighting.elevation = 45.;
    s.lighting.azimuth = -65.;
    s.lighting.softness = 0.53;
    s.lighting.sun.intensity = 3.;
    let mut lens = Shape::new(Kind::Sphere, 0);
    lens.size = Vec3::splat(0.54);
    lens.center = s.lighting.sun_direction() * 0.6;
    let cases = [
        [0., 1., 0., -6.],
        [0.6, 0.8, 0., -6.],
        [-0.8, 0.6, 0., -6.],
        [1., 0., 0., -6.],
    ];
    let probes = r.probe(&cases, 64)?;
    let mut valid = true;
    for (i, expected) in [0.8, 1., 0., 0.].into_iter().enumerate() {
        let actual = probes[cases.len() + 64 * i][0];
        println!("Projected diffuse expected={expected} measured={actual}");
        valid &= (actual - expected).abs() < 1e-5;
    }
    let mut sheet = Shape::new(Kind::Plane, 1);
    sheet.center = s.lighting.sun_direction() * 1.5;
    sheet.rotation.x = -90.;
    sheet.size = vec3(4., 4., 0.);
    sheet.material = Material {
        translucency: 1.,
        ior: 1.,
        roughness: 0.,
        ..Material::new([1.; 3])
    };
    for roughness in [0., 0.42] {
        lens.material = Material {
            roughness,
            translucency: 1.,
            ior: 1.5,
            ..Material::new([1.; 3])
        };
        let mut energy = [0.; 3];
        let objects = [lens.clone(), sheet.clone()];
        let passes = if roughness > 0. { 2048 } else { 128 };
        for (i, (grid, count, samples)) in [(2, 1, 128), (0, 1, passes), (0, 2, 128)]
            .into_iter()
            .enumerate()
        {
            s.samples = samples;
            s.caustic_size = grid;
            let frame = render(r, &s, &objects[..count], [128, 96])?;
            for y in 73..77 {
                for x in 57..71 {
                    energy[i] += f64::from(frame[y * 128 + x][1]);
                }
            }
        }
        for (label, value) in [("lens", energy[1]), ("sheet + lens", energy[2])] {
            let ratio = value / energy[0];
            println!("Floor roughness {roughness} {label} / photon reference = {ratio}");
            if !ratio.is_finite() || (ratio - 1.).abs() > 0.05 {
                valid = false;
            }
        }
    }
    s.room.has_ceiling = true;
    s.room.wall_height = 1.2;
    s.samples = 8;
    let covered = render(r, &s, std::slice::from_ref(&lens), [128, 96])?;
    if covered[75 * 128 + 64][1] > 1e-5 {
        return Err("Room ceiling leaked sunlight".into());
    }
    s.room.is_outside = true;
    let open = render(r, &s, std::slice::from_ref(&lens), [128, 96])?;
    if open[75 * 128 + 64][1] <= 1e-5 {
        return Err("Outside view retained room ceiling".into());
    }
    println!("Room outline, ceiling and outside lighting verified");
    if !valid {
        return Err("Bidirectional energy disagreement".into());
    }
    Ok(())
}

#[cfg(feature = "native")]
pub(crate) mod routing;

pub(crate) fn comparison_scene(name: &str) -> Scene {
    let mut scene = Scene {
        samples: 32,
        figures: vec![crate::scene::Mannequin::new("BodyChan")],
        caustic_size: 0,
        is_optical: name != "studio",
        ..Default::default()
    };
    if name == "area" {
        scene.lighting.sky.is_enabled = false;
        scene.lighting.sun.is_enabled = false;
        scene.lighting.lamps = vec![Lamp::area()];
        let lamp = &mut scene.lighting.lamps[0];
        lamp.source.intensity = 24.;
        lamp.position = vec3(-1.4, 2.6, 2.1);
        lamp.target = vec3(0., 0.6, 1.);
    }
    scene
}

fn comparison_reference(
    r: &mut Renderer,
    scene: &mut Scene,
    shapes: &[Shape],
    size: [u32; 2],
) -> Result<Vec<[f32; 4]>> {
    r.set_reuse(crate::renderer::Reuse::Off);
    let prefix = render(r, scene, shapes, size)?;
    scene.samples = 160;
    let mut reference = render(r, scene, shapes, size)?;
    for (p, q) in reference.iter_mut().zip(prefix) {
        for k in 0..3 {
            p[k] = (p[k] * 160. - q[k] * 32.) / 128.;
        }
    }
    Ok(reference)
}

fn energy(p: &[[f32; 4]]) -> f64 {
    p.iter().map(|v| f64::from(v[0] + v[1] + v[2])).sum::<f64>()
}
fn rgb_error(pixels: &[[f32; 4]], reference: &[[f32; 4]]) -> f64 {
    (pixels
        .iter()
        .zip(reference)
        .map(|(p, q)| (0..3).map(|k| f64::from(p[k] - q[k]).powi(2)).sum::<f64>())
        .sum::<f64>()
        / (3 * pixels.len()) as f64)
        .sqrt()
}

pub fn enhanced(r: &mut Renderer, is_denoising: bool) -> Result<()> {
    if is_denoising && !crate::optix::available(r) {
        return Err("Requires an NVIDIA GPU and the Windows OptiX build".into());
    }
    use crate::renderer::Reuse;
    use std::time::Instant;
    let size = [640, 360];
    println!(
        "{} hardware={} 640x360, reference passes 33-160, median of three batches, one quality sequence",
        r.gpu.adapter.get_info().name,
        r.is_hardware_enabled()
    );
    for name in ["studio", "area", "stress"] {
        let is_stress = name == "stress";
        let shapes = &crate::shapes::STUDY;
        let mut scene = comparison_scene(name);
        let reference = comparison_reference(r, &mut scene, shapes, size)?;
        for (mode, label, samples) in [
            (Reuse::Off, "Standard", 8),
            (Reuse::Off, "Standard", 24),
            (Reuse::Path, "PT", 8),
            (Reuse::Bidirectional, "BDPT", 8),
            (Reuse::Unified, "Unified", 8),
            (Reuse::Selective, "Selective", 8),
            (Reuse::Unified, "Unified", if is_stress { 16 } else { 24 }),
            (Reuse::Enhanced, "Enhanced", 8),
            (Reuse::Enhanced, "Enhanced", 16),
        ] {
            if is_stress && samples != 8 && mode != Reuse::Unified {
                continue;
            }
            r.set_reuse(mode);
            scene.samples = 1;
            render(r, &scene, shapes, size)?;
            let mut times = [0.; 3];
            let mut pixels = Vec::new();
            for t in &mut times {
                r.samples = 0;
                scene.samples = samples;
                let start = Instant::now();
                for _ in 0..samples {
                    r.render_export_sample(&scene, shapes, size);
                }
                *t = start.elapsed().as_secs_f64() * 1000.;
                pixels = r.read_linear()?;
                if pixels
                    .iter()
                    .any(|p| p[3] != samples as f32 || !p.iter().all(|x| x.is_finite()))
                {
                    return Err("Incomplete or nonfinite sample".into());
                }
            }
            times.sort_by(f64::total_cmp);
            let rmse = rgb_error(&pixels, &reference);
            let unit = if mode == Reuse::Selective {
                " passes"
            } else {
                "spp"
            };
            let drift = energy(&pixels) / energy(&reference) - 1.;
            println!(
                "{name} {label} {samples}{unit} ms={times:.2?} RMSE={rmse:.6} energy={:.3}%",
                drift * 100.
            );
            if is_denoising {
                let (_, snapshot, _) = r.render_snapshot(&scene, shapes, size, false, None);
                let mut filter_times = [0.; 3];
                let mut filtered_error = 0.;
                for time in &mut filter_times {
                    let start = Instant::now();
                    let output = crate::optix::filter(r, &snapshot, size)?;
                    let bytes = r.map_pixels(&output)?;
                    *time = start.elapsed().as_secs_f64() * 1000.;
                    let result: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
                    if result.len() != pixels.len() || result == pixels {
                        return Err("Invalid OptiX output".into());
                    }
                    filtered_error = rgb_error(result, &reference);
                }
                if r.read_linear()? != pixels {
                    return Err("OptiX modified accumulation".into());
                }
                filter_times.sort_by(f64::total_cmp);
                println!(
                    "{name} {label} {samples}{unit} OptiX ms={filter_times:.2?} RMSE={filtered_error:.6}"
                );
            }
            if drift.abs() > 0.015 && !is_stress {
                return Err("Energy drift over 1.5%".into());
            }
        }
        #[cfg(feature = "native")]
        if !is_denoising {
            routing::guided_baselines(r, &mut scene, name, &reference)?;
        }
        if name == "studio" {
            scene.samples = 4;
            for (mode, label) in [
                (Reuse::Enhanced, "Enhanced"),
                (Reuse::Selective, "Selective"),
            ] {
                r.set_reuse(mode);
                check_reuse_edits(r, scene.clone(), label)?;
            }
        }
    }
    Ok(())
}

fn check_reuse_edits(r: &mut Renderer, mut scene: Scene, label: &str) -> Result<()> {
    let size = [97, 65];
    let mut shapes = crate::shapes::STUDY.to_vec();
    render(r, &scene, &shapes, size)?;
    for edit in [
        "narrow",
        "wide",
        "orthographic",
        "camera",
        "geometry",
        "material",
        "picture",
        "remove picture",
    ] {
        match edit {
            "narrow" | "wide" | "orthographic" => {
                let mut camera = serde_json::to_value(scene.camera)?;
                camera["fov"] = if edit == "narrow" {
                    15.0.into()
                } else {
                    100.0.into()
                };
                camera["is_ortho"] = (edit == "orthographic").into();
                scene.camera = serde_json::from_value(camera)?;
            }
            "camera" => scene.camera = scene.camera.relative_to(vec3(0.2, 0., 0.), 1.),
            "geometry" => shapes[0].center.x += 0.5,
            "material" => shapes[0].material.color = [0.05, 0.7, 0.8],
            "picture" => {
                let mut plane = Shape::new(Kind::Plane, 0);
                plane.center = vec3(0., 1., 1.);
                let dir = tempfile::tempdir()?;
                let file = dir.path().join("alpha.png");
                image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 128])).save(&file)?;
                plane.image = Some(Picture::import(&file, false)?);
                shapes.push(plane);
            }
            "remove picture" => {
                shapes.pop();
            }
            _ => unreachable!(),
        }
        let edited = render(r, &scene, &shapes, size)?;
        // A size change forces new reservoir textures even if the scene keys match.
        render(r, &scene, &shapes, [32, 24])?;
        if edited != render(r, &scene, &shapes, size)? {
            return Err(format!("Stale {label} history after {edit} edit").into());
        }
        println!("{label} {edit} edit matched fresh history");
    }
    Ok(())
}
