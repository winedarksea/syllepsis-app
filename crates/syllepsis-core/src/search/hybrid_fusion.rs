//! Fusion of the three search lanes (exact, keyword, vector) shared by the in-memory
//! [`SearchEngine`](crate::search::SearchEngine) and the persisted
//! [`SqliteSearchIndex`](crate::search::SqliteSearchIndex), so both weight lanes identically and
//! report the same per-hit [`SearchRankingSignals`].

use std::collections::HashMap;

use crate::config::SearchConfig;
use crate::search::results::SearchRankingSignals;
use crate::search::rrf::{reciprocal_rank_fusion, rrf_contribution, WeightedRanking};

/// RRF weight of the exact and keyword lanes. It is the unit the configurable
/// `rrf_vector_weight` is measured against, so it is fixed rather than configured.
const LEXICAL_LANE_RRF_WEIGHT: f32 = 1.0;

/// Each lane's rank of a note, kept after fusion to explain every hit's score.
pub(crate) struct HybridLaneRanks {
    exact_ranks: HashMap<usize, usize>,
    keyword_ranks: HashMap<usize, usize>,
    vector_ranks: HashMap<usize, usize>,
    vector_cosines: HashMap<usize, f32>,
    rrf_k: f32,
    vector_weight: f32,
}

/// Fuse the lanes (note indices best-first; vector lane with its cosines) into
/// `(note_index, fused_score)` best-first, plus the ranks needed for per-hit signals.
pub(crate) fn fuse_hybrid_lanes(
    exact: Vec<usize>,
    keyword: Vec<usize>,
    vector_scored: Vec<(usize, f32)>,
    search_config: &SearchConfig,
) -> (Vec<(usize, f32)>, HybridLaneRanks) {
    let vector: Vec<usize> = vector_scored.iter().map(|(index, _)| *index).collect();
    let lane_ranks = HybridLaneRanks {
        exact_ranks: rank_map(&exact),
        keyword_ranks: rank_map(&keyword),
        vector_ranks: rank_map(&vector),
        vector_cosines: vector_scored.into_iter().collect(),
        rrf_k: search_config.rrf_k,
        vector_weight: search_config.rrf_vector_weight,
    };
    let rankings = [
        WeightedRanking {
            ids_best_first: exact,
            weight: LEXICAL_LANE_RRF_WEIGHT,
        },
        WeightedRanking {
            ids_best_first: keyword,
            weight: LEXICAL_LANE_RRF_WEIGHT,
        },
        WeightedRanking {
            ids_best_first: vector,
            weight: search_config.rrf_vector_weight,
        },
    ];
    let fused = reciprocal_rank_fusion(&rankings, search_config.rrf_k);
    (fused, lane_ranks)
}

impl HybridLaneRanks {
    /// Per-lane contributions to `total` (weights applied, so they sum to it).
    pub(crate) fn signals_for(&self, note_index: usize, total: f32) -> SearchRankingSignals {
        let contribution = |ranks: &HashMap<usize, usize>, weight: f32| {
            ranks
                .get(&note_index)
                .map(|rank| rrf_contribution(*rank, self.rrf_k, weight))
                .unwrap_or(0.0)
        };
        SearchRankingSignals {
            exact: contribution(&self.exact_ranks, LEXICAL_LANE_RRF_WEIGHT),
            bm25: contribution(&self.keyword_ranks, LEXICAL_LANE_RRF_WEIGHT),
            vector: contribution(&self.vector_ranks, self.vector_weight),
            total,
            vector_similarity: self.vector_cosines.get(&note_index).copied().unwrap_or(0.0),
        }
    }
}

fn rank_map(indices: &[usize]) -> HashMap<usize, usize> {
    indices
        .iter()
        .enumerate()
        .map(|(rank, index)| (*index, rank))
        .collect()
}
