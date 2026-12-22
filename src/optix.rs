use crate::renderer::Renderer;
use eframe::wgpu::{
    Buffer, BufferUsages,
    util::{BufferInitDescriptor, DeviceExt},
};

pub fn available(renderer: &Renderer) -> bool {
    cfg!(all(windows, feature = "optix")) && renderer.gpu.adapter.get_info().vendor == 0x10de
}

pub fn filter(renderer: &Renderer, input: &Buffer, size: [u32; 2]) -> Result<Buffer, String> {
    let bytes = renderer.map_pixels(input).map_err(|e| e.to_string())?;
    let mut pixels: Vec<[f32; 4]> = bytemuck::cast_slice(&bytes).to_vec();
    drop(bytes);
    denoise(&mut pixels, size)?;
    Ok(renderer
        .gpu
        .device
        .create_buffer_init(&BufferInitDescriptor {
            label: Some("OptiX viewport"),
            contents: bytemuck::cast_slice(&pixels),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        }))
}

#[cfg(all(windows, feature = "optix"))]
fn denoise(pixels: &mut [[f32; 4]], [width, height]: [u32; 2]) -> Result<(), String> {
    unsafe extern "C" {
        fn denoise_hdr(pixels: *mut f32, width: u32, height: u32) -> i32;
    }
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || pixels.len() != width as usize * height as usize
    {
        return Err("Invalid OptiX image dimensions".into());
    }
    // The worker owns the packed float4 slice exclusively until synchronous copy-back.
    let code = unsafe { denoise_hdr(pixels.as_mut_ptr().cast(), width, height) };
    if code != 0 {
        return Err(format!("OptiX unavailable (driver error {code})"));
    }
    if pixels.iter().any(|p| p[..3].iter().any(|x| !x.is_finite())) {
        return Err("Invalid OptiX colour".into());
    }
    Ok(())
}

#[cfg(not(all(windows, feature = "optix")))]
fn denoise(_: &mut [[f32; 4]], _: [u32; 2]) -> Result<(), String> {
    Err("OptiX requires the Windows OptiX build".into())
}

pub fn check(r: &mut Renderer) -> Result<(), Box<dyn std::error::Error>> {
    if !available(r) {
        return Err("Requires an NVIDIA GPU and the Windows OptiX build".into());
    }
    let size = [640, 360];
    let scene = crate::scene::Scene {
        samples: 64,
        is_figure_visible: false,
        ..Default::default()
    };
    let shapes = &crate::shapes::STUDY;
    for _ in 0..7 {
        r.render(&scene, shapes, size, false);
    }
    let (_, snapshot) = r.render_snapshot(&scene, shapes, size, false, None);
    let original = r.read_linear()?;
    let start = std::time::Instant::now();
    let filtered = filter(r, &snapshot, size)?;
    let bytes = r.map_pixels(&filtered)?;
    let elapsed = start.elapsed();
    let result: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
    if r.read_linear()? != original || original == result {
        return Err("Unexpected OptiX input or output".into());
    }
    while r.samples < scene.samples {
        r.render(&scene, shapes, size, false);
    }
    let reference = r.read_linear()?;
    let rmse = |pixels: &[[f32; 4]]| {
        (pixels
            .iter()
            .zip(&reference)
            .map(|(a, b)| (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum::<f64>())
            .sum::<f64>()
            / (3 * reference.len()) as f64)
            .sqrt()
    };
    println!(
        "{} 640x360 8 vs 64 samples, linear RGB RMSE raw {:.6}, OptiX {:.6}, filter including transfers {:.1} ms",
        r.gpu.adapter.get_info().name,
        rmse(&original),
        rmse(result),
        elapsed.as_secs_f64() * 1000.
    );
    Ok(())
}
