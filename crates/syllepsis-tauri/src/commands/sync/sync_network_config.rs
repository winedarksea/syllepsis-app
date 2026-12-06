//! Timing limits for sync passes, cloud storage requests, the OAuth loopback listener, and OAuth
//! token HTTP calls.

use std::time::Duration;

pub(super) struct SyncLockTimingConfig {
    /// How long a user-initiated sync ("Sync now", folder sync) waits for an in-flight pass to
    /// finish before reporting "already running". Long enough to cover a normal background pass,
    /// bounded so a hung pass cannot leave the UI spinning forever.
    pub(super) user_initiated_sync_max_wait_for_running_pass: Duration,
    /// Background passes (auto-sync, note-finished) never wait: an overlap is simply coalesced.
    pub(super) background_sync_max_wait_for_running_pass: Duration,
    pub(super) sync_lock_poll_interval: Duration,
}

pub(super) const SYNC_LOCK_TIMING: SyncLockTimingConfig = SyncLockTimingConfig {
    user_initiated_sync_max_wait_for_running_pass: Duration::from_secs(120),
    background_sync_max_wait_for_running_pass: Duration::ZERO,
    sync_lock_poll_interval: Duration::from_millis(100),
};

pub(super) struct OAuthNetworkTimingConfig {
    /// Token exchange/refresh run while sync holds `sync_lock`; without a bound a stalled
    /// connection would block every later sync for the rest of the session.
    pub(super) token_http_connect_timeout: Duration,
    pub(super) token_http_total_timeout: Duration,
    pub(super) callback_listener_poll_interval: Duration,
    /// Per-connection read bound on the loopback listener, so a stray idle connection cannot
    /// stall the wait for the real browser redirect for long.
    pub(super) callback_connection_read_timeout: Duration,
    /// How long a new connect attempt retries binding the fixed callback port while the previous
    /// attempt's listener notices its cancellation and unbinds (it polls every
    /// `callback_listener_poll_interval`).
    pub(super) callback_port_rebind_wait: Duration,
}

pub(super) const OAUTH_NETWORK_TIMING: OAuthNetworkTimingConfig = OAuthNetworkTimingConfig {
    token_http_connect_timeout: Duration::from_secs(10),
    token_http_total_timeout: Duration::from_secs(30),
    callback_listener_poll_interval: Duration::from_millis(50),
    callback_connection_read_timeout: Duration::from_secs(2),
    callback_port_rebind_wait: Duration::from_secs(2),
};

/// Bounds on every OpenDAL cloud request (Google Drive, Dropbox, OneDrive). Generous on purpose:
/// they exist to end a request that has stopped making progress, not to cut off a slow upload.
pub(super) struct OpenDalNetworkTimingConfig {
    /// Whole-operation bound for requests that move no file content (list page, stat, delete).
    pub(super) metadata_operation_timeout: Duration,
    /// Bound on each wait during a read or write: opening the transfer and every chunk after it. A
    /// transfer that keeps making progress never hits it, one stalled this long is abandoned.
    pub(super) transfer_stall_timeout: Duration,
}

pub(super) const OPENDAL_NETWORK_TIMING: OpenDalNetworkTimingConfig = OpenDalNetworkTimingConfig {
    metadata_operation_timeout: Duration::from_secs(60),
    transfer_stall_timeout: Duration::from_secs(120),
};
