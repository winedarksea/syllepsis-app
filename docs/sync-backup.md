# Sync & Backup

## Design Goals

- High-quality backups with cross-device sharing.
- Users connect their own cloud storage — the app does not provide its own hosting.
- One user to one knowledge store is the primary design target; sharing with others is a nice-to-have extra.

## Cloud Storage Providers

There are three main ways to do cloud sync here: git, file watching (no active management), and managed cloud sync.
Users could use both git and either file watching or a cloud drive for sync at the same time (or just one of the two, or neither). Generally the idea is git is used for public publishing (with gitignore to hide private notes) or for more formal "version" release cadences, while a cloud drive sync is for more real time sync, shared between devices.

Example configuration:
- **Google Drive**: full backup; anyone with Drive permissions can access (aimed at 1–2 people, some read-only).
- **GitHub**: public-facing publish of non-private notes (private notes excluded via gitignore). The GitHub repo is the public version of the book.
- **File Watching with File Sync and Share**: Users can chose to create a book in a folder that is already cloud managed (ie by Google Drive Desktop App, Apple Cloud, etc). In this case, we don't push or pull anything from the app, however we track with notify updates to the local folder, and use Loro to manage the conflicts, automatically cleaning them up. We will still have a UI view here that should track and show external updates and conflicts, so users can be aware of what is happening here.

Notes flagged **excluded from publish** (including via the **Private** preset; see [privacy-security.md](privacy-security.md)) are excluded from the GitHub publish but included in the Google Drive backup.

### PIN-locked notes in managed cloud sync

PIN-locked notes sync through managed cloud. Their body is ciphertext with nonces in the frontmatter, so they cannot use the Loro patch log. Instead, each change uploads the note's stored file exactly as it is on disk, as an immutable revision (`notes/{ulid}/whole/`). The decrypted body never leaves the device. The book's PIN keycheck (`_pinlock.json`, which holds no note content) syncs too, so a new device can open locked notes with the book PIN. Conflicts:
- **Both sides locked and both changed**: the newer edit (`updated` date) wins. The older version is kept on the device that resolved the conflict as `<note>.conflict-<hash>.md.txt`. To recover it, rename it back to `.md` once the live note is gone.
- **Locked on one side, plaintext on the other**: the locked version wins. The plaintext version goes to that device's sync trash (`_derived/sync-trash/`), so it is never re-uploaded.
- **Unlock**: the unlocking device uploads one plaintext revision. Other devices take it, with the body taken from the Loro log (so edits made after the unlock are kept), then the Loro log takes over again.
- **PIN set or changed separately on two devices** (keychecks differ): locked notes are not exchanged at all until this is resolved, and the user is told when the notebook is opened.
- **A revision whose bytes do not match its name** (for example an interrupted upload): nothing is written for that note, the rest of the book keeps syncing, and the device that uploaded it uploads it again.

Plaintext Loro patches uploaded before a note was locked stay in the cloud. This is acceptable because the threat model only requires the cloud to be safe at rest. Those patches are also the history an unlocking device rebuilds from. Compaction never snapshots a locked note.

### Deferred: `exclude_from_cloud_sync`

A fourth capability — opting a note out of the managed cloud sync entirely — is **not yet implemented**. The privacy split intentionally leaves cloud sync untouched: the legacy-`private` migration does **not** set any cloud-sync flag, so legacy private notes keep syncing exactly as they did before.

Full support needs both sync engines to become metadata-aware plus a cloud cleanup pass, neither of which exists today:

1. The **managed** `ManagedCloudSyncEngine` ([`sync/managed.rs`](../crates/syllepsis-core/src/sync/managed.rs)) could cheaply read per-note metadata on its upload loops, but the **path-based folder** `SyncEngine` ([`sync/engine.rs`](../crates/syllepsis-core/src/sync/engine.rs)) filters only by file-category and would still push the `.md`.
2. A note already uploaded and *then* flagged would leave stranded cloud patches / snapshots / manifest entries that mere upload-time filtering cannot delete — a cleanup pass would be required to retract already-synced state.

### Managed cloud OAuth application setup

Syllepsis uses OAuth authorization-code flow with PKCE. A user only chooses **Authorize**,
approves access in the provider's browser page, and returns to the app. Access and refresh tokens
are kept in one OS keychain item on desktop, and in the Android Keystore-backed encrypted vault on
Android, so they persist across launches. Reconnect repeats the same flow if access is revoked.
Disconnecting a provider deletes its tokens from the device and revokes the app's access at the
provider (for Google, the app's access is also listed at https://myaccount.google.com/permissions).
Files already synced stay in the user's own cloud account.

The Syllepsis project must register one public/native OAuth application with each provider. OAuth
client IDs identify the app and are safe to bundle. Put the registered client IDs in
`crates/syllepsis-tauri/oauth-client-ids.json`. This file is compiled into both `tauri dev` and
packaged builds. An empty `client_id` means the provider is not configured; OneDrive's is empty
today, so Connect reports it as not configured.

**Google Drive is the exception to "no client secret".** Its Desktop OAuth client rejects the token
exchange without a `client_secret`, so release builds bake the secret in at compile time from
`SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET` (the `GDRIVE_CLIENT_SECRET` CI secret, see
[release.md](release.md); the Android workflow sets the same variable). Dropbox and OneDrive use
PKCE only and carry no secret. The baked value is the lowest-precedence source: a runtime
`SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET` env var, or `google_drive.client_secret` in the gitignored
`crates/syllepsis-tauri/oauth-client-ids.local.json`, overrides it for development. The code
treats the secret as non-confidential because PKCE protects the flow.

The desktop app listens on these loopback callback URIs:

- Google Drive: `http://127.0.0.1:53682/oauth-callback`
- Dropbox: `http://127.0.0.1:53683/oauth-callback`
- OneDrive: `http://127.0.0.1:53684/oauth-callback`

Provider configuration:

- Google: enable the Google Drive API and create a Desktop app OAuth client. Google desktop
  clients accept loopback redirects without adding each URI in the console. The only Drive scope
  requested is `https://www.googleapis.com/auth/drive.file`, so the app sees only files it created.
- Google on Android: a separate Android-type OAuth client, matched by package name
  (`com.syllepsis.app`) and the signing certificate's SHA-1. Sign-in goes through Google Play
  services (`AuthorizationClient`), so the APK contains no client secret. The Android client must
  be in the same Google Cloud project as the desktop client, because `drive.file` grants are per
  project. The Play Console and per-certificate SHA-1 steps are in [play-release.md](play-release.md).
- Dropbox: create a scoped app with `files.content.read`, `files.content.write`, and
  `files.metadata.read`, enable PKCE, request offline access, and register the exact callback URI
  above.
- Microsoft: create a public mobile/desktop client, add delegated `Files.ReadWrite`, allow
  `offline_access`, and register the exact callback URI above.

Debug and release builds use separate keychain service names so development authorization cannot
overwrite a user's packaged-app tokens.

## CRDT for Real-Time Sync

Near-real-time saves and cloud syncs use a CRDT library. Candidates:
- [yjs / y-rs](https://github.com/yjs/yjs)
- [automerge / autosurgeon](https://github.com/automerge/autosurgeon)
- [Loro](https://github.com/loro-dev/loro)

**Note:** CRDT does not track binary files (images). Images use UUID-based sidecars so the app handles file moves correctly regardless of path changes.

### Phase 4 implementation (in place)

Built behind two seams mirroring the embeddings/LLM pattern (`crates/syllepsis-core/src/crdt`, `…/src/sync`):

- **`NoteCrdt` / `CrdtBackend`** — per-note convergent documents. Each note carries a CRDT **sidecar** at `_crdt/{ulid}.crdt` (keyed on the ulid so a retitle/move never orphans it). The sidecar — not the markdown — is the cross-device merge authority; markdown is the source of truth for *local* edits and is rendered from the merged sidecar.
  - **Default backend `lww`** (always compiled): a last-writer-wins register over the whole body, keyed by a hybrid logical clock `(wall_ms, counter, actor)`. A genuine CRDT (total-order `max` — commutative/associative/idempotent), correct for the primary one-user/many-devices target. Whole-body winner, not paragraph-level merge.
  - **Backend `loro`** (optional `loro` Cargo feature): the fine-grained text CRDT — concurrent edits to *different* regions of a note both survive.
- **`SyncProvider`** — the user-owned remote reduced to list/get/put/delete over book-relative paths. Default impl **`LocalFolderSync`** (a synced folder is exactly how the Drive/Dropbox desktop clients expose the cloud; revision = content sha256). Google Drive, Dropbox, and OneDrive are wired in the Tauri shell through OpenDAL (`commands/sync/`, see the OAuth section above). GitHub has no `SyncProvider` yet. The `implemented` flags in the core `provider_descriptors()` list predate that wiring and still mark Google Drive and GitHub unimplemented.
- **`SyncEngine`** — one pass: reconcile markdown→sidecars, fingerprint local + list remote, run a **pure planner** (`sync::plan`) over per-file state, then apply push/pull/**merge**/**conflict**/delete. Concurrent note bodies merge through their sidecars; non-mergeable files (categories, `_book.md`, …) get a deterministic `.conflict-{hash}` copy (winner = greater content hash, so both devices converge on the same pair). Per-device **`SyncState`** under `_sync/` (never synced) records last-synced fingerprints so an unchanged file is skipped — **infinite-write-loop prevention** is "skip when neither side changed".

Storage: `_crdt/` (sidecars) is synced but git-ignored; `_sync/` (per-device state + actor id) is local-only. Both are excluded from the note scan. Binary assets are tracked by UUID sidecars (`sync::assets`), not CRDT'd.

Known POC limitations: concurrent *frontmatter* (metadata) edits last-writer-win (only the body merges). OneDrive cannot connect until its client ID is filled in.

### Sync decisions (2026-12)

- **Categories and commentary are whole-file.** Only notes merge through a CRDT sidecar. `_categories/`, `_commentary/` and `_book.md` are exchanged as whole files, and concurrent edits produce a `.conflict-{hash}` copy. A commentary proposal merges into its note only through a sidecar that shares the proposal base's history.
- **`_packs/` syncs and is scrubbed on PIN lock.** Pack import manifests (baselines) travel with the book. Locking a note clears its snapshot and hash in every manifest and conflict copy, and each sync pass that brings in a manifest scrubs again. Git history and a cloud provider's file history still keep older versions.
- **`.git` and outbound symlinks are never synced.** `.git` (a directory or a worktree/submodule file, at any depth) is local-only in both directions. A book-side symlink whose target leaves the book is never followed, read or written through; it is reported in the pass's skipped paths, as is one that cannot be resolved (so an unplugged drive never reads as a mass deletion). A remote-folder symlink is followed, except into the book itself.
- **Everyday cloud sync does not carry `_crdt/`.** Cloud providers sync human-readable files (`SyncEngine::new_human_readable_remote`) and no CRDT sidecars. Folder sync (`LocalFolderSync`) does exchange sidecars.
- **Everyday cloud sync carries embedding records by default.** `sync.share_embeddings_via_cloud` (per book, synced in `_config.yaml`, default on) adds `_embeddings/{ulid}.svec` to the cloud exchange, so a phone that does not generate vectors still gets semantic search from a laptop that does. Records are regenerated, never merged (`sync/engine/embedding_scope.rs`, `embedding_conflict.rs`):
  - Concurrent records never make a conflict copy. Both devices rank them the same way (compatible with the book's model, then fresh for more of the note, then newer, then content hash), so an incompatible or staler incoming record never replaces a better local one. When neither is fresh, the better one is kept whole and the local worker regenerates it.
  - Only a winning local record is uploaded. A device that only downloads records never writes one back, and two devices that embed the same note converge after one round.
  - Records are applied after every note in a pass. They are outside the mass-deletion guard (a lost record costs a regeneration, not a note) and are unlinked, not moved to the sync trash.
  - Deleting a note deletes its record on the remote. Locking a note (or excluding it from search) purges its record locally and remotely: a record whose note is locked is never pushed or pulled. A record whose note is absent on a device is not adopted.
  - Turning the setting off stops the exchange: listings skip `_embeddings/` and records already on the remote are left there.
- **Live editing uses a per-session Loro peer id.** Peer ids derive from SHA-256 of (device actor, epoch, app-session nonce), so a sidecar restored from an older backup cannot reissue op ids an earlier session already published. A missing, unreadable or unrelated local sidecar adopts the trusted remote history instead of seeding an independent one.
- **Enter is a paragraph.** The editor writes a blank line for Enter and a single newline for Shift+Enter. Markdown soft breaks render as hard breaks (`<br>`) in the preview, standalone export and published site, so a single newline shows as a line break.
- **Mass-deletion guard.** A pass that would delete more than `sync.mass_deletion_guard.max_deletion_fraction_per_pass` (0.5) of the files on a side, or more than `deletions_always_allowed_per_pass` (2) unless that many files survive, is refused whole before any note is written. The refusal covers the pass's entire deletion set in both directions (local deletes when the remote lost files; remote deletes when the device did). The dialog's answers, Keep (restore every listed file) or Propagate (apply the deletions), carry a fingerprint of that set and apply only if the next pass recomputes the same one. A changed set is refused again, even if it is now under the limit.
- **The remote folder survives a notebook rename.** `_sync/cloud-provider.json` (`CloudProviderMarker`) records the remote folder per provider. It is resolved from the saved root, then by `book_id`, then computed from the name, so a rename never starts an empty copy beside the real one.
- **A changed sync folder with existing files is refused.** If the saved sync state was recorded against another remote root and both that folder and the book hold files, the pass is refused before anything is written (`SyncFolderChangedWithExistingFiles`), unless the folder is a copy of this notebook (same `book_id` in its `_book.md`). The user resolves it with Forget sync state, which makes the next pass a fresh first sync.

### Conflict Management
- Actively manage cloud conflict files: merge and delete (identified by UUID).
- Implement mitigations to prevent infinite write loops.

### Drawings and SVG
[Drawings/SVG](object-types.md#drawings) are text (XML), so unlike raster images they *can* be diffed and merged — but CRDT-tracking arbitrary SVG geometry is messy (verbose path data, structural reordering produces conflict noise) and the CRDT layer is tuned for the note-text model. The decision:

- **Geometry** (the SVG/drawing itself) is synced as a **file with a UUID sidecar**, like images — not in the live CRDT document. Because it is text, it still diffs cleanly at Git commit boundaries.
- **Overlay anchors** (which note/category links to which point or region, and the coordinates) live in note metadata and the worlds registry, which **are** CRDT-tracked. This keeps the merge-sensitive, small, structured data in the CRDT layer and the heavy geometry in file sync.
- **Picture/Drawing metadata** is canonical in the object's Markdown note. The unchanged raster or
  SVG payload and adjacent `.uuid` sidecar are ordinary file-synced assets, so changing a caption
  never rewrites the user's image binary.

Open door: because app-authored drawings have a structure the app controls, simple in-app drawings *could* later be CRDT-tracked; imported third-party SVGs stay file-synced. See [open-questions.md](open-questions.md).

## Git Integration

Git is a dependency but used differently from standard version control:
- **Commits** are more like official versions or releases — deliberate, meaningful snapshots.
- **Saves and cloud syncs** (e.g. to Drive) happen in near-real time, below the commit level.

Implemented in `app/git.rs` by shelling out to the installed `git` CLI, not via the `git2` crate.
Only **status** and **pull** are reachable in the app; init, commit and push are done in a terminal
(the core keeps privacy-checked commit and push paths, covered by tests, that the app does not
expose). Git is an external tool by design: failures surface with a hint so the user can finish in
a terminal. Git is not a `SyncProvider`, so it does not run near-real-time sync.

## Data Integrity & Testing

Users must be able to trust they will not lose insights. This requires:
- Good test coverage of sync and merge paths.
- Clear recovery workflows for corrupted or conflicting states.

See [platform-infra.md](platform-infra.md) for testing philosophy.
