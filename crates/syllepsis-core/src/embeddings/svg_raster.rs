//! Rasterizing a Drawing note's SVG for the image embedder (feature `onnx`).
//!
//! The SVG is rendered straight at the vision encoder's target size (computed from its intrinsic
//! size and the budget), so no second resample softens strokes. Rendering is sandboxed like the
//! drawing import check (`app/image_assets/svg_inspection.rs`): no resources directory, and an
//! `<image>` may only come from a `data:image/…` URL — any other href (a local path, a URL) is
//! dropped, so rendering can never read files or reach the network. Text uses system fonts,
//! loaded once per process; `@font-face` web fonts in Excalidraw exports fall back to them.

use std::sync::{Arc, OnceLock};

use image::RgbImage;
use resvg::{tiny_skia, usvg};

use crate::embeddings::image_preprocess::{UnembeddableImage, VisionPreprocessorSpec};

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

fn sandboxed_options() -> usvg::Options<'static> {
    usvg::Options {
        resources_dir: None,
        fontdb: system_fonts(),
        image_href_resolver: usvg::ImageHrefResolver {
            // Data URLs are decoded by usvg's default, which accepts only image MIME types.
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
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
) -> Result<RgbImage, UnembeddableImage> {
    let tree = usvg::Tree::from_data(svg, &sandboxed_options())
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
    RgbImage::from_raw(width, height, rgb)
        .ok_or_else(|| UnembeddableImage("rasterized buffer has the wrong size".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let image = rasterize_svg_rgb(svg, &spec(), 280).unwrap();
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
        let image = rasterize_svg_rgb(svg.as_bytes(), &spec(), 70).unwrap();
        assert!(image.pixels().all(|pixel| pixel.0 == [255, 255, 255]));
    }

    #[test]
    fn garbage_is_unembeddable() {
        assert!(rasterize_svg_rgb(b"<svg", &spec(), 70).is_err());
    }
}
