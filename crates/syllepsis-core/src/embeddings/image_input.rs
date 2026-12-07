//! The image an embedder is asked to embed: its bytes, whether they are raster or SVG, and a
//! content hash that keys freshness (so identical bytes synced from another device never
//! re-embed).

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// PNG / JPEG / GIF / WebP, decoded by the `image` crate.
    Raster,
    /// An SVG document (drawings), rasterized before encoding.
    Svg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInput {
    pub bytes: Vec<u8>,
    pub kind: ImageKind,
    /// sha256 of `bytes`.
    pub content_sha256: [u8; 32],
}

impl ImageInput {
    pub fn from_bytes(bytes: Vec<u8>) -> ImageInput {
        let kind = if is_svg_bytes(&bytes) {
            ImageKind::Svg
        } else {
            ImageKind::Raster
        };
        let content_sha256 = Sha256::digest(&bytes).into();
        ImageInput {
            bytes,
            kind,
            content_sha256,
        }
    }
}

/// Whether bytes are an SVG document: no raster magic bytes, and an `<svg` tag somewhere (after
/// an XML prolog, comments or a doctype). Magic bytes win, so a photo whose metadata happens to
/// contain `<svg` stays a raster.
pub fn is_svg_bytes(bytes: &[u8]) -> bool {
    image::guess_format(bytes).is_err() && bytes.windows(4).any(|window| window == b"<svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_is_recognized_after_a_prolog_and_raster_is_not() {
        let svg = ImageInput::from_bytes(b"<?xml version=\"1.0\"?>\n<svg></svg>".to_vec());
        assert_eq!(svg.kind, ImageKind::Svg);
        let png = ImageInput::from_bytes(b"\x89PNG\r\n\x1a\n....".to_vec());
        assert_eq!(png.kind, ImageKind::Raster);
        assert_ne!(svg.content_sha256, png.content_sha256);
    }

    #[test]
    fn a_raster_whose_metadata_mentions_svg_stays_raster() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(2, 2, image::Rgb([0, 0, 0]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png.extend_from_slice(b"<svg trailing metadata>");
        assert_eq!(ImageInput::from_bytes(png).kind, ImageKind::Raster);
    }
}
