//! Preprocessing against the transformers reference (fixtures from
//! `scripts/model-reference/embeddinggemma2_reference.py`).

use super::*;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

fn fixture_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/embeddinggemma2")
}

fn spec() -> VisionPreprocessorSpec {
    let json = std::fs::read_to_string(fixture_dir().join("processor_config.json")).unwrap();
    VisionPreprocessorSpec::from_processor_config(&json).unwrap()
}

fn fixtures() -> serde_json::Value {
    let text = std::fs::read_to_string(fixture_dir().join("fixtures.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn usize_at(value: &serde_json::Value, index: usize) -> usize {
    value[index].as_u64().unwrap() as usize
}

#[test]
fn processor_config_is_the_gemma4_layout() {
    let spec = spec();
    assert_eq!(spec.patch_size, 16);
    assert_eq!(spec.pooling_kernel_size, 3);
    assert!(!spec.do_normalize);
    assert!((spec.rescale_factor - 1.0 / 255.0).abs() < 1e-9);
    assert_eq!(spec.max_patches(280), 2_520);
}

#[test]
fn target_sizes_match_the_reference_for_every_budget_and_edge_case() {
    let fixtures = fixtures();
    let cases = fixtures["target_sizes"].as_array().unwrap();
    assert!(cases.len() >= 40);
    for case in cases {
        let (height, width, budget) = (
            case["height"].as_u64().unwrap() as usize,
            case["width"].as_u64().unwrap() as usize,
            case["budget"].as_u64().unwrap() as usize,
        );
        let ours = aspect_preserving_target_size(height, width, 16, budget * 9, 3);
        match case.get("target") {
            Some(target) => assert_eq!(
                ours,
                Ok((usize_at(target, 0), usize_at(target, 1))),
                "{height}×{width} at {budget}"
            ),
            None => assert!(ours.is_err(), "{height}×{width} at {budget} should fail"),
        }
    }
}

#[test]
fn fixture_images_get_the_reference_size_and_soft_token_count() {
    let spec = spec();
    for case in fixtures()["images"].as_array().unwrap() {
        let source = &case["source_size"];
        let target = spec
            .target_size(usize_at(source, 0) as u32, usize_at(source, 1) as u32, 280)
            .unwrap();
        let expected = &case["target_size"];
        assert_eq!(
            target,
            (usize_at(expected, 0) as u32, usize_at(expected, 1) as u32),
            "{}",
            case["name"]
        );
        let soft_tokens = (target.0 / 16) as usize * (target.1 / 16) as usize / 9;
        assert_eq!(
            soft_tokens,
            case["num_soft_tokens"].as_u64().unwrap() as usize
        );
    }
}

/// S3: the bicubic resize stays within 2/255 of torchvision's antialiased bicubic on every
/// raster fixture (the SVG fixture is rendered at its target size instead, see `svg_raster`).
#[test]
fn resize_matches_torchvision_within_two_levels() {
    let spec = spec();
    for case in fixtures()["images"].as_array().unwrap() {
        let source_file = case["source_file"].as_str().unwrap();
        if !source_file.ends_with(".png") {
            continue;
        }
        let bytes = std::fs::read(fixture_dir().join("images").join(source_file)).unwrap();
        let decoded = decode_raster_rgb(&bytes, 40).unwrap();
        let (width, height) = spec
            .target_size(decoded.width(), decoded.height(), 280)
            .unwrap();
        let ours = resize_rgb(&decoded, width, height);
        let reference_path = fixture_dir()
            .join("images")
            .join(case["resized_png"].as_str().unwrap());
        let reference = image::open(reference_path).unwrap().into_rgb8();
        assert_eq!(ours.dimensions(), reference.dimensions());
        let max_difference = ours
            .as_raw()
            .iter()
            .zip(reference.as_raw())
            .map(|(left, right)| left.abs_diff(*right))
            .max()
            .unwrap();
        assert!(
            max_difference <= 2,
            "{source_file}: max level difference {max_difference}"
        );
    }
}

#[test]
fn patches_are_row_major_with_xy_positions_and_padded_with_minus_one() {
    // 48×32 → 3×2 patches; each pixel encodes its own coordinates so order is checkable.
    let image = RgbImage::from_fn(48, 32, |x, y| Rgb([x as u8, y as u8, 7]));
    let prepared = patchify(&image, &spec(), 70).unwrap();
    assert_eq!(prepared.num_patches, 6);
    assert_eq!(prepared.max_patches, 630);
    assert_eq!(prepared.num_soft_tokens, 0);
    assert_eq!(
        &prepared.position_ids[..12],
        &[0, 0, 1, 0, 2, 0, 0, 1, 1, 1, 2, 1]
    );
    assert!(prepared.position_ids[12..].iter().all(|id| *id == -1));
    let values = spec().patch_values();
    let at = |patch: usize, offset: usize| prepared.pixel_values[patch * values + offset] * 255.0;
    // Patch 1 starts at pixel (16, 0); within a patch values run (row, column, channel).
    assert!((at(1, 0) - 16.0).abs() < 1e-3 && at(1, 1).abs() < 1e-3);
    assert!((at(1, 3) - 17.0).abs() < 1e-3);
    assert!((at(1, 16 * 3 + 1) - 1.0).abs() < 1e-3);
    // Patch 3 is the second patch row: pixel (0, 16).
    assert!((at(3, 1) - 16.0).abs() < 1e-3);
    assert!(prepared.pixel_values[6 * values..]
        .iter()
        .all(|v| *v == 0.0));
}

#[test]
fn a_48_pixel_square_is_one_soft_token() {
    let image = RgbImage::from_pixel(48, 48, Rgb([255, 0, 0]));
    let prepared = patchify(&image, &spec(), 70).unwrap();
    assert_eq!(prepared.num_patches, 9);
    assert_eq!(prepared.num_soft_tokens, 1);
    assert_eq!(prepared.pixel_values[0], 1.0);
}

#[test]
fn transparent_pixels_composite_onto_white() {
    let mut rgba = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 0]));
    rgba.put_pixel(1, 0, Rgba([0, 0, 255, 128]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let rgb = decode_raster_rgb(&png, 40).unwrap();
    assert_eq!(rgb.get_pixel(0, 0).0, [255, 255, 255]);
    assert_eq!(rgb.get_pixel(1, 0).0, [127, 127, 255]);
}

#[test]
fn images_over_the_megapixel_limit_are_unembeddable_before_decoding() {
    let mut png = Vec::new();
    DynamicImage::ImageRgb8(RgbImage::new(1_100, 1_000))
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let error = decode_raster_rgb(&png, 1).unwrap_err();
    assert!(error.0.contains("megapixel"), "{error:?}");
    assert!(decode_raster_rgb(b"not an image", 40).is_err());
}

#[test]
fn degenerate_sizes_are_unembeddable() {
    assert!(aspect_preserving_target_size(0, 10, 16, 630, 3).is_err());
    // A sliver too thin for one pooled patch row is widened to one, as the reference does.
    assert_eq!(spec().target_size(1, 100_000, 70), Ok((48, 3_360)));
}

#[test]
fn patchify_refuses_sizes_off_the_patch_grid_or_over_the_budget() {
    let spec = spec();
    assert!(patchify(&RgbImage::new(50, 48), &spec, 70).is_err());
    // 70 soft tokens allow 630 patches; 32×32 patches = 1,024.
    assert!(patchify(&RgbImage::new(512, 512), &spec, 70).is_err());
}

#[test]
fn processor_configs_with_zero_sizes_or_bad_normalization_are_refused() {
    let config = |block: &str| format!(r#"{{"image_processor": {block}}}"#);
    let zero_patch =
        config(r#"{"patch_size": 0, "pooling_kernel_size": 3, "rescale_factor": 0.1}"#);
    assert!(VisionPreprocessorSpec::from_processor_config(&zero_patch).is_err());
    let zero_std = config(
        r#"{"patch_size": 16, "pooling_kernel_size": 3, "rescale_factor": 0.1, "do_normalize": true,
            "image_mean": [0.5, 0.5, 0.5], "image_std": [0.5, 0.0, 0.5]}"#,
    );
    assert!(VisionPreprocessorSpec::from_processor_config(&zero_std).is_err());
}
