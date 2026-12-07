//! Building a note's [`StoredPassageSet`], reusing vectors of passages whose text is unchanged.

use std::collections::HashMap;

use crate::config::PassageConfig;
use crate::embeddings::passages::segment_passages;
use crate::embeddings::provider::EmbeddingProvider;
use crate::embeddings::quantized::QuantizedEmbedding;
use crate::embeddings::sidecar_passages::{
    passage_body_hash, passage_text_hash, StoredPassage, StoredPassageSet,
};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;

/// Segment `note.body` and embed the passages. `previous` is the note's existing compatible set:
/// when it was cut from this very body it is returned as is, otherwise any passage whose text
/// hash still matches keeps its stored vector, so an edit re-embeds only the paragraphs it
/// touched. All new passages go to the provider in one call so it can batch them. `book_id` keys
/// the passage text hashes (see [`passage_text_hash`]).
pub fn build_passage_set(
    provider: &dyn EmbeddingProvider,
    note: &Note,
    cfg: &PassageConfig,
    book_id: &str,
    previous: Option<&StoredPassageSet>,
) -> CoreResult<StoredPassageSet> {
    let body_hash = passage_body_hash(&note.body, cfg);
    if let Some(previous) = previous.filter(|previous| previous.body_hash == body_hash) {
        return Ok(previous.clone());
    }
    let spans = segment_passages(&note.body, cfg);
    let reusable_vectors: HashMap<[u8; 32], &QuantizedEmbedding> = previous
        .map(|previous| {
            previous
                .passages
                .iter()
                .map(|passage| (passage.text_hash, &passage.vector))
                .collect()
        })
        .unwrap_or_default();
    let text_hashes: Vec<[u8; 32]> = spans
        .iter()
        .map(|span| passage_text_hash(book_id, &span.text))
        .collect();
    let texts_to_embed: Vec<&str> = spans
        .iter()
        .zip(&text_hashes)
        .filter(|(_, hash)| !reusable_vectors.contains_key(*hash))
        .map(|(span, _)| span.text.as_str())
        .collect();
    let mut new_vectors = provider.embed_passages(&texts_to_embed)?.into_iter();
    if new_vectors.len() != texts_to_embed.len() {
        return Err(CoreError::Model(format!(
            "embedding provider returned {} passage vectors for {} passages",
            new_vectors.len(),
            texts_to_embed.len()
        )));
    }
    let mut passages = Vec::with_capacity(spans.len());
    for (span, text_hash) in spans.iter().zip(text_hashes) {
        let vector = match reusable_vectors.get(&text_hash) {
            Some(stored) => (*stored).clone(),
            None => {
                let mut fresh = new_vectors.next().expect("count checked above");
                if fresh.len() != provider.dimensions() {
                    return Err(CoreError::Model(format!(
                        "passage vector has {} dimensions; expected {}",
                        fresh.len(),
                        provider.dimensions()
                    )));
                }
                fresh.normalize();
                QuantizedEmbedding::quantize(&fresh)
            }
        };
        passages.push(StoredPassage {
            byte_start: offset_u32(span.byte_start)?,
            byte_end: offset_u32(span.byte_end)?,
            text_hash,
            vector,
        });
    }
    Ok(StoredPassageSet {
        body_hash,
        passages,
    })
}

fn offset_u32(offset: usize) -> CoreResult<u32> {
    u32::try_from(offset)
        .map_err(|_| CoreError::Model("note body exceeds 4 GiB; passages cannot be stored".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::{Embedding, HashingEmbedder, ProviderInfo};
    use crate::model::ObjectType;
    use std::sync::Mutex;

    /// Records which passage texts were sent for embedding.
    struct RecordingProvider {
        inner: HashingEmbedder,
        embedded: Mutex<Vec<String>>,
    }

    impl ProviderInfo for RecordingProvider {
        fn name(&self) -> &str {
            "recording"
        }
    }

    impl EmbeddingProvider for RecordingProvider {
        fn dimensions(&self) -> usize {
            self.inner.dimensions()
        }
        fn embed(&self, text: &str) -> Embedding {
            self.inner.embed(text)
        }
        fn embed_passages(&self, passages: &[&str]) -> CoreResult<Vec<Embedding>> {
            let mut embedded = self.embedded.lock().unwrap();
            embedded.extend(passages.iter().map(|text| text.to_string()));
            Ok(passages.iter().map(|text| self.inner.embed(text)).collect())
        }
    }

    const TEST_BOOK_ID: &str = "test-book";

    #[test]
    fn text_hashes_are_keyed_by_book() {
        assert_ne!(
            passage_text_hash("book-a", "same paragraph"),
            passage_text_hash("book-b", "same paragraph")
        );
        assert_ne!(
            passage_text_hash("book-a", "same paragraph"),
            <[u8; 32]>::from(<sha2::Sha256 as sha2::Digest>::digest(b"same paragraph"))
        );
    }

    fn cfg() -> PassageConfig {
        PassageConfig {
            min_passage_words: 1,
            ..PassageConfig::default()
        }
    }

    #[test]
    fn an_edit_re_embeds_only_the_changed_passage() {
        let provider = RecordingProvider {
            inner: HashingEmbedder::new(32),
            embedded: Mutex::new(Vec::new()),
        };
        let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        note.body = "kitchen wiring\n\ngarden roses\n\nattic insulation".into();
        let first = build_passage_set(&provider, &note, &cfg(), TEST_BOOK_ID, None).unwrap();
        assert_eq!(first.passages.len(), 3);
        assert_eq!(provider.embedded.lock().unwrap().len(), 3);

        note.body = "kitchen wiring\n\ngarden tulips\n\nattic insulation".into();
        provider.embedded.lock().unwrap().clear();
        let second =
            build_passage_set(&provider, &note, &cfg(), TEST_BOOK_ID, Some(&first)).unwrap();
        assert_eq!(*provider.embedded.lock().unwrap(), vec!["garden tulips"]);
        assert_eq!(second.passages[0].vector, first.passages[0].vector);
        assert_eq!(second.passages[2].vector, first.passages[2].vector);

        provider.embedded.lock().unwrap().clear();
        let unchanged =
            build_passage_set(&provider, &note, &cfg(), TEST_BOOK_ID, Some(&second)).unwrap();
        assert_eq!(unchanged, second);
        assert!(provider.embedded.lock().unwrap().is_empty());
    }

    #[test]
    fn a_single_paragraph_body_gets_an_empty_set_with_its_hash() {
        let provider = HashingEmbedder::new(16);
        let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        note.body = "one short paragraph".into();
        let set = build_passage_set(&provider, &note, &cfg(), TEST_BOOK_ID, None).unwrap();
        assert!(set.passages.is_empty());
        assert_eq!(set.body_hash, passage_body_hash(&note.body, &cfg()));
    }
}
