//! The text import duplicate check on the cached corpus, in the same three steps as the overlap
//! query: [`SearchCorpusCache::prepare_import_duplicate_check`] takes `Arc`s under the cache lock,
//! the caller embeds the planned item texts with no lock held (the query embedding can wait
//! behind local generation), [`ImportDuplicateCheckJob::run`] scores unlocked, and
//! [`CorpusMembership::retain_in_import_duplicates`] drops any note that became gated meanwhile.

use std::sync::Arc;

use super::{CachedSearchEngine, CorpusMembership, SearchCorpusCache};
use crate::config::{ImportDuplicateCheckConfig, OverlapConfig};
use crate::embeddings::Embedding;
use crate::error::{CoreError, CoreResult};
use crate::search::import_duplicates::{
    import_duplicate_matches, notes_awaiting_embedding, plan_semantic_queries,
    ImportDuplicateCheckItem, ImportDuplicateCheckReport, ImportDuplicateItemResult,
    ImportDuplicateScoringInputs, ImportSemanticCoverage, SemanticQueryPlan,
};
use crate::search::shingles::ShingleIndex;
use crate::storage::Book;

pub struct ImportDuplicateCheckJob {
    snapshot: Arc<CachedSearchEngine>,
    shingles: Arc<ShingleIndex>,
    overlap_cfg: OverlapConfig,
    cfg: ImportDuplicateCheckConfig,
    items: Vec<ImportDuplicateCheckItem>,
}

/// Query embeddings for a job's planned items, and why the embedding stopped if it did.
#[derive(Debug, Default)]
pub struct ImportDuplicateQueryEmbeddings {
    /// Parallel to the job's items; `None` where nothing was planned or embedding stopped.
    pub embeddings: Vec<Option<Embedding>>,
    pub semantic_unavailable_reason: Option<String>,
}

impl ImportDuplicateCheckJob {
    /// Which item texts to embed before [`run`](Self::run).
    pub fn semantic_query_plan(&self) -> SemanticQueryPlan {
        plan_semantic_queries(&self.items, &self.cfg)
    }

    /// Score every item. `query_embeddings.embeddings` must be parallel to the items (shorter is
    /// read as "not embedded").
    pub fn run(
        &self,
        query_embeddings: ImportDuplicateQueryEmbeddings,
    ) -> ImportDuplicateCheckReport {
        let inputs = ImportDuplicateScoringInputs {
            corpus: self.snapshot.engine().semantic_corpus(),
            shingles: &self.shingles,
            overlap_cfg: &self.overlap_cfg,
            cfg: &self.cfg,
        };
        let plan = self.semantic_query_plan();
        let mut any_checked = false;
        let items = self
            .items
            .iter()
            .enumerate()
            .map(|(position, item)| {
                let query_embedding = query_embeddings
                    .embeddings
                    .get(position)
                    .and_then(Option::as_ref);
                let planned = plan.query_texts.get(position).is_some_and(Option::is_some);
                let semantic_coverage = match query_embedding {
                    Some(_) => ImportSemanticCoverage::Checked,
                    None if planned => ImportSemanticCoverage::Unavailable,
                    None if item.semantic_query_text(&self.cfg).is_none() => {
                        ImportSemanticCoverage::TooShort
                    }
                    None => ImportSemanticCoverage::PastLimit,
                };
                any_checked |= query_embedding.is_some();
                ImportDuplicateItemResult {
                    item_key: item.item_key.clone(),
                    matches: import_duplicate_matches(&inputs, item, query_embedding),
                    semantic_coverage,
                }
            })
            .collect();
        ImportDuplicateCheckReport {
            items,
            semantic_unavailable_reason: query_embeddings.semantic_unavailable_reason,
            notes_compared_by_wording_only: if any_checked {
                notes_awaiting_embedding(inputs.corpus)
            } else {
                0
            },
        }
    }
}

impl SearchCorpusCache {
    /// Refresh, then take what checking `items` against the book needs. Embed and run unlocked.
    pub fn prepare_import_duplicate_check(
        &self,
        book: &Book,
        items: Vec<ImportDuplicateCheckItem>,
    ) -> CoreResult<ImportDuplicateCheckJob> {
        let cfg = book.config.import_duplicates.clone();
        if items.len() > cfg.item_limit_per_request {
            return Err(CoreError::InvalidBook(format!(
                "asked to check {} import items at once; the limit is {}",
                items.len(),
                cfg.item_limit_per_request
            )));
        }
        let overlap_cfg = book.config.overlap.clone();
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let shingles = cached
            .overlap
            .ensure_shingles(snapshot.engine().semantic_corpus(), &overlap_cfg);
        Ok(ImportDuplicateCheckJob {
            snapshot,
            shingles,
            overlap_cfg,
            cfg,
            items,
        })
    }
}

impl CorpusMembership {
    /// After an unlocked job: drop every match whose note left the corpus (became gated).
    pub fn retain_in_import_duplicates(&self, report: &mut ImportDuplicateCheckReport) {
        for item in &mut report.items {
            item.matches
                .retain(|candidate| self.contains(&candidate.note_id));
        }
    }
}

#[cfg(test)]
#[path = "search_cache_import_duplicates_tests.rs"]
mod tests;
