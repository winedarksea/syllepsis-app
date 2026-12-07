//! Token-budget policy for canonical full-note embeddings, and the special-token frame a model's
//! tokenizer puts around every sequence.

use crate::error::{CoreError, CoreResult};

/// The special tokens a tokenizer's post-processor wraps around one sequence (EmbeddingGemma:
/// `<bos>` before, `<eos>` after). Learned once at load by comparing one encode with and without
/// special tokens, so a sequence assembled from separately tokenized pieces — a prompt prefix and
/// a truncated body, or image placeholders — gets exactly one frame, as a single encode would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecialTokenLayout {
    pub leading: Vec<i64>,
    pub trailing: Vec<i64>,
}

impl SpecialTokenLayout {
    /// `with_special` must be `without_special` plus a frame on either side.
    pub fn from_encodings(with_special: &[i64], without_special: &[i64]) -> CoreResult<Self> {
        let leading_len = with_special.len().saturating_sub(without_special.len());
        (0..=leading_len)
            .find(|start| with_special[*start..].starts_with(without_special))
            .map(|start| SpecialTokenLayout {
                leading: with_special[..start].to_vec(),
                trailing: with_special[start + without_special.len()..].to_vec(),
            })
            .ok_or_else(|| {
                CoreError::Model(
                    "tokenizer special tokens do not frame the plain encoding".to_string(),
                )
            })
    }

    /// Tokens left for content inside a `max_tokens` sequence once the frame is added.
    pub fn inner_budget(&self, max_tokens: usize) -> usize {
        max_tokens.saturating_sub(self.leading.len() + self.trailing.len())
    }

    pub fn wrap(&self, inner: &[i64]) -> Vec<i64> {
        let mut ids = Vec::with_capacity(self.leading.len() + inner.len() + self.trailing.len());
        ids.extend_from_slice(&self.leading);
        ids.extend_from_slice(inner);
        ids.extend_from_slice(&self.trailing);
        ids
    }
}

/// The prompt prefix (title) may take at most `1 / divisor` of the budget.
const PREFIX_MAX_BUDGET_DIVISOR: usize = 2;

/// Combine already-tokenized prompt/title overhead with content tokens while staying within the
/// model context. Long content keeps equal-sized beginning and ending windows.
pub fn fit_document_token_ids(
    mut prefix_ids: Vec<i64>,
    content_ids: &[i64],
    max_context_tokens: usize,
    preserve_ending: bool,
) -> Vec<i64> {
    // A huge title must not crowd the body out of the vector entirely.
    prefix_ids.truncate(max_context_tokens / PREFIX_MAX_BUDGET_DIVISOR);
    let remaining = max_context_tokens.saturating_sub(prefix_ids.len());
    if content_ids.len() <= remaining {
        prefix_ids.extend_from_slice(content_ids);
        return prefix_ids;
    }
    if !preserve_ending {
        prefix_ids.extend_from_slice(&content_ids[..remaining]);
        return prefix_ids;
    }
    let head = remaining / 2;
    let tail = remaining - head;
    prefix_ids.extend_from_slice(&content_ids[..head]);
    prefix_ids.extend_from_slice(&content_ids[content_ids.len() - tail..]);
    prefix_ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_token_frame_is_recovered_from_one_encode_pair() {
        let layout = SpecialTokenLayout::from_encodings(&[2, 10, 11, 1], &[10, 11]).unwrap();
        assert_eq!(layout.leading, vec![2]);
        assert_eq!(layout.trailing, vec![1]);
        assert_eq!(layout.inner_budget(8), 6);
        assert_eq!(layout.wrap(&[7, 8]), vec![2, 7, 8, 1]);
        assert!(SpecialTokenLayout::from_encodings(&[2, 9, 1], &[10]).is_err());
    }

    #[test]
    fn short_content_is_not_duplicated() {
        assert_eq!(
            fit_document_token_ids(vec![9], &[1, 2, 3], 8, true),
            vec![9, 1, 2, 3]
        );
    }

    #[test]
    fn long_content_keeps_beginning_and_end_within_limit() {
        let content = (0..20).collect::<Vec<_>>();
        let fitted = fit_document_token_ids(vec![99, 98], &content, 10, true);
        assert_eq!(fitted, vec![99, 98, 0, 1, 2, 3, 16, 17, 18, 19]);
        assert_eq!(fitted.len(), 10);
    }

    #[test]
    fn a_huge_title_leaves_half_the_budget_for_the_body() {
        assert_eq!(
            fit_document_token_ids(vec![1, 2, 3, 4, 5, 6], &[7, 8, 9, 10], 4, true),
            vec![1, 2, 7, 10]
        );
    }
}
