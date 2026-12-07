//! Loro peer ids: which `u64` op-id space a replica writes under.
//!
//! Two kinds of peer:
//! - **Deterministic** ([`deterministic_peer_id`]): a pure function of `(actor, epoch)`. Used only
//!   to *seed* ops that every device must produce identically (a pack baseline) and to read a
//!   document's legacy/seed identity. Stable across builds and platforms (SHA-256, not
//!   `DefaultHasher`, whose output Rust does not promise to keep).
//! - **Live** ([`live_peer_id`]): `(actor, epoch, app session)`. Every local edit is written under
//!   it. The session nonce is minted once per app launch, so a sidecar restored from an older
//!   backup can never make this device reissue (peer, counter) ids it already used and published
//!   in an earlier session: those ids belong to a different session's peer.
//!
//! Version-vector cost: one new peer per app session that edits a given note (plus one per
//! reseed epoch). A peer entry is a few bytes in the snapshot, so even thousands of sessions keep
//! a note's sidecar small. Gap: within one session, restoring a sidecar older than edits made in
//! that same session can still reuse that session's ids (restores happen with the app closed in
//! practice).

use sha2::{Digest, Sha256};

use crate::crdt::ActorId;

/// Domain separator: a different scheme (or version) can never produce the same peers.
const PEER_ID_DOMAIN: &[u8] = b"syllepsis-loro-peer-v1\0";
/// Separates the actor bytes from the optional fields that follow.
const ACTOR_TERMINATOR: u8 = 0x00;
/// Tag preceding the little-endian document epoch.
const PEER_EPOCH_TAG: u8 = 0x01;
/// Tag preceding the little-endian app-session nonce.
const PEER_SESSION_TAG: u8 = 0x02;
/// Loro reserves `PeerID::MAX`; clearing the top bit keeps every id valid.
const PEER_ID_MASK: u64 = (1u64 << 63) - 1;

/// First 8 bytes (little-endian) of `SHA-256(domain ‖ actor ‖ 0x00 ‖ [0x01 ‖ epoch_le]
/// ‖ [0x02 ‖ session_le])`, masked to 63 bits.
fn peer_id_from_parts(actor: &ActorId, epoch: Option<i64>, session_nonce: Option<u64>) -> u64 {
    let mut hasher = Sha256::new();
    hasher.update(PEER_ID_DOMAIN);
    hasher.update(actor.as_str().as_bytes());
    hasher.update([ACTOR_TERMINATOR]);
    if let Some(epoch) = epoch {
        hasher.update([PEER_EPOCH_TAG]);
        hasher.update(epoch.to_le_bytes());
    }
    if let Some(session_nonce) = session_nonce {
        hasher.update([PEER_SESSION_TAG]);
        hasher.update(session_nonce.to_le_bytes());
    }
    let digest = hasher.finalize();
    let mut first_eight_bytes = [0u8; 8];
    first_eight_bytes.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first_eight_bytes) & PEER_ID_MASK
}

/// The peer seed ops are written under when every device must produce identical ops.
pub(super) fn deterministic_peer_id(actor: &ActorId, epoch: Option<i64>) -> u64 {
    peer_id_from_parts(actor, epoch, None)
}

/// The peer this app session's local edits are written under.
pub(super) fn live_peer_id(actor: &ActorId, epoch: Option<i64>) -> u64 {
    peer_id_from_parts(actor, epoch, Some(app_session_peer_nonce()))
}

/// Minted once per process (an app launch), from the ulid generator's random bits.
static APP_SESSION_PEER_NONCE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

fn app_session_peer_nonce() -> u64 {
    #[cfg(test)]
    if let Some(nonce) = TEST_SESSION_NONCE_OVERRIDE.with(std::cell::Cell::get) {
        return nonce;
    }
    *APP_SESSION_PEER_NONCE.get_or_init(|| ulid::Ulid::new().random() as u64)
}

#[cfg(test)]
thread_local! {
    /// Per test thread, so tests simulating a relaunch never affect each other.
    static TEST_SESSION_NONCE_OVERRIDE: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

/// Test-only: behave as a fresh app launch on this thread (a new session nonce).
#[cfg(test)]
pub(crate) fn simulate_app_relaunch_on_this_thread() {
    let nonce = ulid::Ulid::new().random() as u64;
    TEST_SESSION_NONCE_OVERRIDE.with(|cell| cell.set(Some(nonce)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pinned (cross-checked with an independent Python SHA-256): changing the derivation silently changes every device's seed op ids, so seeds from
    /// two builds would stop merging. Change this only with a new domain version.
    #[test]
    fn deterministic_peer_ids_match_the_pinned_vectors() {
        let actor = ActorId::new("01HZXSYLLEPSISPEERVECTOR00");
        assert_eq!(
            deterministic_peer_id(&actor, None),
            PINNED_PEER_WITHOUT_EPOCH
        );
        assert_eq!(
            deterministic_peer_id(&actor, Some(42)),
            PINNED_PEER_WITH_EPOCH_42
        );
    }

    const PINNED_PEER_WITHOUT_EPOCH: u64 = 7_816_304_299_776_147_760;
    const PINNED_PEER_WITH_EPOCH_42: u64 = 7_779_690_921_371_762_597;

    #[test]
    fn live_peer_differs_from_the_seed_peer_and_changes_on_relaunch() {
        let actor = ActorId::new("device-a");
        let first_session = live_peer_id(&actor, Some(7));
        assert_ne!(first_session, deterministic_peer_id(&actor, Some(7)));
        assert_eq!(
            first_session,
            live_peer_id(&actor, Some(7)),
            "stable within a session"
        );
        simulate_app_relaunch_on_this_thread();
        assert_ne!(first_session, live_peer_id(&actor, Some(7)));
    }
}
