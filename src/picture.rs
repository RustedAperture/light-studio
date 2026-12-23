use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Arc, LazyLock},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Picture {
    pub name: String,
    #[serde(default)]
    is_hdr_plane: bool,
    width: u32,
    height: u32,
    #[serde(with = "encoded")]
    pixels: Arc<[u8]>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.is_hdr_plane == other.is_hdr_plane
            && self.width == other.width
            && self.height == other.height
            && self.name == other.name
            && (Arc::ptr_eq(&self.pixels, &other.pixels) || self.pixels == other.pixels)
    }
}

mod encoded {
    use base64::{Engine, prelude::BASE64_STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;
    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&BASE64_STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<[u8]>, D::Error> {
        BASE64_STANDARD
            .decode(String::deserialize(d)?)
            .map(Into::into)
            .map_err(D::Error::custom)
    }
}

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Sky {
    #[default]
    Studio,
    Desert,
    Imported,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Environment {
    pub sky: Sky,
    pub image: Option<Picture>,
    pub rotation: f32,
}

impl Environment {
    pub fn current(&self) -> Option<&Picture> {
        static DESERT: LazyLock<Picture> = LazyLock::new(|| {
            let image = image::load_from_memory_with_format(
                include_bytes!("../assets/klippad_dawn_2.hdr"),
                ImageFormat::Hdr,
            )
            .expect("Bundled desert panorama");
            Picture::panorama("Desert".into(), image).expect("Valid desert panorama")
        });
        match self.sky {
            Sky::Studio => None,
            Sky::Desert => Some(&DESERT),
            Sky::Imported => self.image.as_ref(),
        }
    }
    pub fn is_valid(&self) -> bool {
        (-180.0..=180.).contains(&self.rotation)
            && (self.sky != Sky::Imported || self.image.is_some())
            && self
                .image
                .as_ref()
                .is_none_or(|p| p.is_valid() && !p.is_hdr_plane && p.width == 2 * p.height)
    }
}

pub const PLANE_BUDGET: usize = 32 * 1024 * 1024;
pub const SKY_BINS: usize = 1 << 16;
impl Picture {
    pub fn import(path: &Path, is_sky: bool) -> Result<Self, String> {
        let mut reader = ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| e.to_string())?;
        let is_hdr = matches!(
            reader.format(),
            Some(ImageFormat::Hdr | ImageFormat::OpenExr)
        );
        match (is_sky, reader.format()) {
            (_, Some(ImageFormat::Hdr | ImageFormat::OpenExr))
            | (false, Some(ImageFormat::Png | ImageFormat::Jpeg)) => {}
            (true, _) => return Err("Choose a 2:1 Radiance HDR or OpenEXR panorama.".into()),
            _ => return Err("Choose a PNG, JPEG, HDR or EXR image.".into()),
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let image = reader.decode().map_err(|e| e.to_string())?;
        if is_sky {
            return Self::panorama(name, image);
        }
        let image = if image.width().max(image.height()) > 2048 {
            image.resize(2048, 2048, FilterType::Triangle)
        } else {
            image
        };
        if is_hdr {
            return Self::rgbe(name, image, false);
        }
        Ok(Self {
            name,
            is_hdr_plane: false,
            width: image.width(),
            height: image.height(),
            pixels: image.into_rgba8().into_raw().into(),
        })
    }
    pub(crate) fn panorama(name: String, image: DynamicImage) -> Result<Self, String> {
        if image.width() != image.height() * 2 {
            return Err("Use an equirectangular panorama twice as wide as it is tall.".into());
        }
        let image = if image.width() > 2048 {
            image.resize_exact(2048, 1024, FilterType::Triangle)
        } else {
            image
        };
        Self::rgbe(name, image, true)
    }
    fn rgbe(name: String, image: DynamicImage, is_sky: bool) -> Result<Self, String> {
        let image = image.into_rgb32f();
        let (width, height) = image.dimensions();
        if image.as_raw().iter().any(|x| !x.is_finite()) {
            return Err("Non-finite HDR colour.".into());
        }
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for p in image.pixels() {
            let c = p.0.map(|v| v.max(0.));
            let peak = c[0].max(c[1]).max(c[2]);
            let exp = (peak.log2().floor() as i32).clamp(-32, 24);
            let scale = 128. * 2f32.powi(-exp);
            pixels.extend(c.map(|v| (v * scale).round() as u8));
            pixels.push((exp + 128) as u8);
        }
        Ok(Self {
            name,
            width,
            height,
            is_hdr_plane: !is_sky,
            pixels: pixels.into(),
        })
    }
    pub fn is_valid(&self) -> bool {
        (1..=2048).contains(&self.width)
            && (1..=2048).contains(&self.height)
            && self.pixels.len() == (self.width * self.height * 4) as usize
    }
    pub fn append_sky_cdf(&self, words: &mut Vec<u32>) -> f32 {
        const TILE: usize = 8;
        let (w, h) = (self.width as usize, self.height as usize);
        let stride = w.div_ceil(TILE);
        let tiles = stride * h.div_ceil(TILE);
        let mut masses = vec![0.; tiles];
        let mut peaks = vec![0_f64; tiles];
        let mut total = 0.;
        let mut weights = 0.;
        let mut power = Vec::with_capacity(w * h);
        let row_weights: Vec<_> = (0..h)
            .map(|y| ((y as f64 + 0.5) * std::f64::consts::PI / h as f64).sin())
            .collect();
        for (y, row) in self.pixels.chunks_exact(w * 4).enumerate() {
            let solid = row_weights[y];
            for px in row.chunks_exact(4) {
                let rgb = glam::vec3(px[0] as f32, px[1] as f32, px[2] as f32);
                let lum =
                    f64::from(rgb.dot(crate::lighting::LUMA)) * 2f64.powi(i32::from(px[3]) - 135);
                total += lum * solid;
                weights += solid;
                power.push(lum);
            }
        }
        let mean = total / weights;
        let radiance = power.clone();
        // Integrate the bilinear footprint over each texel. Longitude wraps,
        // so a sun on the seam contributes to both end columns.
        for row in power.chunks_exact_mut(w) {
            let mut left = row[w - 1];
            let first = row[0];
            for x in 0..w {
                let right = row.get(x + 1).copied().unwrap_or(first);
                let center = row[x];
                row[x] = (left + 6. * center + right) / 8.;
                left = center;
            }
        }
        for x in 0..w {
            let mut above = power[x];
            for y in 0..h {
                let idx = y * w + x;
                let below = power.get(idx + w).copied().unwrap_or(power[idx]);
                let filtered = (above + 6. * power[idx] + below) / 8.;
                above = power[idx];
                let tile = y / TILE * stride + x / TILE;
                let solid = row_weights[y];
                power[idx] = filtered * solid;
                masses[tile] += power[idx];
                peaks[tile] = peaks[tile].max(filtered);
            }
        }
        // The coarse CDF covers all tiles. Bright tiles additionally carry
        // a conditional CDF at native resolution, including partial edge tiles.
        let base = words.len();
        let bins = base + 2 * tiles;
        words.resize(bins + SKY_BINS + 1, 0);
        let sum = masses.iter().sum::<f64>();
        let mut cumulative = 0.;
        for (tile, mass) in masses.into_iter().enumerate() {
            cumulative += mass;
            words[base + 2 * tile] = ((cumulative / sum.max(1e-30)) as f32).to_bits();
            if peaks[tile] <= 4. * mean || mass == 0. {
                continue;
            }
            // Only tiles carrying at least 1/1024 of sky power can allocate
            // a quarter-texel table, bounding the extra storage to 4 MiB.
            let fine = mass * 1024. >= sum;
            words[base + 2 * tile + 1] = words.len() as u32 | (u32::from(fine) << 31);
            let x = tile % stride * TILE;
            let y = tile / stride * TILE;
            let mut local = 0.;
            if fine {
                let start = words.len();
                for j in y * 4..(y + TILE).min(h) * 4 {
                    let v = (j as f64 + 0.5) / 4.;
                    let row = (v - 0.5).clamp(0., (h - 1) as f64);
                    let top = row as usize;
                    let bottom = (top + 1).min(h - 1);
                    let solid = (v * std::f64::consts::PI / h as f64).sin();
                    for i in x * 4..(x + TILE).min(w) * 4 {
                        let col = ((i as f64 + 0.5) / 4. - 0.5).rem_euclid(w as f64);
                        let left = col as usize;
                        let right = (left + 1) % w;
                        let horizontal = |r: usize| {
                            radiance[r * w + left] * (1. - col.fract())
                                + radiance[r * w + right] * col.fract()
                        };
                        local += (horizontal(top) * (1. - row.fract())
                            + horizontal(bottom) * row.fract())
                            * solid;
                        words.push((local as f32).to_bits());
                    }
                }
                for value in &mut words[start..] {
                    *value = (f32::from_bits(*value) / local as f32).to_bits();
                }
                continue;
            }
            for j in y..(y + TILE).min(h) {
                for i in x..(x + TILE).min(w) {
                    local += power[j * w + i];
                    words.push(((local / mass) as f32).to_bits());
                }
            }
        }
        // Adjacent entries bound the exact inverse CDF search. Power-of-two
        // bin edges are representable in both Rust and the shader.
        let mut tile = 0;
        for i in 0..=SKY_BINS {
            let edge = i as f32 / SKY_BINS as f32;
            while tile + 1 < tiles && f32::from_bits(words[base + 2 * tile]) <= edge {
                tile += 1;
            }
            words[bins + i] = tile as u32;
        }
        mean as f32
    }
    pub fn bytes(&self) -> usize {
        self.pixels.len()
    }
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
    pub fn append(&self, words: &mut Vec<u32>) {
        // Sky is always RGBE. The high bit identifies RGBE among plane textures.
        words.extend([
            self.width | (u32::from(self.is_hdr_plane) << 31),
            self.height,
        ]);
        words.extend(
            self.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_search_bounds_include_exact_edges_and_skip_empty_tiles() {
        let mut pixels = image::Rgb32FImage::from_pixel(64, 32, image::Rgb([0.; 3]));
        for x in [4, 36] {
            pixels.put_pixel(x, 12, image::Rgb([1.; 3]));
        }
        let sky = Picture::panorama("test".into(), DynamicImage::ImageRgb32F(pixels)).unwrap();
        let mut words = vec![];
        sky.append_sky_cdf(&mut words);
        let bins = &words[2 * 32..][..=SKY_BINS];
        assert_eq!(bins[0], 8);
        assert_eq!(bins[SKY_BINS / 2 - 1], 8);
        assert_eq!(bins[SKY_BINS / 2], 12);
        assert_eq!(bins[SKY_BINS - 1], 12);
        assert_eq!(bins[SKY_BINS], 31);
    }

    #[test]
    fn sky_distribution_covers_partial_tiles_and_wraps_bright_texels() {
        for (width, height) in [(2, 1), (34, 17), (128, 64)] {
            let mut pixels = image::Rgb32FImage::from_pixel(width, height, image::Rgb([0.; 3]));
            pixels.put_pixel(0, height / 2, image::Rgb([1.; 3]));
            let sky = Picture::panorama("test".into(), DynamicImage::ImageRgb32F(pixels)).unwrap();
            let mut words = vec![];
            sky.append(&mut words);
            let base = words.len();
            let mean = sky.append_sky_cdf(&mut words);
            assert!(mean > 0. && mean <= 1.);
            let cols = width.div_ceil(8) as usize;
            let count = cols * height.div_ceil(8) as usize;
            let cdf = |i: usize| f32::from_bits(words[base + 2 * i]);
            assert_eq!(cdf(count - 1), 1.);
            for i in 1..count {
                assert!(cdf(i) >= cdf(i - 1));
            }
            if width > 8 {
                let row = height as usize / 16;
                for col in [0, cols - 1] {
                    let tile = row * cols + col;
                    let address = words[base + tile * 2 + 1];
                    let local = (address & 0x7fff_ffff) as usize;
                    let factor = if address >> 31 == 1 { 16 } else { 1 };
                    let n = (width as usize - 8 * col).min(8) * (height as usize - 8 * row).min(8);
                    assert!(local >= base + 2 * count);
                    assert_eq!(f32::from_bits(words[local + n * factor - 1]), 1.);
                }
            }
        }
    }

    #[test]
    fn panorama_import_keeps_hdr_contrast_and_rejects_wrong_aspect() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["hdr", "exr"] {
            let file = dir.path().join(format!("sun.{ext}"));
            let image = image::Rgb32FImage::from_fn(8, 4, |x, _| {
                image::Rgb([if x == 0 { 16. } else { 1. }; 3])
            });
            image.save(&file).unwrap();
            let picture = Picture::import(&file, true).unwrap();
            let mut words = vec![];
            picture.append(&mut words);
            assert_eq!(&words[..2], &[8, 4]);
            let value =
                |i: usize| (words[i] & 255) as f32 * 2f32.powi((words[i] >> 24) as i32 - 135);
            assert_eq!(value(2), 16.);
            assert!((value(2) / value(3) - 16.).abs() < 0.2);
            image::Rgb32FImage::from_pixel(8, 8, image::Rgb([4., 2., 0.5]))
                .save(&file)
                .unwrap();
            let plane = Picture::import(&file, false).unwrap();
            words.clear();
            plane.append(&mut words);
            assert_eq!(&words[..2], &[0x80000008, 8]);
            assert_eq!(words[2].to_le_bytes(), [128, 64, 16, 130]);
            assert!(Picture::import(&file, true).is_err());
        }
    }
}

pub(crate) fn set_plane_image(
    editors: &mut [crate::editor::Editor; 2],
    is_study: bool,
    image: Picture,
) -> Result<(), String> {
    let bytes: usize = editors
        .iter()
        .flat_map(|e| e.shapes())
        .filter_map(|s| s.image.as_ref())
        .map(Picture::bytes)
        .sum();
    let plane = editors[is_study as usize]
        .selected_plane()
        .ok_or("Select a plane first.")?;
    if bytes - plane.image.as_ref().map_or(0, Picture::bytes) + image.bytes()
        > crate::picture::PLANE_BUDGET
    {
        return Err("Plane images would exceed 32 MiB. Use a smaller image.".to_owned());
    }
    let height = 2. * plane.half_height();
    let aspect = image.aspect();
    let width = plane.size.x.min(5. * aspect);
    plane.size.x = width.max(0.02);
    plane.size.y = (width / aspect).clamp(0.02, 5.);
    plane.resize_from_base(height);
    plane.material.color = [1.; 3];
    plane.image = Some(image);
    Ok(())
}
