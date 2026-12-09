//! Grant generations for the process credential cache.
//!
//! A platform token fetch (Play Services) runs without any lock. If the user disconnects and
//! reconnects meanwhile, the fetch would otherwise cache the old grant's token over the new one.
//! Connect and disconnect bump the provider's generation; a fetch caches only if the generation
//! it read before starting is still current. The generation lock is held across the compare and
//! the cache write, so a bump cannot land between them.

use super::*;

pub(super) fn current_grant_generation(state: &AppState, provider: &str) -> u64 {
    state
        .cloud_sync_grant_generations
        .lock()
        .unwrap()
        .get(provider)
        .copied()
        .unwrap_or_default()
}

/// Returns the new generation, which the caller (a connect) uses for its own cache write.
pub(super) fn bump_grant_generation(state: &AppState, provider: &str) -> u64 {
    let mut generations = state.cloud_sync_grant_generations.lock().unwrap();
    let generation = generations.entry(provider.to_string()).or_default();
    *generation += 1;
    *generation
}

/// Cache `credentials` unless a connect or disconnect ran since `generation_at_fetch_start` was
/// read. Returns whether they were cached.
pub(super) fn cache_sync_credentials_if_grant_generation_is(
    state: &AppState,
    provider: &str,
    generation_at_fetch_start: u64,
    credentials: &CloudCredentials,
) -> bool {
    let generations = state.cloud_sync_grant_generations.lock().unwrap();
    let current = generations.get(provider).copied().unwrap_or_default();
    if current != generation_at_fetch_start {
        return false;
    }
    cache_sync_credentials(state, provider, credentials);
    true
}

/// Drop the cached credentials only if they still hold `access_token` under the same generation,
/// so a recovery never removes a token a reconnect just cached.
pub(super) fn remove_cached_access_token_if_grant_generation_is(
    state: &AppState,
    provider: &str,
    generation_at_fetch_start: u64,
    access_token: &str,
) {
    let generations = state.cloud_sync_grant_generations.lock().unwrap();
    if generations.get(provider).copied().unwrap_or_default() != generation_at_fetch_start {
        return;
    }
    let mut cache = state.cloud_sync_credentials.lock().unwrap();
    if cache
        .get(provider)
        .is_some_and(|cached| cached.access_token.as_deref() == Some(access_token))
    {
        cache.remove(provider);
    }
}
