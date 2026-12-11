//! Peak-memory and timing probe for the embedder under different session tunings (WU2 of the
//! Android embedder plan; docs/android.md "Local embedder on small phones").
//!
//! Synthetic input only. Each tuning loads a fresh embedder, then runs the cases the worker runs
//! on a real book: a search query, a passage batch, full-note passes of growing length and one
//! image. Peak memory per case is the process's VmHWM after resetting it through
//! `/proc/self/clear_refs` (Linux and Android); elsewhere the memory fields stay `None` and only
//! timings are reported.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::OnnxEmbedder;
use crate::config::{EmbeddingConfig, ImageEmbeddingConfig};
use crate::embeddings::device_capability::EmbeddingDeviceCapability;
use crate::embeddings::image_input::ImageInput;
use crate::embeddings::provider::EmbeddingProvider;
use crate::error::{CoreError, CoreResult};
use crate::onnx::cache::ModelCache;
use crate::onnx::manifest::ModelManifest;
use crate::onnx::session_tuning::OnnxSessionTuning;

/// Words in one synthetic passage: the passage segmenter's typical paragraph.
const PASSAGE_WORDS: usize = 220;
/// Passages per batch, matching the default `passage_batch_size`.
const PASSAGE_BATCH: usize = 8;
const FULL_NOTE_TOKEN_LENGTHS: [usize; 3] = [512, 1_024, 2_048];
const QUERY_TEXT: &str =
    "notes about replacing the kitchen breaker panel and the electrician quote";
/// Side of the synthetic probe image; large enough to fill the 280-token budget.
const PROBE_IMAGE_SIDE: u32 = 768;
const PROBE_IMAGE_SOFT_TOKENS: usize = 280;
/// Writing this to `/proc/self/clear_refs` resets the peak RSS (VmHWM) to the current RSS.
const RESET_PEAK_RSS_COMMAND: &str = "5";
const KIBIBYTES_PER_MEBIBYTE: u64 = 1024;
const SYNTHETIC_VOCABULARY: [&str; 16] = [
    "garden", "breaker", "quote", "window", "travel", "recipe", "battery", "harbour", "ledger",
    "violin", "compost", "lantern", "meeting", "invoice", "glacier", "orchard",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingProbeCase {
    pub name: String,
    pub elapsed_ms: u64,
    /// Process peak RSS during this case alone.
    pub peak_rss_mb: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingProbeRun {
    pub tuning: OnnxSessionTuning,
    pub tuning_label: String,
    pub rss_before_load_mb: Option<u64>,
    pub load_ms: u64,
    pub peak_rss_during_load_mb: Option<u64>,
    pub cases: Vec<EmbeddingProbeCase>,
    pub load_error: Option<String>,
}

/// The tunings the spike compares when the caller names none.
pub fn default_probe_tunings() -> Vec<OnnxSessionTuning> {
    let tuned = |threads, arena, memory_pattern| OnnxSessionTuning {
        intra_op_threads: Some(threads),
        cpu_arena_enabled: arena,
        memory_pattern_enabled: memory_pattern,
    };
    vec![
        OnnxSessionTuning::default(),
        tuned(4, true, true),
        tuned(4, false, false),
        tuned(2, false, false),
        tuned(2, true, true),
    ]
}

/// Run every case under every tuning; the image case only when `embed_images` (the vision
/// encoder is installed). One failing case or load is recorded, not fatal.
pub fn run_embedding_memory_probe(
    cache: &ModelCache,
    manifest: &ModelManifest,
    tunings: &[OnnxSessionTuning],
    embed_images: bool,
) -> Vec<EmbeddingProbeRun> {
    tunings
        .iter()
        .map(|tuning| probe_one_tuning(cache, manifest, *tuning, embed_images))
        .collect()
}

fn probe_one_tuning(
    cache: &ModelCache,
    manifest: &ModelManifest,
    tuning: OnnxSessionTuning,
    embed_images: bool,
) -> EmbeddingProbeRun {
    let capability = EmbeddingDeviceCapability {
        session_tuning: tuning,
        embed_images,
        full_note_max_tokens: None,
    };
    let rss_before_load_mb = current_rss_mb();
    reset_peak_rss();
    let started = Instant::now();
    let loaded =
        OnnxEmbedder::load_for_device(cache, manifest, &EmbeddingConfig::default(), &capability);
    let load_ms = elapsed_ms(started);
    let peak_rss_during_load_mb = peak_rss_mb();
    let mut run = EmbeddingProbeRun {
        tuning,
        tuning_label: tuning.label(),
        rss_before_load_mb,
        load_ms,
        peak_rss_during_load_mb,
        cases: Vec::new(),
        load_error: None,
    };
    let embedder = match loaded {
        Ok(embedder) => embedder,
        Err(error) => {
            run.load_error = Some(error.to_string());
            return run;
        }
    };
    run.cases.push(measure("query", || {
        embedder.try_embed_query(QUERY_TEXT).map(|_| ())
    }));
    let passage = synthetic_words(PASSAGE_WORDS);
    let passages = vec![passage.as_str(); PASSAGE_BATCH];
    run.cases.push(measure("passages_8x220_words", || {
        embedder.embed_passages(&passages).map(|_| ())
    }));
    for tokens in FULL_NOTE_TOKEN_LENGTHS {
        run.cases
            .push(measure(&format!("full_note_{tokens}_tokens"), || {
                embed_exact_token_count(&embedder, tokens)
            }));
    }
    if embed_images {
        run.cases.push(measure("image_280_soft_tokens", || {
            embed_probe_image(&embedder)
        }));
    }
    run
}

/// A document pass of exactly `tokens` tokens (special tokens included), as a long note's
/// full-note vector cut to that budget would be.
fn embed_exact_token_count(embedder: &OnnxEmbedder, tokens: usize) -> CoreResult<()> {
    // Comfortably more words than tokens needed; the encoding is then cut to length.
    let text = synthetic_words(tokens * 2);
    let mut inner = embedder.tokenizer.encode(&text, false)?;
    inner.truncate(embedder.special_tokens.inner_budget(tokens));
    let ids = embedder.special_tokens.wrap(&inner);
    if ids.len() != tokens {
        return Err(CoreError::Model(format!(
            "probe built {} tokens, wanted {tokens}",
            ids.len()
        )));
    }
    embedder.run_ids(ids).map(|_| ())
}

fn embed_probe_image(embedder: &OnnxEmbedder) -> CoreResult<()> {
    let image = image::RgbImage::from_fn(PROBE_IMAGE_SIDE, PROBE_IMAGE_SIDE, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|error| CoreError::Model(format!("encode probe image: {error}")))?;
    let config = ImageEmbeddingConfig {
        soft_token_budget: PROBE_IMAGE_SOFT_TOKENS,
        ..ImageEmbeddingConfig::default()
    };
    embedder
        .embed_image(&ImageInput::from_bytes(png.into_inner()), &config)
        .map(|_| ())
}

fn measure(name: &str, case: impl FnOnce() -> CoreResult<()>) -> EmbeddingProbeCase {
    reset_peak_rss();
    let started = Instant::now();
    let result = case();
    EmbeddingProbeCase {
        name: name.to_string(),
        elapsed_ms: elapsed_ms(started),
        peak_rss_mb: peak_rss_mb(),
        error: result.err().map(|error| error.to_string()),
    }
}

fn synthetic_words(count: usize) -> String {
    (0..count)
        .map(|index| SYNTHETIC_VOCABULARY[(index * 7 + index / 3) % SYNTHETIC_VOCABULARY.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn reset_peak_rss() {
    let _ = std::fs::write("/proc/self/clear_refs", RESET_PEAK_RSS_COMMAND);
}

fn peak_rss_mb() -> Option<u64> {
    proc_status_field_mb("VmHWM:")
}

fn current_rss_mb() -> Option<u64> {
    proc_status_field_mb("VmRSS:")
}

/// A `/proc/self/status` line such as `VmHWM:   123456 kB`, in MiB.
fn proc_status_field_mb(field: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_status_kib(&status, field).map(|kib| kib / KIBIBYTES_PER_MEBIBYTE)
}

fn parse_status_kib(status: &str, field: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|value| value.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_fields_parse_in_kibibytes() {
        let status = "Name:\tapp\nVmHWM:\t  204800 kB\nVmRSS:\t  102400 kB\n";
        assert_eq!(parse_status_kib(status, "VmHWM:"), Some(204_800));
        assert_eq!(parse_status_kib(status, "VmRSS:"), Some(102_400));
        assert_eq!(parse_status_kib(status, "VmSwap:"), None);
    }

    #[test]
    fn synthetic_text_has_the_requested_word_count() {
        assert_eq!(synthetic_words(220).split(' ').count(), 220);
    }

    #[test]
    fn default_tunings_start_with_ort_defaults() {
        let tunings = default_probe_tunings();
        assert_eq!(tunings[0], OnnxSessionTuning::default());
        assert!(tunings.iter().any(|tuning| !tuning.cpu_arena_enabled));
    }
}
