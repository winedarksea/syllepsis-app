//! The image half of a multimodal embedder (feature `onnx`): preprocess, run the vision encoder,
//! then run the *text* graph over `<image>` placeholder tokens with the encoder's features fed to
//! its `image_features` input (the export's "Variant A"), and pool like any document.
//!
//! The encoder is loaded lazily on the first image — a book without pictures never pays its
//! memory — and warmed up then; it is dropped with the embedder when the worker unloads it.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;

use crate::config::ImageEmbeddingConfig;
use crate::embeddings::image_input::{ImageInput, ImageKind};
use crate::embeddings::image_preprocess::{
    decode_raster_rgb, patchify, prepare_rgb_image, PreparedImage, UnembeddableImage,
    VisionPreprocessorSpec,
};
use crate::embeddings::input::SpecialTokenLayout;
use crate::embeddings::onnx_vision::{ImageFeatures, VisionEncoderSession};
use crate::embeddings::provider::ImageEmbeddingOutcome;
use crate::embeddings::svg_raster::rasterize_svg_rgb;
use crate::embeddings::vector::Embedding;
use crate::error::{CoreError, CoreResult};
use crate::onnx::cache::ModelCache;
use crate::onnx::manifest::ModelManifest;
use crate::onnx::session_tuning::OnnxSessionTuning;

/// Image placeholder token ids from the model's `config.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) struct ImageTokenIds {
    pub(super) image_token_id: i64,
    pub(super) boi_token_id: i64,
    pub(super) eoi_token_id: i64,
}

pub(super) fn parse_image_token_ids(config_json: &str) -> CoreResult<ImageTokenIds> {
    serde_json::from_str(config_json)
        .map_err(|error| CoreError::Model(format!("config.json image token ids: {error}")))
}

/// `<bos> <boi> <image>×n <eoi> <eos>`: what the reference processor expands an image-only
/// input to (images take no prompt prefix).
pub(super) fn build_image_token_ids(
    soft_tokens: usize,
    ids: ImageTokenIds,
    special_tokens: &SpecialTokenLayout,
) -> Vec<i64> {
    let mut inner = Vec::with_capacity(soft_tokens + IMAGE_DELIMITER_TOKENS);
    inner.push(ids.boi_token_id);
    inner.extend(std::iter::repeat_n(ids.image_token_id, soft_tokens));
    inner.push(ids.eoi_token_id);
    special_tokens.wrap(&inner)
}

/// `<boi>` and `<eoi>` around the placeholders.
const IMAGE_DELIMITER_TOKENS: usize = 2;

pub(super) struct ImageEmbeddingPath {
    spec: VisionPreprocessorSpec,
    token_ids: ImageTokenIds,
    allowed_budgets: Vec<usize>,
    encoder_graph: PathBuf,
    encoder_output_name: String,
    features_input_name: String,
    manifest: ModelManifest,
    session_tuning: OnnxSessionTuning,
    encoder: OnceLock<VisionEncoderSession>,
    /// Held while the encoder loads, so concurrent first images load one session, not two.
    encoder_loading: Mutex<()>,
}

/// The one-off warm-up encode: a small mid-grey square at the smallest budget.
const WARMUP_SOFT_TOKEN_BUDGET: usize = 70;
const WARMUP_IMAGE_SIDE: u32 = 48;
const WARMUP_GREY_LEVEL: u8 = 128;

impl ImageEmbeddingPath {
    /// `None` for a text-only manifest. `text_media_inputs` are the text graph's media feature
    /// inputs, which must include the one the manifest names for image features.
    pub(super) fn from_manifest(
        cache: &ModelCache,
        manifest: &ModelManifest,
        text_media_inputs: &[(String, usize)],
        session_tuning: &OnnxSessionTuning,
    ) -> CoreResult<Option<ImageEmbeddingPath>> {
        let Some(vision) = &manifest.vision else {
            return Ok(None);
        };
        if !text_media_inputs
            .iter()
            .any(|(name, _)| *name == vision.image_features_input_name)
        {
            return Err(CoreError::Model(format!(
                "text graph lacks the {} input",
                vision.image_features_input_name
            )));
        }
        let missing = |what: &str| CoreError::Model(format!("multimodal manifest has no {what}"));
        let encoder = manifest
            .vision_encoder_file()
            .ok_or_else(|| missing("vision encoder"))?;
        let processor = manifest
            .processor_config_file()
            .ok_or_else(|| missing("processor_config.json"))?;
        let config = manifest
            .config_file()
            .ok_or_else(|| missing("config.json"))?;
        let spec = VisionPreprocessorSpec::from_processor_config(&std::fs::read_to_string(
            cache.file_path(manifest, processor),
        )?)
        .map_err(CoreError::Model)?;
        let token_ids =
            parse_image_token_ids(&std::fs::read_to_string(cache.file_path(manifest, config))?)?;
        Ok(Some(ImageEmbeddingPath {
            spec,
            token_ids,
            allowed_budgets: vision.allowed_soft_token_budgets.clone(),
            encoder_graph: cache.file_path(manifest, encoder),
            encoder_output_name: vision.vision_output_name.clone(),
            features_input_name: vision.image_features_input_name.clone(),
            manifest: manifest.clone(),
            session_tuning: *session_tuning,
            encoder: OnceLock::new(),
            encoder_loading: Mutex::new(()),
        }))
    }

    /// The text graph input that takes this path's feature rows.
    pub(super) fn features_input_name(&self) -> &str {
        &self.features_input_name
    }

    fn encoder(&self) -> CoreResult<&VisionEncoderSession> {
        if let Some(encoder) = self.encoder.get() {
            return Ok(encoder);
        }
        let _loading = self
            .encoder_loading
            .lock()
            .map_err(|_| CoreError::Model("vision encoder load lock poisoned".into()))?;
        if let Some(encoder) = self.encoder.get() {
            return Ok(encoder);
        }
        let encoder = VisionEncoderSession::load(
            &self.encoder_graph,
            &self.manifest,
            &self.encoder_output_name,
            &self.session_tuning,
        )?;
        let warmup = image::RgbImage::from_pixel(
            WARMUP_IMAGE_SIDE,
            WARMUP_IMAGE_SIDE,
            image::Rgb([WARMUP_GREY_LEVEL; 3]),
        );
        let prepared = prepare_rgb_image(&warmup, &self.spec, WARMUP_SOFT_TOKEN_BUDGET)
            .map_err(|error| CoreError::Model(error.0))?;
        encoder.encode(prepared)?;
        Ok(self.encoder.get_or_init(|| encoder))
    }

    fn prepare(
        &self,
        image: &ImageInput,
        config: &ImageEmbeddingConfig,
    ) -> Result<PreparedImage, UnembeddableImage> {
        let budget = config.soft_token_budget;
        match image.kind {
            ImageKind::Raster => prepare_rgb_image(
                &decode_raster_rgb(&image.bytes, config.max_decoded_megapixels)?,
                &self.spec,
                budget,
            ),
            ImageKind::Svg => patchify(
                &rasterize_svg_rgb(
                    &image.bytes,
                    &self.spec,
                    budget,
                    config.max_decoded_megapixels,
                )?,
                &self.spec,
                budget,
            ),
        }
    }

    /// Embed one image. `run_text_graph(token_ids, features)` runs the text graph with `features`
    /// as its image features and returns the pooled vector.
    pub(super) fn embed(
        &self,
        image: &ImageInput,
        config: &ImageEmbeddingConfig,
        special_tokens: &SpecialTokenLayout,
        run_text_graph: impl FnOnce(Vec<i64>, ImageFeatures) -> CoreResult<Embedding>,
    ) -> CoreResult<ImageEmbeddingOutcome> {
        if !self.allowed_budgets.contains(&config.soft_token_budget) {
            return Err(CoreError::Model(format!(
                "image budget {} is not one of {:?}",
                config.soft_token_budget, self.allowed_budgets
            )));
        }
        let prepared = match self.prepare(image, config) {
            Ok(prepared) => prepared,
            Err(UnembeddableImage(reason)) => {
                return Ok(ImageEmbeddingOutcome::Unembeddable(reason))
            }
        };
        let features = self.encoder()?.encode(prepared)?;
        let ids = build_image_token_ids(features.rows, self.token_ids, special_tokens);
        Ok(ImageEmbeddingOutcome::Embedded(run_text_graph(
            ids, features,
        )?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_tokens_are_framed_once_around_boi_placeholders_eoi() {
        let layout = SpecialTokenLayout {
            leading: vec![2],
            trailing: vec![1],
        };
        let ids = parse_image_token_ids(
            r#"{"image_token_id": 258880, "boi_token_id": 255999, "eoi_token_id": 258882, "other": 1}"#,
        )
        .unwrap();
        assert_eq!(
            build_image_token_ids(3, ids, &layout),
            vec![2, 255_999, 258_880, 258_880, 258_880, 258_882, 1]
        );
    }
}
