//! Resolving an embedder graph's input names and building the optional inputs some exports
//! declare (feature `onnx`).
//!
//! Exports differ in which inputs they take: EmbeddingGemma 2's text graph requires
//! `image_features` / `video_features` / `audio_features` even for text, older exports took
//! `position_ids`, `token_type_ids` or an (empty) KV cache. Names are resolved once at load
//! against what the graph reports, so a missing *required* input fails at load and an absent
//! optional one is simply not sent.

use ndarray::{Array2, Array4};
use ort::session::SessionInputValue;
use ort::value::{Outlet, Tensor};
use serde::Deserialize;

use crate::embeddings::onnx_vision::ImageFeatures;
use crate::error::{CoreError, CoreResult};
use crate::onnx::session::map_ort_err;

pub(super) fn outlet_names(outlets: &[Outlet]) -> Vec<String> {
    outlets
        .iter()
        .map(|outlet| outlet.name().to_string())
        .collect()
}

pub(super) fn required_name(
    names: &[String],
    candidates: &[&str],
    label: &str,
) -> CoreResult<String> {
    optional_name(names, candidates).ok_or_else(|| {
        CoreError::Model(format!(
            "missing {label}; tried {candidates:?}; available names: {names:?}"
        ))
    })
}

pub(super) fn optional_name(names: &[String], candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .find(|candidate| names.iter().any(|name| name == **candidate))
        .map(|candidate| (*candidate).to_string())
}

/// Feature inputs of a multimodal text graph that take one row per media soft token. Text-only
/// passes send each with zero rows.
pub(super) const MEDIA_FEATURE_INPUT_NAMES: [&str; 3] =
    ["image_features", "video_features", "audio_features"];

/// The media feature inputs this graph declares, with their row width (the text model's hidden
/// size, read from the graph so it cannot drift from the export).
pub(super) fn media_feature_inputs(outlets: &[Outlet]) -> CoreResult<Vec<(String, usize)>> {
    outlets
        .iter()
        .filter(|outlet| MEDIA_FEATURE_INPUT_NAMES.contains(&outlet.name()))
        .map(|outlet| {
            let width = outlet
                .dtype()
                .tensor_shape()
                .and_then(|shape| shape.last().copied())
                .filter(|width| *width > 0)
                .ok_or_else(|| {
                    CoreError::Model(format!(
                        "media input {} has no fixed feature width",
                        outlet.name()
                    ))
                })?;
            Ok((outlet.name().to_string(), width as usize))
        })
        .collect()
}

/// A `[rows, width]` f32 tensor. Zero rows go through ndarray because `ort` refuses zero-length
/// dims from a `(shape, Vec)` pair.
pub(super) fn feature_rows_tensor(
    rows: usize,
    width: usize,
    values: Vec<f32>,
) -> CoreResult<SessionInputValue<'static>> {
    let array = Array2::from_shape_vec((rows, width), values)
        .map_err(|error| CoreError::Model(format!("feature tensor shape: {error}")))?;
    Ok(Tensor::from_array(array).map_err(map_ort_err)?.into())
}

/// One tensor per media feature input: `image_features` fills the input named
/// `image_input_name` (its width must match the graph's), every other input gets zero rows.
pub(super) fn media_feature_tensors(
    media_inputs: &[(String, usize)],
    image_input_name: Option<&str>,
    image_features: Option<ImageFeatures>,
) -> CoreResult<Vec<(String, SessionInputValue<'static>)>> {
    let mut image_features = image_features;
    let mut tensors = Vec::with_capacity(media_inputs.len());
    for (name, width) in media_inputs {
        let is_image_input = image_input_name == Some(name.as_str());
        let (rows, values) = match image_features.take_if(|_| is_image_input) {
            Some(features) if features.width != *width => {
                return Err(CoreError::Model(format!(
                    "vision encoder rows are {} wide; the text graph takes {width}",
                    features.width
                )))
            }
            Some(features) => (features.rows, features.values),
            None => (0, Vec::new()),
        };
        tensors.push((name.clone(), feature_rows_tensor(rows, *width, values)?));
    }
    if image_features.is_some() {
        return Err(CoreError::Model(
            "image features given to a text graph without an image features input".into(),
        ));
    }
    Ok(tensors)
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct EmbeddingCacheConfig {
    pub(super) num_key_value_heads: usize,
    num_attention_heads: usize,
    hidden_size: usize,
    #[serde(default)]
    head_dim: Option<usize>,
}

impl EmbeddingCacheConfig {
    pub(super) fn head_dim(&self) -> usize {
        self.head_dim
            .unwrap_or_else(|| self.hidden_size / self.num_attention_heads.max(1))
    }

    /// One empty (zero-length) past key or value for a batch.
    pub(super) fn empty_cache(&self, batch: usize) -> CoreResult<SessionInputValue<'static>> {
        let empty = Array4::<f32>::zeros((batch, self.num_key_value_heads, 0, self.head_dim()));
        Ok(Tensor::from_array(empty).map_err(map_ort_err)?.into())
    }
}

pub(super) fn parse_embedding_cache_config(config_text: &str) -> CoreResult<EmbeddingCacheConfig> {
    serde_json::from_str(config_text)
        .map_err(|e| CoreError::Model(format!("config.json parse: {e}")))
}

pub(super) fn available_cache_names(
    names: &[String],
    key_patterns: &[&str],
    value_patterns: &[&str],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for layer in 0.. {
        let key_name = optional_pattern_name(names, key_patterns, layer);
        let value_name = optional_pattern_name(names, value_patterns, layer);
        match (key_name, value_name) {
            (Some(key_name), Some(value_name)) => out.push((key_name, value_name)),
            _ => break,
        }
    }
    out
}

fn optional_pattern_name(names: &[String], patterns: &[&str], layer: usize) -> Option<String> {
    patterns
        .iter()
        .map(|pattern| pattern.replace("{i}", &layer.to_string()))
        .find(|candidate| names.iter().any(|name| name == candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn first_present_candidate_wins_and_missing_required_names_list_what_exists() {
        let available = names(&["input_ids", "attention_mask"]);
        assert_eq!(
            optional_name(&available, &["ids", "input_ids"]).as_deref(),
            Some("input_ids")
        );
        let error = required_name(&available, &["pixel_values"], "pixels").unwrap_err();
        assert!(error.to_string().contains("attention_mask"), "{error}");
    }

    #[test]
    fn cache_names_stop_at_the_first_incomplete_layer() {
        let available = names(&[
            "past_key_values.0.key",
            "past_key_values.0.value",
            "past_key_values.1.key",
        ]);
        let pairs = available_cache_names(
            &available,
            &["past_key_values.{i}.key"],
            &["past_key_values.{i}.value"],
        );
        assert_eq!(pairs.len(), 1);
    }

    fn media_inputs() -> Vec<(String, usize)> {
        vec![("image_features".into(), 4), ("audio_features".into(), 4)]
    }

    fn features(rows: usize, width: usize) -> ImageFeatures {
        ImageFeatures {
            rows,
            width,
            values: vec![0.5; rows * width],
        }
    }

    #[test]
    fn image_rows_fill_only_the_named_input() {
        let tensors = media_feature_tensors(
            &media_inputs(),
            Some("image_features"),
            Some(features(3, 4)),
        )
        .unwrap();
        let shapes: Vec<_> = tensors
            .iter()
            .map(|(name, value)| (name.as_str(), value.shape().to_vec()))
            .collect();
        assert_eq!(
            shapes,
            vec![
                ("image_features", vec![3, 4]),
                ("audio_features", vec![0, 4])
            ]
        );
    }

    #[test]
    fn mismatched_widths_and_unclaimed_features_are_errors() {
        assert!(media_feature_tensors(
            &media_inputs(),
            Some("image_features"),
            Some(features(2, 8))
        )
        .is_err());
        assert!(media_feature_tensors(&media_inputs(), None, Some(features(1, 4))).is_err());
    }
}
