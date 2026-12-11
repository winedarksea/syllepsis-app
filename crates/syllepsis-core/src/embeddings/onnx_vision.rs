//! The vision encoder session of a multimodal embedder (feature `onnx`): pixels in, one feature
//! row per image soft token out. Loaded through [`ModelSession::load`] so it follows the same
//! execution-provider policy and diagnostics as the text graph.

use std::path::Path;
use std::sync::Mutex;

use ort::session::Session;
use ort::value::Tensor;

use crate::embeddings::image_preprocess::PreparedImage;
use crate::error::{CoreError, CoreResult};
use crate::onnx::manifest::ModelManifest;
use crate::onnx::session::{map_ort_err, ModelSession};
use crate::onnx::session_tuning::OnnxSessionTuning;

/// Encoder output for one image: `rows × width` values, one row per image soft token.
pub(super) struct ImageFeatures {
    pub(super) rows: usize,
    pub(super) width: usize,
    pub(super) values: Vec<f32>,
}

/// Each patch position is an `(x, y)` pair.
const POSITION_COORDINATES: i64 = 2;

pub(super) struct VisionEncoderSession {
    session: Mutex<Session>,
    pixel_values_input_name: String,
    position_ids_input_name: String,
    output_name: String,
}

/// Input names of the EmbeddingGemma 2 / Gemma 4 vision encoder export.
const PIXEL_VALUES_INPUT_NAME: &str = "pixel_values";
const POSITION_IDS_INPUT_NAME: &str = "pixel_position_ids";

impl VisionEncoderSession {
    pub(super) fn load(
        graph_path: &Path,
        manifest: &ModelManifest,
        output_name: &str,
        session_tuning: &OnnxSessionTuning,
    ) -> CoreResult<VisionEncoderSession> {
        let loaded = ModelSession::load_tuned(graph_path, manifest, session_tuning)?;
        let inputs: Vec<&str> = loaded.session.inputs().iter().map(|i| i.name()).collect();
        for required in [PIXEL_VALUES_INPUT_NAME, POSITION_IDS_INPUT_NAME] {
            if !inputs.contains(&required) {
                return Err(CoreError::Model(format!(
                    "vision encoder lacks input {required}; has {inputs:?}"
                )));
            }
        }
        if !loaded
            .session
            .outputs()
            .iter()
            .any(|o| o.name() == output_name)
        {
            return Err(CoreError::Model(format!(
                "vision encoder lacks output {output_name}"
            )));
        }
        Ok(VisionEncoderSession {
            session: Mutex::new(loaded.session),
            pixel_values_input_name: PIXEL_VALUES_INPUT_NAME.to_string(),
            position_ids_input_name: POSITION_IDS_INPUT_NAME.to_string(),
            output_name: output_name.to_string(),
        })
    }

    /// Encode one image to exactly `image.num_soft_tokens` rows (any extra rows a graph might
    /// emit are sliced off).
    pub(super) fn encode(&self, image: PreparedImage) -> CoreResult<ImageFeatures> {
        if image.max_patches == 0 {
            return Err(CoreError::Model("prepared image has no patch slots".into()));
        }
        let patch_values = image.pixel_values.len() / image.max_patches;
        let pixel_values = Tensor::from_array((
            vec![1_i64, image.max_patches as i64, patch_values as i64],
            image.pixel_values,
        ))
        .map_err(map_ort_err)?;
        let position_ids = Tensor::from_array((
            vec![1_i64, image.max_patches as i64, POSITION_COORDINATES],
            image.position_ids,
        ))
        .map_err(map_ort_err)?;
        let mut session = self.session.lock().expect("vision session poisoned");
        let outputs = session
            .run(vec![
                (
                    std::borrow::Cow::from(self.pixel_values_input_name.as_str()),
                    ort::session::SessionInputValue::from(pixel_values),
                ),
                (
                    std::borrow::Cow::from(self.position_ids_input_name.as_str()),
                    ort::session::SessionInputValue::from(position_ids),
                ),
            ])
            .map_err(map_ort_err)?;
        let (shape, data) = outputs[self.output_name.as_str()]
            .try_extract_tensor::<f32>()
            .map_err(map_ort_err)?;
        let width = shape.last().copied().unwrap_or(0) as usize;
        let rows = if width == 0 { 0 } else { data.len() / width };
        if width == 0 || rows < image.num_soft_tokens {
            return Err(CoreError::Model(format!(
                "vision encoder returned {shape:?} for {} soft tokens",
                image.num_soft_tokens
            )));
        }
        Ok(ImageFeatures {
            rows: image.num_soft_tokens,
            width,
            values: data[..image.num_soft_tokens * width].to_vec(),
        })
    }
}
