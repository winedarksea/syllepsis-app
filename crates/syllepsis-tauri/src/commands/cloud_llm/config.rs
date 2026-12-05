//! Operational limits for cloud LLM HTTP calls.

use std::time::Duration;

pub(super) const ANTHROPIC_MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
pub(super) const ANTHROPIC_MODELS_URL: &str = "https://api.anthropic.com/v1/models";
pub(super) const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Output-token cap sent to Anthropic. A reply that hits it is flagged `truncated`.
pub(super) const DEFAULT_MAX_TOKENS: u32 = 2048;
/// Model-list and connection-test requests: short, because the user is waiting on a spinner.
pub(super) const CONNECTION_TEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Generation requests: long replies from slow local servers can take minutes.
pub(super) const GENERATION_TIMEOUT: Duration = Duration::from_secs(120);
/// How long a fetched model list is served before it is refreshed.
pub(super) const MODEL_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Provider error bodies quoted in error messages are cut to this many characters.
pub(super) const ERROR_BODY_CHARACTER_LIMIT: usize = 500;
/// Redirect hops followed before a request is abandoned (matches reqwest's default).
pub(super) const MAX_REDIRECT_HOPS: usize = 10;
