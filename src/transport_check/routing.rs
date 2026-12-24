use super::*;
use crate::renderer::{Base, Reuse, reconstruction};
use std::time::Instant;

fn report(
    name: &str,
    label: &str,
    passes: u32,
    ms: f64,
    extra: f64,
    pixels: &[[f32; 4]],
    reference: &[[f32; 4]],
    reused: Option<usize>,
) -> Result<()> {
    if pixels.len() != reference.len() || pixels.iter().flatten().any(|x| !x.is_finite()) {
        return Err("Invalid reconstruction".into());
    }
    let throughput = if let Some(reused) = reused {
        let accumulated = pixels.iter().map(|p| p[3] as usize).sum::<usize>();
        let fresh = accumulated
            .checked_sub(reused)
            .ok_or("Invalid reuse count")?;
        let fps = 1000. / (ms + extra);
        format!(
            " fps={fps:.2} accumulated={accumulated} fresh={fresh} samples/s={:.0} fresh/s={:.0}",
            accumulated as f64 * fps,
            fresh as f64 * fps
        )
    } else {
        String::new()
    };
    let drift = energy(pixels) / energy(reference) - 1.;
    let error = rgb_error(pixels, reference);
    println!(
        "{name} {label} {passes} ms={:.3} filter={extra:.3} RMSE={error:.6} energy={:.3}%{throughput}",
        ms + extra,
        drift * 100.
    );
    Ok(())
}

const SIZE: [u32; 2] = [640, 360];

const ADAPTIVE: Reuse = Reuse::Configured {
    base: Base::Standard,
    is_sparse: true,
    is_guided: false,
};
const FILTER: Reuse = Reuse::Configured {
    base: Base::Standard,
    is_sparse: false,
    is_guided: true,
};

pub fn matrix(r: &mut Renderer) -> Result<()> {
    if !r.is_hardware_enabled() {
        return Err("Matrix comparison requires --ray-query".into());
    }
    println!(
        "{} 640x360, reference passes 33-160",
        r.gpu.adapter.get_info().name
    );
    let mut scenes = Vec::new();
    for name in ["area", "studio", "stress"] {
        let mut scene = comparison_scene(name);
        let reference = comparison_reference(r, &mut scene, &crate::shapes::STUDY, SIZE)?;
        scenes.push((name, scene, reference));
    }
    // Switching from hybrid back to ray queries slowed subsequent control passes on RADV.
    // Finish all hardware-only cases before switching traversal, keeping the published IDs.
    for is_split in [false, true] {
        r.set_reuse(Reuse::Off);
        r.set_hybrid_check(is_split);
        for (name, scene, reference) in &mut scenes {
            for id in if is_split { 1..=16 } else { 17..=32 } {
                let base =
                    [Base::Standard, Base::Unified, Base::Selective, Base::Router][(id - 1) % 4];
                let is_sparse = (id - 1) & 4 != 0;
                let is_guided = (id - 1) & 8 != 0;
                let mode = match (is_sparse || is_guided, base) {
                    (true, _) => Reuse::Configured {
                        base,
                        is_sparse,
                        is_guided,
                    },
                    (_, Base::Standard) => Reuse::Off,
                    (_, Base::Unified) => Reuse::Unified,
                    (_, Base::Selective) => Reuse::Selective,
                    (_, Base::Router) => Reuse::PerPixel,
                    _ => unreachable!(),
                };
                let label = format!("T{id:02}");
                measure(
                    r,
                    scene,
                    name,
                    mode,
                    &label,
                    if is_sparse { 14 } else { 8 },
                    reference,
                    true,
                )?;
            }
        }
    }
    Ok(())
}

pub fn run(r: &mut Renderer) -> Result<()> {
    r.set_hybrid_check(false);
    let size = SIZE;
    let shapes = &crate::shapes::STUDY;
    let is_hardware = r.is_hardware_enabled();
    println!(
        "{} hardware={is_hardware} 640x360, reference passes 33-160",
        r.gpu.adapter.get_info().name
    );
    for name in ["studio", "area", "stress"] {
        let mut scene = comparison_scene(name);
        let reference = comparison_reference(r, &mut scene, shapes, size)?;
        let mut ungrouped = Vec::new();
        if is_hardware {
            for (mode, label) in [
                (Reuse::Off, "Standard"),
                (Reuse::Selective, "Selective"),
                (Reuse::PerPixel, "Five"),
            ] {
                measure(r, &mut scene, name, mode, label, 8, &reference, false)?;
            }
            r.set_hybrid_check(true);
        }
        for (mode, label, passes) in [
            (Reuse::Off, "Split", 5),
            (Reuse::Off, "Split", 8),
            (Reuse::Off, "Split", 12),
            (Reuse::Off, "Split", 16),
            (Reuse::Off, "Split", 24),
            (Reuse::Selective, "Reuse", 8),
            (Reuse::Grouped, "Grouped", 8),
            (Reuse::PerPixel, "Router", 8),
            (Reuse::Combined, "Combined", 8),
            (ADAPTIVE, "Adaptive", 8),
            (ADAPTIVE, "Adaptive", 14),
            (FILTER, "Guided", 1),
            (FILTER, "Guided", 4),
            (FILTER, "Guided", 8),
            (FILTER, "Guided", 12),
        ] {
            let pixels = measure(r, &mut scene, name, mode, label, passes, &reference, false)?;
            // Projected photon lists can sum in a different order in the optical cases.
            if name == "studio" {
                match mode {
                    Reuse::Selective | Reuse::PerPixel => ungrouped = pixels,
                    Reuse::Grouped | Reuse::Combined if pixels != ungrouped => {
                        return Err(format!("{label} changed pixel results").into());
                    }
                    _ => {}
                }
            }
        }
        if name == "studio" {
            scene.samples = 2;
            for mode in [Reuse::Grouped, Reuse::Combined] {
                r.set_reuse(mode);
                check_reuse_edits(r, scene.clone(), "Grouped routing")?;
            }
        }
        r.set_hybrid_check(false);
    }
    Ok(())
}

fn measure(
    r: &mut Renderer,
    scene: &mut Scene,
    name: &str,
    mode: Reuse,
    label: &str,
    passes: u32,
    reference: &[[f32; 4]],
    is_matrix: bool,
) -> Result<Vec<[f32; 4]>> {
    let size = SIZE;
    let shapes = &crate::shapes::STUDY;
    r.set_reuse(mode);
    scene.samples = 1;
    render(r, scene, shapes, size)?;
    let mut times = [0.; 3];
    scene.samples = passes;
    let mut pixels = Vec::new();
    for time in &mut times {
        r.samples = 0;
        let start = Instant::now();
        for _ in 0..passes {
            r.render_export_sample(scene, shapes, size);
        }
        *time = start.elapsed().as_secs_f64() * 1000.;
        pixels = r.read_linear()?;
        let minimum = if mode.is_sparse() {
            2
        } else if mode.is_routed() {
            passes - 3
        } else {
            passes
        };
        if pixels
            .iter()
            .any(|p| !(minimum as f32..=passes as f32).contains(&p[3]))
        {
            return Err(format!("Incomplete {label}").into());
        }
        let actual = pixels.iter().map(|p| p[3] as usize).sum::<usize>();
        let budget = pixels.len()
            * if mode.is_sparse() {
                passes as usize / 2 + 1
            } else {
                passes as usize
            };
        if actual > budget || (!mode.is_routed() && actual != budget) {
            return Err("Wrong sample budget".into());
        }
    }
    times.sort_by(f64::total_cmp);
    let mut reused = 0;
    if is_matrix && mode.is_selective() {
        // Count reused estimates on a separate replay so GPU readbacks never enter the timings.
        r.samples = 0;
        for pass in 1..=passes {
            r.render_export_sample(scene, shapes, size);
            if pass <= 8 && pass % 2 == 0 {
                reused += r.routes()?.into_iter().filter(|&v| v == 1).count();
            }
        }
        let replay = r.read_linear()?;
        if replay.iter().zip(&pixels).any(|(a, b)| a[3] != b[3]) {
            return Err("Replay changed sample counts".into());
        }
        pixels = replay;
    }
    let reused = is_matrix.then_some(reused);
    if !mode.is_guided() || !is_matrix {
        report(
            name, label, passes, times[1], 0., &pixels, reference, reused,
        )?;
    }
    if mode.is_routed() && !mode.is_sparse() {
        let mut counts = [0usize; 5];
        let routes = r.routes()?;
        for route in routes {
            *counts.get_mut(route as usize).ok_or("Invalid route")? += 1;
        }
        if counts.iter().sum::<usize>() != pixels.len() || (name == "area" && counts.contains(&0)) {
            return Err("Incomplete routing coverage".into());
        }
        println!("{name} {label} routes={counts:?}");
    }
    if mode.is_guided() {
        for (is_glossy, method) in [(false, "Variance"), (true, "Glossy")] {
            if !is_glossy && is_matrix {
                continue;
            }
            let (filtered, extra) = reconstruction::filter(r, is_glossy)?;
            if filtered == pixels || filtered.iter().zip(&pixels).any(|(p, q)| p[3] != q[3]) {
                return Err("Invalid filter output".into());
            }
            report(
                name,
                if is_matrix { label } else { method },
                passes,
                times[1],
                extra,
                &filtered,
                reference,
                reused,
            )?;
        }
        if pixels != r.read_linear()? {
            return Err("Filter modified history".into());
        }
    }
    Ok(pixels)
}

pub(super) fn guided_baselines(
    r: &mut Renderer,
    scene: &mut Scene,
    name: &str,
    reference: &[[f32; 4]],
) -> Result<()> {
    let shapes = &crate::shapes::STUDY;
    for (mode, label) in [
        (Reuse::Off, "Standard"),
        (Reuse::Path, "PT"),
        (Reuse::Bidirectional, "BDPT"),
        (Reuse::Unified, "Unified"),
        (Reuse::Enhanced, "Enhanced"),
    ] {
        r.set_reuse(mode.guided());
        scene.samples = 1;
        let mut moving = scene.clone();
        moving.camera.yaw += 0.05;
        r.render(&moving, shapes, SIZE, true);
        let preview = reconstruction::read_filtered(r)?;
        if preview.len() != reference.len() / 4
            || preview
                .iter()
                .any(|p| p[3] != 1. || p.iter().any(|x| !x.is_finite()))
        {
            return Err("Invalid guided motion preview".into());
        }
        r.render(scene, shapes, SIZE, false);
        r.wait_for_scene();
        if name == "studio" {
            let preview = r.read_display(scene, false)?;
            let raw = r.read_display(scene, true)?;
            if raw == preview || r.read_display(scene, false)? != preview {
                return Err("Guided export changed the preview or saved filtered pixels".into());
            }
            r.set_reuse(mode);
            r.render(scene, shapes, SIZE, false);
            if raw != r.read_display(scene, true)? {
                return Err("Guided export differs from unfiltered transport".into());
            }
            r.set_reuse(mode.guided());
            r.render(scene, shapes, SIZE, false);
            r.wait_for_scene();
        }
        for passes in [4, 8, 12, 16] {
            if passes != 8 && !matches!(mode, Reuse::Off | Reuse::Enhanced) {
                continue;
            }
            scene.samples = passes;
            let mut times = [0.; 5];
            for time in &mut times {
                r.samples = 0;
                let start = Instant::now();
                for _ in 0..passes {
                    r.render(scene, shapes, SIZE, false);
                }
                r.wait_for_scene();
                *time = start.elapsed().as_secs_f64() * 1000.;
            }
            times.sort_by(f64::total_cmp);
            let pixels = reconstruction::read_filtered(r)?;
            let raw = r.read_linear()?;
            if pixels == raw || pixels.iter().any(|p| p[3] != passes as f32) {
                return Err("Invalid guided viewport samples".into());
            }
            if pixels.iter().flatten().any(|x| !x.is_finite()) || pixels.len() != reference.len() {
                return Err("Invalid guided pixels".into());
            }
            let ms = times[2];
            let error = rgb_error(&pixels, reference);
            let fps = 1000. / ms;
            println!(
                "{name} Guided{label} {passes} ms={ms:.3} RMSE={error:.6} fps={fps:.2} samples/s={:.0}",
                fps * f64::from(passes) * pixels.len() as f64
            );
        }
    }
    Ok(())
}
