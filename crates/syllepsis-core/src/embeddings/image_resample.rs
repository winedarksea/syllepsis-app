//! Bicubic resize, ported from Pillow's `Resample.c` (8-bit path), which torchvision's antialiased
//! uint8 resize — the vision reference's — reproduces.
//!
//! The details that matter for parity, and why neither `image::imageops::resize` nor
//! `fast_image_resize` (both measured 16–17/255 off at hard diagonal edges) was used: the
//! horizontal pass runs *first*, its output is rounded and clipped to u8 before the vertical
//! pass (so ringing overshoot is clipped in that order), the kernel widens by the downscale
//! factor (antialiasing), and weights are fixed point with 22 fractional bits.

use image::RgbImage;

/// Pillow's `PRECISION_BITS` (32 − 8 − 2): fixed-point fraction bits of the weights.
const PRECISION_BITS: u32 = 22;
/// Keys cubic with a = −0.5 (Pillow's BICUBIC, torchvision's antialiased bicubic).
const BICUBIC_A: f64 = -0.5;
const BICUBIC_SUPPORT: f64 = 2.0;

fn bicubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        ((BICUBIC_A + 2.0) * x - (BICUBIC_A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * BICUBIC_A
    } else {
        0.0
    }
}

/// Per output index: the first input index and its fixed-point weights.
struct Coefficients {
    bounds: Vec<(usize, usize)>,
    weights: Vec<Vec<i64>>,
}

fn coefficients(in_size: usize, out_size: usize) -> Coefficients {
    let scale = in_size as f64 / out_size as f64;
    let filter_scale = scale.max(1.0);
    let support = BICUBIC_SUPPORT * filter_scale;
    let mut bounds = Vec::with_capacity(out_size);
    let mut weights = Vec::with_capacity(out_size);
    for out_index in 0..out_size {
        let center = (out_index as f64 + 0.5) * scale;
        // Pillow truncates toward zero here (C `(int)`), then clamps.
        let first = ((center - support + 0.5) as i64).max(0) as usize;
        let end = ((center + support + 0.5) as i64).min(in_size as i64) as usize;
        let raw: Vec<f64> = (first..end)
            .map(|input| bicubic((input as f64 - center + 0.5) / filter_scale))
            .collect();
        let total: f64 = raw.iter().sum();
        let fixed = raw
            .iter()
            .map(|weight| {
                let normalized = if total == 0.0 { 0.0 } else { weight / total };
                let scaled = normalized * f64::from(1_u32 << PRECISION_BITS);
                (if scaled < 0.0 {
                    scaled - 0.5
                } else {
                    scaled + 0.5
                }) as i64
            })
            .collect();
        bounds.push((first, end - first));
        weights.push(fixed);
    }
    Coefficients { bounds, weights }
}

fn clip_to_u8(accumulated: i64) -> u8 {
    (accumulated >> PRECISION_BITS).clamp(0, 255) as u8
}

const ROUNDING: i64 = 1 << (PRECISION_BITS - 1);

fn resample_horizontal(image: &RgbImage, out_width: u32) -> RgbImage {
    let coefficients = coefficients(image.width() as usize, out_width as usize);
    RgbImage::from_fn(out_width, image.height(), |x, y| {
        let (first, count) = coefficients.bounds[x as usize];
        let weights = &coefficients.weights[x as usize];
        let mut sums = [ROUNDING; 3];
        for (offset, weight) in weights[..count].iter().enumerate() {
            let pixel = image.get_pixel((first + offset) as u32, y).0;
            for (sum, value) in sums.iter_mut().zip(pixel) {
                *sum += i64::from(value) * weight;
            }
        }
        image::Rgb(sums.map(clip_to_u8))
    })
}

fn resample_vertical(image: &RgbImage, out_height: u32) -> RgbImage {
    let coefficients = coefficients(image.height() as usize, out_height as usize);
    RgbImage::from_fn(image.width(), out_height, |x, y| {
        let (first, count) = coefficients.bounds[y as usize];
        let weights = &coefficients.weights[y as usize];
        let mut sums = [ROUNDING; 3];
        for (offset, weight) in weights[..count].iter().enumerate() {
            let pixel = image.get_pixel(x, (first + offset) as u32).0;
            for (sum, value) in sums.iter_mut().zip(pixel) {
                *sum += i64::from(value) * weight;
            }
        }
        image::Rgb(sums.map(clip_to_u8))
    })
}

/// Resize to `width × height`. A pass whose dimension is unchanged is skipped, as in Pillow.
pub fn resize_bicubic(image: &RgbImage, width: u32, height: u32) -> RgbImage {
    let horizontal = if image.width() == width {
        image.clone()
    } else {
        resample_horizontal(image, width)
    };
    if horizontal.height() == height {
        horizontal
    } else {
        resample_vertical(&horizontal, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_sum_to_one_in_fixed_point_and_widen_when_downscaling() {
        let upscale = coefficients(10, 25);
        let downscale = coefficients(100, 10);
        for weights in upscale.weights.iter().chain(&downscale.weights) {
            let total: i64 = weights.iter().sum();
            assert!((total - (1 << PRECISION_BITS)).abs() <= weights.len() as i64);
        }
        assert!(upscale.bounds.iter().all(|(_, count)| *count <= 4));
        assert!(downscale.bounds.iter().any(|(_, count)| *count > 30));
    }

    #[test]
    fn a_flat_image_stays_flat() {
        let flat = RgbImage::from_pixel(7, 5, image::Rgb([40, 120, 250]));
        let resized = resize_bicubic(&flat, 19, 3);
        assert!(resized.pixels().all(|pixel| pixel.0 == [40, 120, 250]));
    }
}
