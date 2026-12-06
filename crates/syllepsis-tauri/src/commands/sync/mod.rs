//! Sync commands: mounted-folder sync, git snapshots, file-watch observability, and managed cloud
//! patch-log sync.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use chrono::Utc;
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use syllepsis_core::app::git as git_app;
use syllepsis_core::app::sync as app;
use syllepsis_core::app::sync::SyncStatusDto;
use syllepsis_core::id::NoteId;
use syllepsis_core::markdown::split_frontmatter;
use syllepsis_core::storage::{layout, Book, BookMetadata, NoteStore};
use syllepsis_core::sync::{
    build_remote_listing, content_revision, fragment_path, latest_note_activity, list_activity,
    prune_activity, summarize_activity, CloudIndexFragment, DeleteOutcome, IndexEntry,
    ListedRemoteFile, ManagedCloudSyncEngine, ManagedObjectEntry, ManagedObjectStore,
    NoteSyncActivity, PutOutcome, RemoteExpectation, RemoteListing, RemoteListingRequest,
    SyncActivityEvent, SyncActivitySummary, SyncEngine, SyncProvider, SyncProviderDescriptor,
    SyncReport,
};

use crate::secrets::{KeyringVaultStore, SyncTokens, VaultStore};
use crate::state::{AppState, CachedCloudSyncCredentials, PendingOAuth};

const OAUTH_CALLBACK_PATH: &str = "/oauth-callback";
const OAUTH_CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
const OAUTH_CLIENT_IDS_LOCAL_FILE: &str = "oauth-client-ids.local.json";
const GOOGLE_DRIVE_CLIENT_SECRET_ENV_VAR: &str = "SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET";
const ACTIVITY_RETENTION_DAYS: i64 = 90;
const WATCH_ACTIVITY_DEBOUNCE: Duration = Duration::from_millis(750);
const MANAGED_CLOUD_AUTO_SYNC_INTERVAL: Duration = Duration::from_secs(15 * 60);
const MANAGED_CLOUD_STATE_FILE_PREFIX: &str = "managed-cloud-";
const MANAGED_CLOUD_STATE_FILE_SUFFIX: &str = ".json";
const CLOUD_SYNC_CONNECTION_MARKERS_FILE: &str = "cloud-sync-connected-providers.json";
const ACTIVE_CLOUD_PROVIDER_FILE: &str = "cloud-provider.json";
const ACCESS_TOKEN_REFRESH_SAFETY_WINDOW: Duration = Duration::from_secs(5 * 60);
const HUMAN_READABLE_CLOUD_ROOT: &str = "Syllepsis/";
const HUMAN_READABLE_BOOK_META_SUFFIX: &str = "_book.md";
const CLOUD_BOOK_LAYOUT_HUMAN_READABLE: &str = "human_readable";
const CLOUD_BOOK_LAYOUT_LEGACY_MANAGED: &str = "legacy_managed";

mod activity;
mod conditional_write;
mod credentials;
mod delete;
mod folder_naming;
mod folder_sync;
mod oauth;
mod oauth_callback_listener;
mod oauth_client_ids;
mod object_store;
mod open;
mod provider_state;
mod providers;
mod sync_lock;
mod sync_network_config;
mod upload;

pub use activity::*;
use credentials::*;
pub use delete::*;
use folder_naming::*;
pub use folder_sync::*;
pub use oauth::*;
use oauth_callback_listener::*;
use oauth_client_ids::*;
use object_store::*;
pub use open::*;
use provider_state::*;
pub use providers::*;
pub use sync_lock::*;
use sync_network_config::*;
pub use upload::*;

#[cfg(test)]
mod tests_activity;
#[cfg(test)]
mod tests_conditional_write;
#[cfg(test)]
mod tests_credentials;
#[cfg(test)]
mod tests_delete;
#[cfg(test)]
mod tests_folder_naming;
#[cfg(test)]
mod tests_folder_sync;
#[cfg(test)]
mod tests_oauth;
#[cfg(test)]
mod tests_object_store;
#[cfg(test)]
mod tests_open;
#[cfg(test)]
mod tests_provider_state;
#[cfg(test)]
mod tests_upload;
