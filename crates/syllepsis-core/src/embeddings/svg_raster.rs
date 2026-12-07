//! Rasterizing a Drawing note's SVG for the image embedder (feature `onnx`).
//!
//! The SVG is rendered straight at the vision encoder's target size (computed from its intrinsic
//! size and the budget), so no second resample softens strokes. Rendering is sandboxed like the
//! drawing import check (`app/image_assets/svg_inspection.rs`): no resources directory, and an
//! `<image>` may only come from a `data:image/…` URL — any other href (a local path, a URL) is
//! dropped, so rendering can never read files or reach the network. Text uses system fonts,
//! loaded once per process; `@font-face` web fonts in Excalidraw exports fall back to them.
//! Memory is bounded three ways: the document's size, the canvas (the target size, never the
//! intrinsic size), and embedded rasters, each refused over the megapixel limit before decoding.

use std::sync::{Arc, OnceLock};

use image::RgbImage;
use resvg::{tiny_skia, usvg};

use crate::embeddings::image_preprocess::{UnembeddableImage, VisionPreprocessorSpec};

/// A safety ceiling, not a tuning knob: far above any drawing, small enough that parsing cannot
/// exhaust memory.
const MAX_SVG_BYTES: usize = 32 * 1024 * 1024;
const PIXELS_PER_MEGAPIXEL: u64 = 1_000_000;

fn system_fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut database = usvg::fontdb::Database::new();
            database.load_system_fonts();
            Arc::new(database)
        })
        .clone()
}

/// Whether an embedded raster's header declares more pixels than the limit (an unreadable header
/// passes: resvg then fails to decode it and draws nothing).
fn embedded_raster_is_too_large(data: &[u8], max_decoded_megapixels: u32) -> bool {
    image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_some_and(|(width, height)| {
            u64::from(width) * u64::from(height)
                > u64::from(max_decoded_megapixels) * PIXELS_PER_MEGAPIXEL
        })
}

fn sandboxed_options(max_decoded_megapixels: u32) -> usvg::Options<'static> {
    let decode_data_url = usvg::ImageHrefResolver::default_data_resolver();
    usvg::Options {
        resources_dir: None,
        fontdb: system_fonts(),
        image_href_resolver: usvg::ImageHrefResolver {
            // usvg's default accepts only image MIME types; oversized rasters are dropped first.
            // A nested SVG data URL is parsed with these same options, so the rules recurse.
            resolve_data: Box::new(move |mime, data, options| {
                if embedded_raster_is_too_large(&data, max_decoded_megapixels) {
                    return None;
                }
                decode_data_url(mime, data, options)
            }),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    }
}

/// Render `svg` at the target size for `soft_token_budget`, on white.
pub fn rasterize_svg_rgb(
    svg: &[u8],
    spec: &VisionPreprocessorSpec,
    soft_token_budget: usize,
    max_decoded_megapixels: u32,
) -> Result<RgbImage, UnembeddableImage> {
    if svg.len() > MAX_SVG_BYTES {
        return Err(UnembeddableImage(format!(
            "{}-byte SVG exceeds the {MAX_SVG_BYTES}-byte limit",
            svg.len()
        )));
    }
    let tree = usvg::Tree::from_data(svg, &sandboxed_options(max_decoded_megapixels))
        .map_err(|error| UnembeddableImage(format!("unparseable SVG: {error}")))?;
    let size = tree.size();
    let (width, height) = spec.target_size(
        size.width().ceil() as u32,
        size.height().ceil() as u32,
        soft_token_budget,
    )?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| UnembeddableImage(format!("cannot allocate {width}×{height} canvas")))?;
    pixmap.fill(tiny_skia::Color::WHITE);
    let transform = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // The canvas is opaque white, so premultiplied RGBA is plain RGBA with alpha 255.
    let rgb = pixmap
        .data()
        .chunks_exact(4)
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    Ok(RgbImage::from_raw(width, height, rgb).expect("one RGB triple per canvas pixel"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEGAPIXELS: u32 = 40;

    fn spec() -> VisionPreprocessorSpec {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/embeddinggemma2/processor_config.json");
        VisionPreprocessorSpec::from_processor_config(&std::fs::read_to_string(path).unwrap())
            .unwrap()
    }

    #[test]
    fn renders_at_the_target_size_on_white() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">
            <rect x="0" y="0" width="200" height="300" fill="#ff0000"/></svg>"##;
        let image = rasterize_svg_rgb(svg, &spec(), 280, MEGAPIXELS).unwrap();
        assert_eq!(image.dimensions(), (912, 672));
        assert_eq!(image.get_pixel(10, 10).0, [255, 0, 0]);
        assert_eq!(image.get_pixel(900, 10).0, [255, 255, 255]);
    }

    #[test]
    fn local_file_images_are_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("secret.png");
        image::RgbImage::from_pixel(4, 4, image::Rgb([0, 0, 0]))
            .save(&png)
            .unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="48" height="48"><image width="48" height="48" xlink:href="{}"/></svg>"#,
            png.display()
        );
        let image = rasterize_svg_rgb(svg.as_bytes(), &spec(), 70, MEGAPIXELS).unwrap();
        assert!(image.pixels().all(|pixel| pixel.0 == [255, 255, 255]));
    }

    #[test]
    fn remote_and_oversized_embedded_images_are_not_loaded() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(2_000, 1_000, image::Rgb([0, 0, 0]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine as _;
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png)
        );
        for href in [
            "https://example.com/a.png",
            "file:///etc/hosts",
            data_url.as_str(),
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><image width="48" height="48" href="{href}"/></svg>"#
            );
            // A 2-megapixel raster against a 1-megapixel limit.
            let image = rasterize_svg_rgb(svg.as_bytes(), &spec(), 70, 1).unwrap();
            assert!(
                image.pixels().all(|pixel| pixel.0 == [255, 255, 255]),
                "{href}"
            );
        }
        // Control: under a limit it fits, the same data URL does render.
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><image width="48" height="48" href="{data_url}"/></svg>"#
        );
        let image = rasterize_svg_rgb(svg.as_bytes(), &spec(), 70, MEGAPIXELS).unwrap();
        let center = (image.width() / 2, image.height() / 2);
        assert_eq!(image.get_pixel(center.0, center.1).0, [0, 0, 0]);
    }

    #[test]
    fn huge_intrinsic_sizes_render_at_the_budgeted_canvas() {
        let svg =
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="1000000000" height="500000000"/>"#;
        let image = rasterize_svg_rgb(svg, &spec(), 70, MEGAPIXELS).unwrap();
        assert!(u64::from(image.width()) * u64::from(image.height()) <= 70 * 9 * 256);
        let zero = br#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="10"/>"#;
        assert!(rasterize_svg_rgb(zero, &spec(), 70, MEGAPIXELS).is_err());
    }

    #[test]
    fn oversized_documents_are_unembeddable() {
        assert!(
            rasterize_svg_rgb(&vec![b' '; MAX_SVG_BYTES + 1], &spec(), 70, MEGAPIXELS).is_err()
        );
    }

    #[test]
    fn garbage_is_unembeddable() {
        assert!(rasterize_svg_rgb(b"<svg", &spec(), 70, MEGAPIXELS).is_err());
    }
}
