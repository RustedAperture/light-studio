use super::*;
use crate::{camera::Lens, scene::METRES_PER_UNIT};

pub fn run(r: &mut Renderer) -> Result<()> {
    r.enable_linear_check();
    check_backdrop_metering(r)?;
    let mut s = Scene {
        samples: 4,
        depth: 0,
        is_figure_visible: false,
        ..Default::default()
    };
    s.lighting.lamps.clear();
    s.lighting.sun.is_enabled = false;
    s.lighting.sky.is_enabled = false;
    s.camera.lens = Some(Lens::default());
    let mut plane = Shape::new(Kind::Plane, 0);
    plane.center = s.camera.position - Vec3::Z;
    plane.size = vec3(10., 10., 0.);
    plane.material = Material::new([0.; 3]);
    plane.material.luminance = 0.125;
    let shapes = std::slice::from_ref(&plane);
    for aperture in [2., 4., 8.] {
        s.camera.lens.as_mut().unwrap().aperture = aperture;
        s.display.is_auto = true;
        let raw = render(r, &s, shapes, [24, 16])?;
        for (auto, ev, iso, seconds) in [
            (true, -1., 100., 19.2),
            (true, 0., 100., 19.2),
            (true, 1. / 3., 100., 19.2),
            (true, 1., 100., 19.2),
            (false, 0., 100., 19.2),
            (false, 0., 100., 1. / 125.),
            (false, 0., 100., 1. / 250.),
            (false, 0., 200., 19.2),
            (false, 0., 400., 19.2),
        ] {
            s.display.is_auto = auto;
            *s.display.compensation() = ev;
            s.display.iso = iso;
            s.display.shutter_seconds = seconds;
            r.render(&s, shapes, [24, 16], false);
            if r.samples != s.samples || raw != r.read_linear()? {
                return Err("Display edit invalidated history".into());
            }
            let expected = if auto {
                0.18 * ev.exp2()
            } else {
                0.125 * (iso / 100.) * seconds / (1.2 * aperture * aperture)
            };
            for export in [false, true] {
                let value = r.check_pixel(&s, export)?;
                if !value.is_finite() || (value / expected - 1.).abs() > 0.01 {
                    return Err(format!("f/{aperture} {ev} EV ISO {iso} {seconds}s export={export}: {value} expected {expected}").into());
                }
            }
        }
    }
    println!(
        "Auto exposure and manual shutter gains within 1% on viewport and export, unchanged HDR"
    );
    s.display.is_auto = true;
    s.display.auto_stops = 0.;
    s.lighting.is_backdrop_hidden = true;
    s.camera.position.y = 10.;
    plane.material.luminance = 1.;
    for (focal, width) in [(24., 36.), (50., 36.), (85., 24.), (200., 36.)] {
        let lens = Lens {
            focal_mm: focal,
            focus_m: 2.,
            sensor: glam::vec2(width, width / 1.5),
            ..Default::default()
        };
        s.camera.lens = Some(lens);
        s.samples = 64;
        let scale = 192. * focal / (width * 2.);
        plane.center = s.camera.position + vec3(21. / scale, 13. / scale, -2.) / METRES_PER_UNIT;
        plane.size = vec3(4., 4., 0.) / (scale * METRES_PER_UNIT);
        let (center, _) = moments(
            &render(r, &s, std::slice::from_ref(&plane), [192, 128])?,
            192,
        )?;
        if (center - glam::vec2(117., 51.)).abs().max_element() > 1. {
            return Err(format!("Framing {focal} mm {center}").into());
        }
    }
    println!("Framing within one pixel at 24, 50, 85 and 200 mm");
    for (focal, width) in [(50., 36.), (85., 24.)] {
        for depth in [1., 2., 4.] {
            // A grid-aligned square has zero edge coverage variance. Choose phase p
            // with p(1-p)=1/6 to match the mean variance over subpixel offsets.
            let phase = (1. - 1. / 3_f32.sqrt()) * 0.5;
            let shift = phase * depth * width / (240. * focal);
            plane.center = s.camera.position + vec3(shift, shift, -depth) / METRES_PER_UNIT;
            plane.size = vec3(4., 4., 0.) * (depth * width / (240. * focal * METRES_PER_UNIT));
            s.camera.lens = Some(Lens {
                focal_mm: focal,
                focus_m: 2.,
                sensor: glam::vec2(width, width / 1.5),
                is_enabled: false,
                ..Default::default()
            });
            s.samples = 64;
            let (_, sharp) = moments(
                &render(r, &s, std::slice::from_ref(&plane), [240, 160])?,
                240,
            )?;
            for aperture in [4., 8.] {
                let lens = s.camera.lens.as_mut().unwrap();
                lens.is_enabled = true;
                lens.aperture = aperture;
                let expected =
                    focal * focal / aperture * (1. / depth - 0.5).abs() / 1000. * 240. / width;
                for spp in [128, 256] {
                    s.samples = spp;
                    let (_, variance) = moments(
                        &render(r, &s, std::slice::from_ref(&plane), [240, 160])?,
                        240,
                    )?;
                    let diameter = (variance - sharp).max(glam::Vec2::ZERO).map(f32::sqrt) * 4.;
                    if (diameter - glam::Vec2::splat(expected)).abs().max_element()
                        > 1_f32.max(expected * 0.05)
                    {
                        return Err(format!("Blur {focal} mm f/{aperture} at {depth} m, {spp} spp: {diameter} expected {expected}").into());
                    }
                    if spp == 256 {
                        println!(
                            "{focal} mm f/{aperture}, {depth} m: {diameter:.2} px expected {expected:.2}"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

fn moments(pixels: &[[f32; 4]], width: usize) -> Result<(glam::Vec2, glam::Vec2)> {
    let mut sum = 0.;
    let mut mean = glam::DVec2::ZERO;
    let mut second = mean;
    for (i, p) in pixels.iter().enumerate() {
        let xy = glam::dvec2((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
        let weight = f64::from(p[0]);
        sum += weight;
        mean += xy * weight;
        second += xy * xy * weight;
    }
    if sum <= 0. {
        return Err("Missing calibration target".into());
    }
    mean /= sum;
    Ok((mean.as_vec2(), (second / sum - mean * mean).as_vec2()))
}

fn check_backdrop_metering(r: &mut Renderer) -> Result<()> {
    let mut s = Scene::new_studio();
    s.camera.position.y = 10.;
    s.samples = 8;
    s.depth = 0;
    s.lighting.lamps.clear();
    let mut card = Shape::new(Kind::Plane, 0);
    card.center = s.camera.position + vec3(-0.35, 0.25, -1.);
    card.size = vec3(0.5, 0.5, 0.);
    card.material = Material {
        roughness: 0.,
        specular: 0.,
        ..Material::new([0.18; 3])
    };
    let size = [48, 32];
    let raw = render(r, &s, &[], size)?;
    let sky = r.check_pixel(&s, false)?;
    if raw[0][0] < 100. || !(0.01..3.).contains(&sky) {
        return Err(format!("Desert backdrop raw {:?}, metered {sky}", raw[0]).into());
    }
    let mut reference = None;
    for hidden in [false, true] {
        s.lighting.is_backdrop_hidden = hidden;
        let pixels = render(r, &s, std::slice::from_ref(&card), size)?;
        for export in [false, true] {
            let value = r.check_pixel(&s, export)?;
            let visible = *reference.get_or_insert(value);
            if !(0.12..0.25).contains(&value) || (value / visible).log2().abs() > 0.1 {
                return Err(
                    format!("Card exposure {value}, hidden={hidden} export={export}").into(),
                );
            }
            println!(
                "Desert hidden={hidden} export={export} card={value} raw={:?}",
                pixels[0]
            );
        }
    }
    Ok(())
}
