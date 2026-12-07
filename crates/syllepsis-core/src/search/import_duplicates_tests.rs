use super::*;
use crate::config::Config;
use crate::embeddings::{EmbeddingProvider, HashingEmbedder};
use crate::search::overlap_test_support::{body_of_paragraphs, embedded_corpus, test_note};
use crate::search::shingles::ShingleSettings;

struct Fixture {
    config: Config,
    corpus: SemanticCorpus,
    shingles: ShingleIndex,
}

impl Fixture {
    fn new() -> Fixture {
        let config = Config::default();
        let corpus = embedded_corpus(
            vec![
                test_note("Long", &body_of_paragraphs(0..30)),
                test_note("Elsewhere", &body_of_paragraphs(100..104)),
            ],
            &config,
        );
        let shingles = ShingleIndex::build(
            ShingleSettings::from_config(&config.overlap),
            corpus
                .notes()
                .iter()
                .map(|note| (note.id.ulid(), note.body.as_str())),
        );
        Fixture {
            config,
            corpus,
            shingles,
        }
    }

    fn inputs(&self) -> ImportDuplicateScoringInputs<'_> {
        ImportDuplicateScoringInputs {
            corpus: &self.corpus,
            shingles: &self.shingles,
            overlap_cfg: &self.config.overlap,
            cfg: &self.config.import_duplicates,
        }
    }

    fn query_embedding(&self, text: &str) -> Embedding {
        HashingEmbedder::new(self.config.embedding.dimensions).embed(text)
    }
}

fn item(title: &str, body: &str) -> ImportDuplicateCheckItem {
    ImportDuplicateCheckItem {
        item_key: "1:0".into(),
        title: title.into(),
        body: body.into(),
    }
}

#[test]
fn a_pasted_paragraph_of_a_long_note_is_reported_lexically_with_its_title() {
    let fixture = Fixture::new();
    let matches = import_duplicate_matches(
        &fixture.inputs(),
        &item("Pasted", &body_of_paragraphs([12, 13])),
        None,
    );
    assert_eq!(matches.len(), 1, "{matches:?}");
    assert_eq!(matches[0].title, "Long");
    assert_eq!(matches[0].lexical_containment, Some(1.0));
    assert_eq!(matches[0].semantic_similarity, None);
}

#[test]
fn the_semantic_signal_finds_one_paragraph_through_the_long_notes_passages() {
    let fixture = Fixture::new();
    // The long note's whole-body chunk is diluted by 29 other paragraphs; the passage vectors are
    // what bring the match over the threshold.
    let paragraph = body_of_paragraphs([7]);
    let query = fixture.query_embedding(&paragraph);
    let matches = import_duplicate_matches(&fixture.inputs(), &item("", &paragraph), Some(&query));
    let long = matches
        .iter()
        .find(|candidate| candidate.title == "Long")
        .expect("the long note holds the paragraph");
    assert!(long.semantic_similarity.unwrap() > 0.95, "{long:?}");
    assert!(matches
        .iter()
        .all(|candidate| candidate.title != "Elsewhere"));
}

#[test]
fn unrelated_text_matches_nothing() {
    let fixture = Fixture::new();
    let text = body_of_paragraphs(500..503);
    let query = fixture.query_embedding(&text);
    let matches = import_duplicate_matches(&fixture.inputs(), &item("New", &text), Some(&query));
    assert!(matches.is_empty(), "{matches:?}");
}

#[test]
fn short_items_skip_the_semantic_query() {
    let cfg = ImportDuplicateCheckConfig::default();
    assert_eq!(item("Heading only", "").semantic_query_text(&cfg), None);
    let long_body = body_of_paragraphs([3]);
    assert_eq!(
        item("Title", &long_body).semantic_query_text(&cfg),
        Some(format!("Title\n\n{long_body}"))
    );
}

#[test]
fn the_semantic_plan_stops_at_the_item_limit_and_counts_the_rest() {
    let cfg = ImportDuplicateCheckConfig {
        semantic_item_limit: 1,
        ..ImportDuplicateCheckConfig::default()
    };
    let long_body = body_of_paragraphs([3]);
    let items = vec![
        item("Short", ""),
        item("First", &long_body),
        item("Second", &long_body),
    ];
    let plan = plan_semantic_queries(&items, &cfg);
    assert_eq!(plan.query_texts.len(), 3);
    assert!(plan.query_texts[0].is_none());
    assert!(plan.query_texts[1].is_some());
    assert!(plan.query_texts[2].is_none());
    assert_eq!(plan.items_past_semantic_limit, 1);
}
