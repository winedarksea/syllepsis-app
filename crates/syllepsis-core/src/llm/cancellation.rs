//! A shared flag that lets the desktop shell stop a running local generation. The decode loop
//! checks it between tokens, so a cancel (or a job timeout) frees the generation lane within one
//! decode step instead of after up to `max_new_tokens` tokens.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::CoreError;

/// Message of the error a cancelled generation returns, so callers can tell a cancel apart from
/// a model failure.
pub const LLM_GENERATION_CANCELLED_MESSAGE: &str = "generation was cancelled";

/// Cloning shares the flag. Never part of a serialized request: a cancel is session state.
#[derive(Debug, Clone, Default)]
pub struct LlmCancellationFlag(Arc<AtomicBool>);

impl LlmCancellationFlag {
    pub fn new() -> LlmCancellationFlag {
        LlmCancellationFlag::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// `Err` once cancelled, for `?` between units of work.
    pub fn check(&self) -> Result<(), CoreError> {
        if self.is_cancelled() {
            Err(CoreError::Llm(LLM_GENERATION_CANCELLED_MESSAGE.to_string()))
        } else {
            Ok(())
        }
    }
}

/// Two flags are equal when they are the same shared flag; the options and requests carrying one
/// keep their derived equality.
impl PartialEq for LlmCancellationFlag {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for LlmCancellationFlag {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancel_is_seen_through_every_clone() {
        let flag = LlmCancellationFlag::new();
        let shared = flag.clone();
        assert!(flag.check().is_ok());
        shared.cancel();
        assert!(flag.is_cancelled());
        assert!(flag.check().is_err());
        assert_eq!(flag, shared);
        assert_ne!(flag, LlmCancellationFlag::new());
    }
}
