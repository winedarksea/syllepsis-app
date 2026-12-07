//! Turning an image into the vision encoder's inputs: a port of the Gemma 4 image processor that
//! EmbeddingGemma 2 uses (transformers `embedding_gemma2`, which reuses Gemma 4's). Pure and always compiled,
//! so it is tested without ONNX Runtime.
//!
//! Steps, each matching the reference: an aspect-preserving resize to the largest size whose
//! patch count fits `budget × pooling²` with both sides a multiple of `patch × pooling` (small
//! images are scaled *up*); bicubic resampling (the a = −0.5 cubic of the reference's antialiased
//! torchvision path, via the Pillow port in [`super::image_resample`]); `× rescale_factor` with
//! no normalization; then 16×16×3 patches in row-major patch order, each flattened
//! `(row, column, channel)`, with `(x, y)` patch positions. Inputs are padded to `max_patches` with zero pixels and `-1`
//! positions, which the encoder drops. Anything an image itself gets wrong — undecodable bytes,
//! too many pixels, a degenerate size — is an [`UnembeddableImage`], stored and not retried
//! until the file changes.

use std::io::Cursor;

use image::{DynamicImage, ImageReader, RgbImage};

use crate::embeddings::image_resample::resize_bicubic;
use serde::Deserialize;

/// Why an image cannot be embedded. Not an I/O or runtime failure: retrying the same bytes would
/// fail the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnembeddableImage(pub String);

/// The `image_processor` block of a model's `processor_config.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VisionPreprocessorSpec {
    pub patch_size: usize,
    pub pooling_kernel_size: usize,
    pub rescale_factor: f32,
    #[serde(default)]
    pub do_normalize: bool,
    #[serde(default)]
    pub image_mean: Vec<f32>,
    #[serde(default)]
    pub image_std: Vec<f32>,
}

#[derive(Deserialize)]
struct ProcessorConfigFile {
    image_processor: VisionPreprocessorSpec,
}

impl VisionPreprocessorSpec {
    pub fn from_processor_config(json: &str) -> Result<VisionPreprocessorSpec, String> {
        let file: ProcessorConfigFile = serde_json::from_str(json)
            .map_err(|error| format!("processor_config.json: {error}"))?;
        let spec = file.image_processor;
        if spec.patch_size == 0 || spec.pooling_kernel_size == 0 {
            return Err("processor_config.json: zero patch or pooling size".into());
        }
        if spec.do_normalize
            && (spec.image_mean.len() != 3
                || spec.image_std.len() != 3
                || spec.image_std.iter().any(|std| *std <= 0.0))
        {
            return Err(
                "processor_config.json: normalization needs 3 means and 3 positive stds".into(),
            );
        }
        Ok(spec)
    }

    /// Values in one flattened patch (`patch × patch × RGB`).
    pub fn patch_values(&self) -> usize {
        self.patch_size * self.patch_size * 3
    }

    /// Patches an image may use at a soft-token budget (each soft token pools `pooling²`).
    pub fn max_patches(&self, soft_token_budget: usize) -> usize {
        soft_token_budget * self.pooling_kernel_size * self.pooling_kernel_size
    }

    /// The resized `(width, height)` for a source image at a budget.
    pub fn target_size(
        &self,
        width: u32,
        height: u32,
        soft_token_budget: usize,
    ) -> Result<(u32, u32), UnembeddableImage> {
        let (target_height, target_width) = aspect_preserving_target_size(
            height as usize,
            width as usize,
            self.patch_size,
            self.max_patches(soft_token_budget),
            self.pooling_kernel_size,
        )?;
        Ok((target_width as u32, target_height as u32))
    }
}

/// Exact port of transformers' `get_aspect_ratio_preserving_size`; returns `(height, width)`.
pub fn aspect_preserving_target_size(
    height: usize,
    width: usize,
    patch_size: usize,
    max_patches: usize,
    pooling_kernel_size: usize,
) -> Result<(usize, usize), UnembeddableImage> {
    if height == 0 || width == 0 {
        return Err(UnembeddableImage("image has a zero dimension".into()));
    }
    let total_px = (height * width) as f64;
    let target_px = (max_patches * patch_size * patch_size) as f64;
    let factor = (target_px / total_px).sqrt();
    let side_mult = pooling_kernel_size * patch_size;
    let round_down = |ideal: f64| (ideal / side_mult as f64).floor() as usize * side_mult;
    let mut target_height = round_down(factor * height as f64);
    let mut target_width = round_down(factor * width as f64);
    if target_height == 0 && target_width == 0 {
        return Err(UnembeddableImage(format!(
            "{width}×{height} image resizes to 0×0"
        )));
    }
    let max_side_length = (max_patches / (pooling_kernel_size * pooling_kernel_size)) * side_mult;
    if target_height == 0 {
        target_height = side_mult;
        target_width =
            ((width as f64 / height as f64).floor() as usize * side_mult).min(max_side_length);
    } else if target_width == 0 {
        target_width = side_mult;
        target_height =
            ((height as f64 / width as f64).floor() as usize * side_mult).min(max_side_length);
    }
    if (target_height * target_width) as f64 > target_px {
        return Err(UnembeddableImage(format!(
            "{width}×{height} image resizes to {target_width}×{target_height}, over the patch budget"
        )));
    }
    Ok((target_height, target_width))
}

/// Decode raster bytes (first frame of an animation) to RGB, compositing any alpha onto white.
/// The header is read first so an image over `max_decoded_megapixels` is refused before its
/// pixels are allocated.
pub fn decode_raster_rgb(
    bytes: &[u8],
    max_decoded_megapixels: u32,
) -> Result<RgbImage, UnembeddableImage> {
    let undecodable =
        |error: image::ImageError| UnembeddableImage(format!("undecodable image: {error}"));
    let reader = || {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| UnembeddableImage(format!("unreadable image: {error}")))
    };
    let (width, height) = reader()?.into_dimensions().map_err(undecodable)?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels > u64::from(max_decoded_megapixels) * 1_000_000 {
        return Err(UnembeddableImage(format!(
            "{width}×{height} image exceeds the {max_decoded_megapixels}-megapixel limit"
        )));
    }
    Ok(composite_on_white(reader()?.decode().map_err(undecodable)?))
}

/// Flatten alpha onto a white background (transparent drawings and PNGs read as on paper rather
/// than on black, which is what dropping alpha would give).
pub fn composite_on_white(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over_white = |channel: u8| {
            let blended = u32::from(channel) * u32::from(a) + 255 * (255 - u32::from(a));
            ((blended + 127) / 255) as u8
        };
        image::Rgb([over_white(r), over_white(g), over_white(b)])
    })
}

/// Bicubic resize; a no-op at the source size, as in the reference.
pub fn resize_rgb(image: &RgbImage, width: u32, height: u32) -> RgbImage {
    resize_bicubic(image, width, height)
}

/// The encoder inputs for one image, padded to `max_patches`.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedImage {
    /// `max_patches × patch_values` floats.
    pub pixel_values: Vec<f32>,
    /// `max_patches × 2` `(x, y)` patch positions; `-1` on padding.
    pub position_ids: Vec<i64>,
    pub max_patches: usize,
    pub num_patches: usize,
    /// Encoder output rows (= image placeholder tokens): `num_patches / pooling²`.
    pub num_soft_tokens: usize,
}

/// Patchify an image already at its target size.
pub fn patchify(
    image: &RgbImage,
    spec: &VisionPreprocessorSpec,
    soft_token_budget: usize,
) -> Result<PreparedImage, UnembeddableImage> {
    let patch = spec.patch_size;
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width % patch != 0 || height % patch != 0 {
        return Err(UnembeddableImage(format!(
            "{width}×{height} is not a multiple of the {patch}-pixel patch"
        )));
    }
    let (patches_wide, patches_high) = (width / patch, height / patch);
    let num_patches = patches_wide * patches_high;
    let max_patches = spec.max_patches(soft_token_budget);
    if num_patches > max_patches {
        return Err(UnembeddableImage(format!(
            "{num_patches} patches exceed the budget of {max_patches}"
        )));
    }
    let mut pixel_values = vec![0.0_f32; max_patches * spec.patch_values()];
    let mut position_ids = vec![-1_i64; max_patches * 2];
    let mut values = pixel_values.iter_mut();
    for patch_y in 0..patches_high {
        for patch_x in 0..patches_wide {
            let index = patch_y * patches_wide + patch_x;
            position_ids[index * 2] = patch_x as i64;
            position_ids[index * 2 + 1] = patch_y as i64;
            for y in 0..patch {
                for x in 0..patch {
                    let pixel =
                        image.get_pixel((patch_x * patch + x) as u32, (patch_y * patch + y) as u32);
                    for (channel, value) in pixel.0.iter().enumerate() {
                        *values.next().expect("sized above") = scale(spec, channel, *value);
                    }
                }
            }
        }
    }
    let pooled = spec.pooling_kernel_size * spec.pooling_kernel_size;
    Ok(PreparedImage {
        pixel_values,
        position_ids,
        max_patches,
        num_patches,
        num_soft_tokens: num_patches / pooled,
    })
}

fn scale(spec: &VisionPreprocessorSpec, channel: usize, value: u8) -> f32 {
    let rescaled = f32::from(value) * spec.rescale_factor;
    if spec.do_normalize {
        (rescaled - spec.image_mean[channel]) / spec.image_std[channel]
    } else {
        rescaled
    }
}

/// Resize a decoded image for `soft_token_budget` and patchify it.
pub fn prepare_rgb_image(
    image: &RgbImage,
    spec: &VisionPreprocessorSpec,
    soft_token_budget: usize,
) -> Result<PreparedImage, UnembeddableImage> {
    let (width, height) = spec.target_size(image.width(), image.height(), soft_token_budget)?;
    patchify(&resize_rgb(image, width, height), spec, soft_token_budget)
}

#[cfg(test)]
#[path = "image_preprocess_tests.rs"]
mod tests;
