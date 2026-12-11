use super::*;

fn at(secs: i64) -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(secs, 0).unwrap()
}

fn fingerprint(size: u64, modified_secs: i64) -> RemoteFingerprint {
    RemoteFingerprint {
        size,
        modified: Some(at(modified_secs)),
        etag: None,
    }
}

fn entry(revision: &str, secs: i64, deleted: bool) -> IndexEntry {
    IndexEntry {
        revision: revision.to_string(),
        remote_fingerprint: fingerprint(4, 1),
        updated_at: at(secs),
        deleted,
    }
}

fn fragment(author: &str, actor: &str, entries: &[(&str, IndexEntry)]) -> CloudIndexFragment {
    CloudIndexFragment::new(
        "book-1",
        actor,
        author,
        entries
            .iter()
            .map(|(p, e)| (p.to_string(), e.clone()))
            .collect(),
    )
}

fn listed(path: &str, remote_fingerprint: RemoteFingerprint) -> ListedRemoteFile {
    ListedRemoteFile {
        path: path.to_string(),
        remote_fingerprint,
    }
}

#[test]
fn merge_keeps_the_latest_entry_per_path() {
    let a = fragment(
        "alice",
        "actor-a",
        &[("note.md", entry("rev-old", 10, false))],
    );
    let b = fragment(
        "bob",
        "actor-b",
        &[("note.md", entry("rev-new", 20, false))],
    );
    let index = CloudIndex::merge([a, b]);
    let merged = index.live("note.md").unwrap();
    assert_eq!(merged.entry.revision, "rev-new");
    assert_eq!(merged.author, "bob");
    assert_eq!(merged.actor, "actor-b");
}

#[test]
fn merge_tombstone_wins_when_later() {
    let live = fragment("alice", "actor-a", &[("note.md", entry("rev", 10, false))]);
    let dead = fragment("bob", "actor-b", &[("note.md", entry("", 20, true))]);
    let index = CloudIndex::merge([live, dead]);
    // Present in the raw map but not "live".
    assert!(index.entries.contains_key("note.md"));
    assert!(index.live("note.md").is_none());
}

#[test]
fn merge_tie_break_is_deterministic_on_revision() {
    let a = fragment("alice", "actor-a", &[("note.md", entry("aaa", 10, false))]);
    let b = fragment("bob", "actor-b", &[("note.md", entry("zzz", 10, false))]);
    // Same timestamp; greater revision string wins, regardless of input order.
    let ab = CloudIndex::merge([a.clone(), b.clone()]);
    let ba = CloudIndex::merge([b, a]);
    assert_eq!(ab.live("note.md").unwrap().entry.revision, "zzz");
    assert_eq!(ba.live("note.md").unwrap().entry.revision, "zzz");
}

#[test]
fn build_remote_entries_uses_a_matching_index_entry_without_downloading() {
    let index = CloudIndex::merge([fragment(
        "alice",
        "actor-a",
        &[("note.md", entry("indexed-rev", 10, false))],
    )]);
    let mut fallbacks = 0;
    let entries = build_remote_entries(
        vec![listed("note.md", fingerprint(4, 1))],
        &index,
        &SyncState::default(),
        |_| {
            fallbacks += 1;
            Ok("hashed".to_string())
        },
    )
    .unwrap();
    assert_eq!(fallbacks, 0);
    assert_eq!(entries[0].revision, "indexed-rev");
    assert_eq!(entries[0].remote_fingerprint, fingerprint(4, 1));
}

#[test]
fn build_remote_entries_hashes_when_the_index_fingerprint_is_stale() {
    // Clock skew: the stale entry carries the *latest* `updated_at`, so it wins the merge; the
    // listed fingerprint still exposes it.
    let fresh = IndexEntry {
        remote_fingerprint: fingerprint(4, 50),
        ..entry("fresh-rev", 10, false)
    };
    let skewed_stale = entry("stale-rev", 9_999, false);
    let index = CloudIndex::merge([
        fragment("alice", "actor-a", &[("note.md", fresh)]),
        fragment("bob", "actor-b", &[("note.md", skewed_stale)]),
    ]);
    assert_eq!(index.live("note.md").unwrap().entry.revision, "stale-rev");
    let entries = build_remote_entries(
        vec![listed("note.md", fingerprint(4, 50))],
        &index,
        &SyncState::default(),
        |_| Ok("hashed".to_string()),
    )
    .unwrap();
    assert_eq!(entries[0].revision, "hashed");
}

#[test]
fn build_remote_entries_trusts_this_devices_state_while_its_fingerprint_matches() {
    let mut state = SyncState::new("p");
    state.mark_synced("note.md", "local", "state-rev", Some(fingerprint(4, 7)));
    let hash = |_: &str| Ok("hashed".to_string());
    let matching = build_remote_entries(
        vec![listed("note.md", fingerprint(4, 7))],
        &CloudIndex::default(),
        &state,
        hash,
    )
    .unwrap();
    assert_eq!(matching[0].revision, "state-rev");
    let moved = build_remote_entries(
        vec![listed("note.md", fingerprint(4, 8))],
        &CloudIndex::default(),
        &state,
        hash,
    )
    .unwrap();
    assert_eq!(moved[0].revision, "hashed");
}

#[test]
fn build_remote_entries_hashes_a_contradicted_listing_that_state_and_index_vouch_for() {
    let index = CloudIndex::merge([fragment(
        "alice",
        "actor-a",
        &[(
            "note.md",
            IndexEntry {
                remote_fingerprint: fingerprint(4, 7),
                ..entry("indexed-rev", 7, false)
            },
        )],
    )]);
    let mut state = SyncState::new("p");
    state.mark_synced("note.md", "local", "state-rev", Some(fingerprint(4, 7)));
    state
        .distrusted_listings
        .insert("note.md".into(), fingerprint(4, 7));
    let entries = build_remote_entries(
        vec![listed("note.md", fingerprint(4, 7))],
        &index,
        &state,
        |_| Ok("hashed".to_string()),
    )
    .unwrap();
    assert_eq!(entries[0].revision, "hashed");
}

#[test]
fn build_remote_entries_never_trusts_a_size_only_fingerprint() {
    let size_only = RemoteFingerprint {
        size: 4,
        modified: None,
        etag: None,
    };
    let mut state = SyncState::new("p");
    state.mark_synced("note.md", "local", "state-rev", Some(size_only.clone()));
    let entries = build_remote_entries(
        vec![listed("note.md", size_only)],
        &CloudIndex::default(),
        &state,
        |_| Ok("hashed".to_string()),
    )
    .unwrap();
    assert_eq!(entries[0].revision, "hashed");
}

#[test]
fn build_remote_entries_falls_back_when_unindexed_or_tombstoned() {
    let index = CloudIndex::merge([fragment(
        "alice",
        "actor-a",
        &[("gone.md", entry("", 10, true))],
    )]);
    let mut fallbacks = 0;
    let entries = build_remote_entries(
        vec![
            listed("fresh.md", fingerprint(4, 1)),
            listed("gone.md", fingerprint(4, 1)),
        ],
        &index,
        &SyncState::default(),
        |_| {
            fallbacks += 1;
            Ok("hashed".to_string())
        },
    )
    .unwrap();
    assert_eq!(fallbacks, 2);
    assert!(entries.iter().all(|e| e.revision == "hashed"));
}

#[test]
fn build_remote_listing_reports_unreadable_and_foreign_fragments() {
    let ours = serde_json::to_vec(&fragment("a", "x", &[])).unwrap();
    let mut foreign_fragment = fragment("b", "y", &[]);
    foreign_fragment.book_id = "another-book".into();
    let foreign = serde_json::to_vec(&foreign_fragment).unwrap();
    let files = vec![
        listed(
            &format!("{CLOUD_INDEX_DIR}/index-a-x.json"),
            fingerprint(1, 1),
        ),
        listed(
            &format!("{CLOUD_INDEX_DIR}/index-b-y.json"),
            fingerprint(1, 1),
        ),
        listed(
            &format!("{CLOUD_INDEX_DIR}/index-c-z.json"),
            fingerprint(1, 1),
        ),
        listed(
            &format!("{CLOUD_INDEX_DIR}/index-d-w.json"),
            fingerprint(1, 1),
        ),
    ];
    let state = SyncState::default();
    let request = RemoteListingRequest {
        book_id: "book-1",
        synced_state: &state,
        folder_racy_mtime_window: std::time::Duration::from_millis(
            crate::config::SyncConfig::default().folder_listing_racy_mtime_window_milliseconds,
        ),
        include_embedding_sidecars: true,
    };
    let listing = build_remote_listing(
        files,
        &request,
        |path| match path {
            p if p.ends_with("index-a-x.json") => Ok(ours.clone()),
            p if p.ends_with("index-b-y.json") => Ok(foreign.clone()),
            p if p.ends_with("index-c-z.json") => Ok(b"{ not json".to_vec()),
            _ => Err(crate::error::CoreError::Sync("network down".into())),
        },
        |_| panic!("index files are never hashed as user files"),
    )
    .unwrap();
    assert!(listing.entries.is_empty());
    let mut reported: Vec<&str> = listing
        .unreadable_index_fragments
        .iter()
        .map(|unreadable| unreadable.path.as_str())
        .collect();
    reported.sort();
    assert_eq!(
        reported,
        vec![
            "_sync_index/index-b-y.json",
            "_sync_index/index-c-z.json",
            "_sync_index/index-d-w.json"
        ]
    );
}

#[test]
fn fragment_path_is_filesystem_safe() {
    let path = fragment_path("Alice Smith", "actor/42");
    assert_eq!(path, "_sync_index/index-Alice_Smith-actor_42.json");
    assert!(is_cloud_index_path(&path));
}

#[test]
fn a_listing_without_embedding_records_in_scope_never_downloads_them() {
    // Sharing turned off: an unindexed record on the remote must not be downloaded every pass
    // just to hash it, since the engine would ignore it anyway.
    let state = SyncState::default();
    let request = RemoteListingRequest {
        book_id: "book-1",
        synced_state: &state,
        folder_racy_mtime_window: std::time::Duration::from_millis(
            crate::config::SyncConfig::default().folder_listing_racy_mtime_window_milliseconds,
        ),
        include_embedding_sidecars: false,
    };
    let files = vec![
        listed(
            "_embeddings/01ARZ3NDEKTSV4RRFFQ69G5FAV.svec",
            fingerprint(9, 1),
        ),
        listed("note.md", fingerprint(4, 1)),
    ];
    let mut hashed = Vec::new();
    let listing = build_remote_listing(
        files,
        &request,
        |_| Err(crate::error::CoreError::Sync("no fragments".into())),
        |path| {
            hashed.push(path.to_string());
            Ok("rev".to_string())
        },
    )
    .unwrap();
    assert_eq!(hashed, vec!["note.md".to_string()]);
    let paths: Vec<&str> = listing.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, vec!["note.md"]);
}
