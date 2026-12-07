//! EmbeddingGemma 2 against the golden fixtures from
//! `scripts/model-reference/embeddinggemma2_reference.py`: token ids, text and image vectors
//! (the reference's ORT vectors for the shipped quantization), the SVG path, an 8k document and
//! a cross-modal ranking. Ignored by default; run with
//! `SYLLEPSIS_MODEL_CACHE=<models dir> cargo test -p syllepsis-core --features onnx --test onnx_live_eg2 -- --ignored`.
#![cfg(feature = "onnx")]

use std::path::{Path, PathBuf};

use serde_json::Value;
use syllepsis_core::config::{EmbeddingConfig, ImageEmbeddingConfig};
use syllepsis_core::embeddings::image_input::ImageInput;
use syllepsis_core::embeddings::{
    Embedding, EmbeddingProvider, ImageEmbeddingOutcome, OnnxEmbedder,
};
use syllepsis_core::model::{Note, ObjectType};
use syllepsis_core::onnx::{builtin, ModelCache, EMBEDDINGGEMMA_ID};

/// The vectors must agree with the reference to this cosine (WU0 plan: > 0.999).
const GOLDEN_COSINE: f32 = 0.999;
/// The reference rasterizes the SVG at its intrinsic size and upscales the bitmap; we render
/// straight at the target size (crisper strokes), so only the same picture is required (0.963
/// measured).
const SVG_RENDER_PATH_COSINE: f32 = 0.95;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/embeddinggemma2")
}

fn fixtures() -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture_dir().join("fixtures.json")).unwrap())
        .unwrap()
}

fn embedder(max_document_tokens: usize) -> OnnxEmbedder {
    let root = std::env::var("SYLLEPSIS_MODEL_CACHE")
        .expect("set SYLLEPSIS_MODEL_CACHE to a models directory holding embeddinggemma-2");
    let cache = ModelCache::new(PathBuf::from(root));
    let manifest = builtin(EMBEDDINGGEMMA_ID).unwrap();
    assert!(
        cache.is_cached(&manifest),
        "embeddinggemma-2 is not fully cached"
    );
    let config = EmbeddingConfig {
        max_document_tokens,
        ..EmbeddingConfig::default()
    };
    OnnxEmbedder::load(&cache, &manifest, &config).unwrap()
}

fn golden(case: &Value) -> Embedding {
    Embedding::new(
        case["ort_q8_256"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap() as f32)
            .collect(),
    )
}

/// `title: X | text: Y` → (title, body), with `none` meaning untitled.
fn split_document(text: &str) -> (String, String) {
    let rest = text.strip_prefix("title: ").unwrap();
    let (title, body) = rest.split_once(" | text: ").unwrap();
    let title = if title == "none" { "" } else { title };
    (title.to_string(), body.to_string())
}

fn note(title: &str, body: &str) -> Note {
    let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
    note.body = body.to_string();
    note
}

fn embedded(outcome: ImageEmbeddingOutcome) -> Embedding {
    match outcome {
        ImageEmbeddingOutcome::Embedded(vector) => vector,
        ImageEmbeddingOutcome::Unembeddable(reason) => panic!("unembeddable: {reason}"),
    }
}

#[test]
#[ignore = "requires SYLLEPSIS_MODEL_CACHE with embeddinggemma-2"]
fn text_token_ids_and_vectors_match_the_reference() {
    let embedder = embedder(8_192);
    for case in fixtures()["text"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let Some(expected_ids) = case.get("token_ids") else {
            continue;
        };
        let vector = if let Some(query) = text.strip_prefix("task: search result | query: ") {
            embedder.try_embed_query(query).unwrap()
        } else {
            let (title, body) = split_document(text);
            let ids: Vec<i64> = expected_ids
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            assert_eq!(
                embedder.full_note_token_ids(&title, &body).unwrap(),
                ids,
                "{name}"
            );
            if body.trim().is_empty() {
                // An empty body embeds the summary (also empty) under the title: same prompt.
                embedder
                    .embed_full_note(&note(&title, ""))
                    .unwrap()
                    .unwrap()
            } else {
                embedder
                    .embed_full_note(&note(&title, &body))
                    .unwrap()
                    .unwrap()
            }
        };
        let cosine = vector.cosine_similarity(&golden(case));
        assert!(cosine > GOLDEN_COSINE, "{name}: cosine {cosine}");
    }
}

#[test]
#[ignore = "requires SYLLEPSIS_MODEL_CACHE with embeddinggemma-2"]
fn an_eight_thousand_token_document_embeds_within_the_context() {
    let embedder = embedder(8_192);
    let case = fixtures()["text"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "doc_9k")
        .unwrap()
        .clone();
    let (title, body) = split_document(case["text"].as_str().unwrap());
    let ids = embedder.full_note_token_ids(&title, &body).unwrap();
    assert_eq!(ids.len(), 8_192);
    assert_eq!(
        (ids[0], ids[ids.len() - 1]),
        (2, 1),
        "one <bos>…<eos> frame"
    );
    let started = std::time::Instant::now();
    let vector = embedder
        .embed_full_note(&note(&title, &body))
        .unwrap()
        .unwrap();
    eprintln!("8,192-token document embedded in {:?}", started.elapsed());
    assert!(vector.magnitude() > 0.99);
    // Head and tail of the document still describe it like the whole does.
    assert!(vector.cosine_similarity(&golden(&case)) > 0.9);
}

#[test]
#[ignore = "requires SYLLEPSIS_MODEL_CACHE with embeddinggemma-2"]
fn image_and_svg_vectors_match_the_reference() {
    let embedder = embedder(2_048);
    let config = ImageEmbeddingConfig::default();
    for case in fixtures()["images"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let bytes = std::fs::read(
            fixture_dir()
                .join("images")
                .join(case["source_file"].as_str().unwrap()),
        )
        .unwrap();
        let started = std::time::Instant::now();
        let vector = embedded(
            embedder
                .embed_image(&ImageInput::from_bytes(bytes), &config)
                .unwrap(),
        );
        let cosine = vector.cosine_similarity(&golden(case));
        eprintln!("{name}: cosine {cosine:.5} in {:?}", started.elapsed());
        let is_svg = case["source_file"].as_str().unwrap().ends_with(".svg");
        let floor = if is_svg {
            SVG_RENDER_PATH_COSINE
        } else {
            GOLDEN_COSINE
        };
        assert!(cosine > floor, "{name}: cosine {cosine}");
    }
}

#[test]
#[ignore = "requires SYLLEPSIS_MODEL_CACHE with embeddinggemma-2"]
fn a_caption_query_ranks_its_image_above_a_distractor() {
    let embedder = embedder(2_048);
    let config = ImageEmbeddingConfig::default();
    let image = |file: &str| {
        let bytes = std::fs::read(fixture_dir().join("images").join(file)).unwrap();
        embedded(
            embedder
                .embed_image(&ImageInput::from_bytes(bytes), &config)
                .unwrap(),
        )
    };
    let red_disc = image("red_disc_640x480.png");
    let stripes = image("blue_stripes_300x1200.png");
    let query = embedder.try_embed_query("a red circle").unwrap();
    assert!(query.cosine_similarity(&red_disc) > query.cosine_similarity(&stripes));
}

#[test]
#[ignore = "requires SYLLEPSIS_MODEL_CACHE with embeddinggemma-2"]
fn broken_images_are_unembeddable_not_errors() {
    let embedder = embedder(2_048);
    let outcome = embedder
        .embed_image(
            &ImageInput::from_bytes(b"\x89PNG\r\n\x1a\nbroken".to_vec()),
            &ImageEmbeddingConfig::default(),
        )
        .unwrap();
    assert!(matches!(outcome, ImageEmbeddingOutcome::Unembeddable(_)));
}
