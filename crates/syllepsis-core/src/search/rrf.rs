//! Reciprocal Rank Fusion: combining several rankings into one.
//!
//! Exact, BM25, and vector search each return their own ordering of notes on incomparable
//! scales (a BM25 score and a cosine similarity cannot be added directly). RRF sidesteps the
//! scale problem by using only **rank position**: a note's fused score is the sum over each
//! ranking of `1 / (k + rank)`. A note near the top of several lists rises; the constant `k`
//! (config `rrf_k`, default 60) damps the influence of the very top positions so one list
//! cannot wholly dominate. This is the same fusion FTS5+vector hybrid search uses.
//!
//! Each ranking also carries a weight that multiplies its contributions. Plain RRF treats every
//! list as equally trustworthy, but a keyword list can be long and noisy (any note sharing one
//! common word) while the vector list is ordered by meaning, so search weights the vector lane
//! up (config `rrf_vector_weight`).

use std::collections::HashMap;
use std::hash::Hash;

/// One input ranking for [`reciprocal_rank_fusion`]: ids best-first plus the multiplier on
/// every contribution this list makes.
#[derive(Debug, Clone)]
pub struct WeightedRanking<Id> {
    pub ids_best_first: Vec<Id>,
    pub weight: f32,
}

/// The fused-score contribution of one list position: `weight / (k + rank + 1)` for a
/// zero-based `rank`. Shared by fusion and the per-hit ranking signals so the two never drift.
pub fn rrf_contribution(zero_based_rank: usize, rrf_k: f32, weight: f32) -> f32 {
    weight / (rrf_k + zero_based_rank as f32 + 1.0)
}

/// Fuse several weighted rankings into one descending ranking of `(id, fused_score)`. Ids may
/// appear in any subset of the input rankings. Ties break by score then by first appearance,
/// giving a deterministic order.
pub fn reciprocal_rank_fusion<Id>(rankings: &[WeightedRanking<Id>], rrf_k: f32) -> Vec<(Id, f32)>
where
    Id: Clone + Eq + Hash,
{
    let mut scores: HashMap<Id, f32> = HashMap::new();
    let mut first_seen: HashMap<Id, usize> = HashMap::new();
    let mut order = 0usize;

    for ranking in rankings {
        for (rank, id) in ranking.ids_best_first.iter().enumerate() {
            let increment = rrf_contribution(rank, rrf_k, ranking.weight);
            match scores.get_mut(id) {
                Some(score) => *score += increment,
                None => {
                    scores.insert(id.clone(), increment);
                }
            }
            if !first_seen.contains_key(id) {
                first_seen.insert(id.clone(), order);
                order += 1;
            }
        }
    }

    let mut fused: Vec<(Id, f32)> = scores.into_iter().collect();
    fused.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| first_seen[&a.0].cmp(&first_seen[&b.0]))
    });
    fused
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SearchConfig;

    const EQUAL_WEIGHT: f32 = 1.0;

    fn equally_weighted(lists: Vec<Vec<&'static str>>) -> Vec<WeightedRanking<&'static str>> {
        lists
            .into_iter()
            .map(|ids_best_first| WeightedRanking {
                ids_best_first,
                weight: EQUAL_WEIGHT,
            })
            .collect()
    }

    fn default_k() -> f32 {
        SearchConfig::default().rrf_k
    }

    #[test]
    fn agreement_across_lists_wins() {
        // "b" is rank 0 in both lists; nothing else tops it in more than one.
        let lists = equally_weighted(vec![vec!["b", "a", "c"], vec!["b", "c", "a"]]);
        let fused = reciprocal_rank_fusion(&lists, default_k());
        assert_eq!(fused[0].0, "b");
    }

    #[test]
    fn an_id_in_one_list_still_appears() {
        let lists = equally_weighted(vec![vec!["a", "b"], vec!["c"]]);
        let fused = reciprocal_rank_fusion(&lists, default_k());
        let ids: Vec<&str> = fused.iter().map(|(id, _)| *id).collect();
        assert!(ids.contains(&"a") && ids.contains(&"b") && ids.contains(&"c"));
    }

    #[test]
    fn higher_rank_contributes_more() {
        // Same single list; the top item must outscore the rest.
        let lists = equally_weighted(vec![vec!["first", "second", "third"]]);
        let fused = reciprocal_rank_fusion(&lists, default_k());
        assert_eq!(fused[0].0, "first");
        assert!(fused[0].1 > fused[1].1);
    }

    #[test]
    fn empty_input_is_empty_output() {
        let lists: Vec<WeightedRanking<&str>> = vec![];
        assert!(reciprocal_rank_fusion(&lists, default_k()).is_empty());
    }

    #[test]
    fn equal_weights_tie_two_list_toppers_and_first_appearance_breaks_it() {
        let lists = equally_weighted(vec![vec!["keyword_top"], vec!["vector_top"]]);
        let fused = reciprocal_rank_fusion(&lists, default_k());
        assert_eq!(fused[0].1, fused[1].1);
        assert_eq!(fused[0].0, "keyword_top");
    }

    #[test]
    fn a_heavier_list_lifts_its_top_item_above_the_lighter_lists_top_item() {
        let lists = vec![
            WeightedRanking {
                ids_best_first: vec!["keyword_top"],
                weight: EQUAL_WEIGHT,
            },
            WeightedRanking {
                ids_best_first: vec!["vector_top"],
                weight: SearchConfig::default().rrf_vector_weight,
            },
        ];
        let fused = reciprocal_rank_fusion(&lists, default_k());
        assert_eq!(fused[0].0, "vector_top");
    }

    #[test]
    fn fused_score_is_the_weighted_sum_of_contributions() {
        let heavier_weight = 2.5;
        let lists = vec![
            WeightedRanking {
                ids_best_first: vec!["other", "shared"],
                weight: EQUAL_WEIGHT,
            },
            WeightedRanking {
                ids_best_first: vec!["shared"],
                weight: heavier_weight,
            },
        ];
        let k = default_k();
        let fused = reciprocal_rank_fusion(&lists, k);
        let shared_score = fused.iter().find(|(id, _)| *id == "shared").unwrap().1;
        let expected =
            rrf_contribution(1, k, EQUAL_WEIGHT) + rrf_contribution(0, k, heavier_weight);
        assert!((shared_score - expected).abs() < f32::EPSILON);
        assert!(
            (rrf_contribution(0, k, heavier_weight) - heavier_weight / (k + 1.0)).abs()
                < f32::EPSILON
        );
    }
}
