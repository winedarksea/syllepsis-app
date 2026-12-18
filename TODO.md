# TODO
Test the merge, split, and fork note tools

Device storage vs app storage for the app (like Obsidian, able to choose with more permissions for the book)

Add basic OTel logging / telemetry option

Consider adding "aliases" to the metadata for the notes. (Note links key on the ULID, so there is no title resolver for aliases to plug into yet.)
stylistic_elements are not used

Graph
Future extension: have an option to drag to select notes, then run the "merge notes" tool to combine those notes.

Notebox badges: Orphan, Dusty and Evergreen are done (2026-12-10 wave; thresholds in `notebox_badges` config, no Settings panel yet). Still open: "Cluster Hub" badge, a note that your vector model identifies as the absolute semantic center of a massive cluster of other notes.


Stats view
Show stats that reward the user for making progress on adding and sorting notes. Maybe a new trending or pattern page. Like a fitness app, encouraging fitness. A "completeness" or build out statistic.

Embeddings need to be switchable. We will have only one bundled version, but we may update that in a year or two. Also if users select another (heavier or lighter) embedding model, it needs to regenerate all embeddings.
Future extension: see if we can get "generate summary" working on images too. (Image to Text LLM)

It's not clear the setting `Unload model after idle (seconds)` is worth it. It might actually be wasting compute to load and reload it (EmbeddingGemma 2 int8 measured about 0.6 GB RSS for short notes and 1.8 GB at the default 2,048-token budget; the vision encoder adds 0.7 GB at the default image budget). It should maybe only clean up on app exit? (The default is now 600 s, up from 30 s.)

Book view should maybe have a toggle for "show tree". Showing the tree would show for cateogries and notes any other side branches that don't fit the main flow (just showing title and summaries for these).

Tree view and recommended view that sorts in a 'proposed' book order (via embedding or possibly LLM) and then users can drag or confirm the sort to speed up note sorting

Privacy
"leave off managed cloud sync" (OpenDAL managed) capability — deferred, see [docs/sync-backup.md](docs/sync-backup.md#deferred-exclude_from_cloud_sync) for why (both sync engines need to become metadata-aware plus a cloud cleanup pass for already-synced notes).

Keychain prompts: tokens now live in one keychain item that is read once per session (`secrets.rs` vault cache). Check on a signed macOS build that sync no longer prompts at all after first setup; unsigned dev builds re-prompt after each rebuild.

Test knowledge pack import/export, and import of a new version of an existing knowledge pack

Boundary types are generated with ts-rs (`--features ts-bindings`, CI checks `frontend/src/generated`); the command-wrapper layer in `api.ts` is still hand-typed.

# GITHUB ACTIONS
These are the plan's explicit manual/secret steps:

cargo tauri signer generate → replace the REPLACE_WITH_TAURI_SIGNER_PUBLIC_KEY placeholder in tauri.conf.json and set TAURI_SIGNING_PRIVATE_KEY(_PASSWORD). ⚠️ createUpdaterArtifacts fails the build until this secret exists — that's the intended PR-2 gate, so don't tag until it's set. I deliberately did not generate your production release key.
Secrets (GDRIVE_CLIENT_SECRET, CLOUDFLARE_*, ANDROID_*) and the Cloudflare Pages project — external setup.
Android: the source-level cfg(target_os="android") gating of secrets.rs/onnx/extism paths and cargo tauri android init need the NDK and iterative compilation — captured step-by-step in docs/android.md.
PR 1 (Desktop CI + Website) — Required before first release tag:

GDRIVE_CLIENT_SECRET — Google Drive OAuth client secret (baked into binaries)
CLOUDFLARE_API_TOKEN — Cloudflare Pages API token (scoped: Cloudflare Pages: Edit)
CLOUDFLARE_ACCOUNT_ID — Your Cloudflare account ID
PR 2 (Auto-updater) — Required before this PR merges (else createUpdaterArtifacts fails the build):
4. TAURI_SIGNING_PRIVATE_KEY — from cargo tauri signer generate
5. TAURI_SIGNING_PRIVATE_KEY_PASSWORD — password for the key above

PR 3 (Android) — Required for Android builds:
6. ANDROID_KEYSTORE_BASE64 — base64-encoded .jks upload keystore
7. ANDROID_KEYSTORE_PASSWORD — keystore password
8. ANDROID_KEY_ALIAS — key alias (e.g., "upload")
9. ANDROID_KEY_PASSWORD — key password

Optional (Add when code-signing certs are ready):
10. APPLE_CERTIFICATE — macOS signing certificate (base64)
11. APPLE_CERTIFICATE_PASSWORD — certificate password
12. APPLE_SIGNING_IDENTITY — identity string
13. APPLE_ID — Apple ID email
14. APPLE_PASSWORD — Apple ID app-specific password
15. APPLE_TEAM_ID — Apple Team ID

keytool -genkeypair \
  -keystore upload-keystore.jks \
  -alias actions \
  -keyalg RSA -keysize 2048 \
  -validity 10000 \
  -storetype JKS

base64 -i ~/.tauri/upload-keystore.jks | pbcopy

Review the key: data storage. Make sure that everything is well design, so users on the first version shouldn't have much that needs to migrate to later versions


# EMBEDDINGGEMMA 2 FOLLOW-UPS (2026-12-07)

- **"Matched by image" badge:** search rows keep only the best part score; a `part_kind` column on the part rows (`sqlite_index.rs`) would let a result say it matched through its picture.
- **Padded batching:** the S4 spike found no padding leak, so passages of different token lengths could share one padded pass instead of exact-length groups (`onnx.rs::embed_passages`).
- **Inline images:** images embedded in note bodies are not embedded; only Picture and Drawing notes are.
- **Re-pointed asset ids:** a `.uuid`-only rewrite that moves an id to different bytes is not watched; the note re-embeds at the next stale sweep.
- **Android cleanup:** startup model provisioning differs by platform: desktop installs from the bundle, Android aarch64 runs the provisioning thread. Both remove the retired 300M cache at startup.
- **License:** the EmbeddingGemma 2 model card is tagged apache-2.0 but links the Gemma 4 license; confirm before shipping the bundle.
- **Excalidraw text:** `@font-face` text in drawings rasterizes in a fallback font (the SVG sandbox loads no web fonts).
- **Over 500 lines:** `storage/book.rs` (707) predates this work but grew.

# OPEN AFTER REVIEW FIXES (2026-12-05)
What is left of the 2026-12-04 and 2026-12-05 review findings after the fix waves, plus open items found while fixing. Paths are relative to `crates/syllepsis-core/src` (core), `crates/syllepsis-tauri/src` (tauri), or `frontend/src`.

## Critical: note loss or corruption
- (none open) Stale cloud-index fragments and unconditional puts were fixed by WU2 (2026-12-06): see the remote-precondition leftovers below.

## Sync: remote-precondition leftovers (WU2, 2026-12-06)
- **Drive, Dropbox, the local folder and large OneDrive uploads check before writing, not atomically** (tauri `commands/sync/conditional_write.rs`, core `sync/folder_remote_files.rs`). A remote write that lands in the window between the stat and the end of the write is still overwritten. Only OneDrive simple uploads (up to 4 MiB, `ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES`) enforce `If-Match` server-side. Larger ones are chunked by OpenDAL, which sends `If-Match` only when it creates the upload session, so they use stat-then-write. Deletes are stat-then-delete on every service.
- **Drive, Dropbox and local-folder receipts carry no fingerprint.** A stat after the write could report another writer's version. Files recorded by Skip (already matching on both sides) also get no fingerprint unless one was already recorded for that revision. The next pass learns the fingerprint: it downloads and hashes the file, then stats it again and learns only if the stat still reports the listed fingerprint (`sync/engine/fingerprint_learning.rs`). So each such file is fetched once more before index trust resumes.
- **Fingerprint binding assumes a provider's reads are not older than its own stat.** The post-download stat catches a file that changed between the listing and the download. It cannot catch a read that serves cached, older bytes while list and stat report the newer version. Pull (`engine/local_change_guard.rs`, the sidecar pull in `engine/file_primitives.rs`) still records the listed fingerprint with the listed revision without that confirming stat. Under stale reads it shares this exposure.
- **Tombstones are recorded only when the apply loop finishes** (`sync/engine.rs`: `deleted_remote` reaches `pending_index_tombstones` in `save_state_and_publish_index`). If a later action fails the pass, a remote delete that already happened publishes no tombstone. The next pass sees the path absent on both sides and forgets it, so no tombstone is ever published. Other devices still notice the delete from the listing, because the file is gone, so the cost is a fragment that lacks the tombstone, not a resurrected note.
- **The legacy `ManagedCloudSyncEngine` still does unconditional puts and deletes** (`sync/managed*.rs`). It is reached only from a legacy managed-cloud open (tauri `commands/open.rs:297`). Either port it to `put_if_remote_unchanged`/`delete_if_remote_unchanged` or retire it (see "Managed cloud sync only runs in..." below).
- **Drive and Dropbox fingerprints are size + modified time.** A same-size rewrite with the same timestamp (Dropbox `client_modified` has one-second precision) looks unchanged, both to the precondition and to index trust. Dropbox lists no content hash through OpenDAL 0.57; exposing `content_hash` would close this.
- **The in-memory OpenDAL service lists no metadata**, so tauri tests take expectations from `stat`; an end-to-end list-then-put test on a real service shape is missing.
- **A remote change between listing and download on Pull is not detected** (no conditional read); the next listing's fingerprint re-prices the file, so it converges a pass later.

## Sync: non-critical leftovers from the critical fixes (2026-12-05)
- **Sidecar lineage leftovers (WU8, 2026-12-07).** A missing, unreadable or unrelated local sidecar now adopts the trusted remote history (`sync/engine/sidecar_lineage.rs`), and local edits use a per-app-session Loro peer. Remaining: (1) with an unknown ancestor (the remote changed since the last sync) the local body becomes a conflict copy instead of a merge; (2) a *related* but stale sidecar (an older backup restored) whose remote also changed can re-insert text the remote already holds, so the merge may duplicate it (nothing is lost); (3) restoring a sidecar older than edits made in the *same* app session can still reuse that session's op ids (restores normally happen with the app closed); (4) the lineage check reads the remote note and sidecar once per locally changed note per pass.
- **Sync local-apply gate does not cover external writers.** Since WU1 (2026-12-06), every local write made by a sync pass re-hashes the file under the book mutex (`sync/engine/local_apply_gate.rs`, tauri `book_mutex_gate.rs`). External editors do not take that mutex, so an external edit that lands between the gated re-hash and the atomic rename can still be overwritten. The local-AI worker's own `Book` writes `_embeddings/` without the mutex, and the legacy `ManagedCloudSyncEngine` writes are ungated.

## Privacy and security
- **An unreadable category file blocks all git operations** (commit, status, push, pull) and site publish, because its privacy flags are unknown (`app/publish.rs` `categories_refusing_unreadable_files`, added 2026-12-05). This fails closed; the error now names the refused operation (2026-12-09). A pull could also be what repairs the file: a pull-only exemption needs a design.
- **The CSP (`tauri.conf.json`) blocks remote https images in notes and Excalidraw embeds.** Decide whether remote images should load (it widens the CSP) or stay blocked.
- **Sync can apply a remote lock-mode change directly**, which skips the local confirmation delay. Needs a design decision.

## Functional bugs
- **Pack "Duplicate" resolution never receives later pack updates.** Needs a design that maps pack ids to local ids.
- **Managed cloud sync only runs in `open_legacy_managed_cloud_book`.** Everyday sync uses the folder SyncEngine, so the whole-file exchange for locked notes only helps the legacy path. Decide whether to keep the legacy managed engine.
- **The managed sync manifest has no tombstones**, so purged notes come back (legacy managed engine only). The original item's "legacy cleanup deletes patches" half was refuted.
- **Whole-note cloud revisions are never pruned.** A head with the right size but corrupted bytes is skipped by other devices and never repaired automatically.
- **Locked or unparseable sync conflict losers are kept as verbatim `.conflict-*.md.txt` files** that need manual recovery. Plaintext losers of lock-state conflicts go to the sync trash and expire.
- **Assets purge (F3): notes locked before `locked_asset_refs` existed keep the orphan sweep disabled.** This is safe and is only logged.
- **The plugin `note_write` capability has no caller** (`PluginHost::run_import_with_note_writes` is unused). Previews are read-only.
- **Category body leftovers (WU1).** Pack export drops a category's body (a format change). A category body is not PIN-encrypted (same as its frontmatter). `Book.metadata` goes stale after an external `_book.md` edit until the next `save_metadata` (not reachable today).
- Re-initialising `gen/android` drops the `allowBackup` setting; re-apply it after any re-init.

## Release and CI
- **The release workflow is unverified until the first tag push** (`release.yml`): asset names, the draft-release asset download, the empty environment-name expression on branch dispatch, and Windows `--config` quoting. The user must create the GitHub `release` environment (secrets live there) before tagging.
- **The bundled LLM is pinned to HF revision `5cd5514`** (`onnx/builtin_models.rs`), which predates the upstream `tokenizer_config.json` change to the response template and `reasoning_content`. Archives are sha256-verified on extraction. Re-pin and re-verify the hashes if that change is wanted.
- **`ci.yml` is unverified until its first GitHub run** (the `bundled-models` needs and `frontend/dist`).

## UI follow-ups
- The managed sync report has no UI beyond the keycheck-conflict notice.
- **Lexical limits (WU4).** Shift+Enter inside a list item or heading splits it on reload. A paragraph starting or ending with a line break, whitespace at bold edges, and link text containing brackets don't round-trip exactly. A `#` or `-` typed after Shift+Enter re-imports as a block once the note is edited. Old `snake\_case` escapes are rewritten on the next edit of that block.
- The UnsortedQueue "Include private" test failed once under heavy machine load and passed on rerun, so it is timing-sensitive. `DraftWithAiButton.test.tsx` flakes about 1 run in 5.

# OPEN AFTER 2026-12-06 PLAN RUN
What the 2026-12-06 plan run (WU1-WU26) left open. Paths use the same prefixes as above. Items the run finished were removed from this list and from the 2026-12-05 list.

## Publish and export
- **Section fragments.** Single-file and per-chapter publish link to the note, not the section (`publish/links.rs:10-15`). That is deliberate, because heading ids get de-duplication suffixes. A fix needs a per-note heading-id map. Print styling was dropped from the review.

## Sync, git and packs
- **`_packs/` history keeps pre-lock baselines.** PIN lock clears the note's snapshot and hash in every manifest and conflict copy, import never records them for a locked note, and every sync pass that brings in a manifest or note scrubs again. A device that imported a pack before the lock reached it can sync its pre-lock snapshot back until that device's next pass scrubs it, and the remote keeps the stale copy until then. Git history and the cloud provider's file history keep old manifest versions (including the pre-lock snapshot). The legacy managed-cloud engine does not run the post-pass scrub.
- **Dismissal files may resurrect through sync conflicts** (`_review/duplicate_dismissals/`). Accepted risk, see below.
- **Git publish withholds all of `_review/`**, so git-synced books no longer carry duplicate dismissals.
- **Git exclusion refresh gaps (WU3).** Text import, drawing and image creation, category delete and every sync pass now refresh it, but only the open-time path has a test. `commit_merge`, `create_category` and placement still fail the command if the refresh errors after their writes are committed.

## Config
- **`read_config` never validates config on open.** This is systemic. Graph values are sanitized when used (`GraphConfig::sanitized`). Other sections are not.
- **No Settings UI for these config sections:** `notebox_badges` (thresholds and `enabled`), `book_render` (including `max_list_nesting_depth`), `graph`, `overlap`, `placement`, `import_duplicates`, `passages`, `external_change_watcher`, `first_embedding_debounce_seconds` (device policy), the `unify` routing slot, and the LLM local job timeout and input caps.
- **Untuned thresholds.** `search.related_minimum_similarity` (0.3) and the import `minimum_semantic_similarity` (0.85) are guesses. Tune both on a real book.

## Privacy and API
- **Free text and wikilinks can name hidden notes** in API bodies. The ids are filtered, the text is not. Needs a decision.
- **`create_commentary` refuses PIN-locked notes**, so the fact-check gate can't run on them, even though the other LLM tools work once unlocked (WU9).
- **Hidden and search-excluded notes can be sent to LLM tools**, including unify. This matches the existing tools, but confirm it.
- **Cloud LLM requests can't be cancelled mid-flight.** Cancel is only checked before the request is sent.

## Detection, related notes and overlap
- **A cold corpus build runs under the book lock** (API `related_notes`, and the carousel).
- **The first shingle index build runs under the cache lock.**
- **The first full overlap scan is unbenchmarked on a real book.** 5.1k notes took 0.3 s with the hashing embedder.
- **A document-frequency shift doesn't rescore unchanged pairs** (`search/overlap_scan.rs`).
- **Overlap positions are rebuilt on every change** (`sort/position_index.rs`).
- **The Diagnostics "awaiting" count is not live.** It refreshes on open, not on embed. It needs a cheap Rust-side count.
- **Rescans rebuild the whole corpus cache**, the graph cache drops on every notes change, and `embedding_coverage` is uncached.
- **`insert_note_after` reads every note** to find successors (`app/commands/placement.rs` ~66).

## Merge, split and placement
- **The split tail renders nested under the original as a list item** (render rule, `sort/book_render.rs`). Check that this is the intended reading.
- **Opening a link from a duplicate or related card confirms, and the preview is lost on navigate.** Needs a read-only peek.
- **The placement "All notes" picker** was replaced on 2026-12-12 by the Place in book dialog, whose targets come from `placement_targets` (in-book, privacy-gated notes only); the old picker issue is closed.

## Frontend, tests and code size
- **Files over 500 lines** (measured 2026-12-06):
  - Frontend (re-measured 2026-12-12): `views/SettingsView.tsx` (1978), `editor/Editor.tsx` (1654; autosave, find, focus mode, neighbours and banners moved out in the 2026-12-12 wave, the rest is still inline), `editor/DrawingEditor.tsx` (585), `views/StyleCardsView.tsx` (508), `views/text-import/TextImportView.tsx` (501). `views/SearchView.tsx` was split into `views/search/` (232).
  - Core: `app/text_import.rs` (794; split out `headings.rs`), `app/text_import/outline.rs` (666), `llm/onnx.rs` (724), `storage/book.rs` (707+), `llm/service.rs` (537 after the 2026-12-10 wave).
  - Tauri: `commands/book.rs` (575 after the 2026-12-10 wave).

## Accepted, kept as designed
- **Typing can be lost on a hard kill** within the 1.5 s autosave delay (app killed in the foreground; backgrounding saves first). Accepted 2026-12-09 (user): no draft journal, since per-keystroke persistence could slow typing.
- **Merge and split refuse locked sources.** Lock inheritance applies only with a delay of 0.
- **Passage embedding batches only equal-length inputs.** Padded batches drifted by about 1e-2.
- **Hidden-by-category notes have no search artifacts.** They are unsearchable even in hidden-mode search.
- **Publish ignores `hide_tagged_notes`.** This is consistent with decision 7 (hidden notes still publish).
- **Category-mean placement** for suggestions, and the missing count includes notes with no text.
- **Overlap banner refetches only on the note's own embed**, and passage numbering uses the raw body.
- **The dismissal resurrection risk** through sync conflicts (see above).

# OPEN AFTER THE 2026-12-07 HARDENING BRANCH
Items the serene-wall work units (WU1-WU16) left open. Paths use the same prefixes as above.

## Sync and deletion guard
- **Copied notebook folders share a `book_id`**, so they share one cloud folder (marker lookup by `book_id`), and the config `expected_book_id` check cannot tell them apart.
- **The legacy managed engine deletes without the guard**: `sync/managed_embeddings.rs` deletes are unguarded, and `delete_cloud_book_prefix` runs unconditionally after a pass.
- **Provider contract is undocumented:** a listing must reflect the provider's successful writes, otherwise the engine's recorded copy becomes `DeleteLocal` to the sync trash. Conflict copies now propagate deletions both ways; more copy tests wanted.
- **NFS-style attribute caching** can serve a stale mtime, size or inode in the folder change token (dev:inode:ctime plus the racy-mtime window, `sync/folder_remote_files.rs`), so a changed file may look unchanged for a while.
- **The share check for a restored sidecar is presence-only** (legacy peer ids can collide with a pre-WU8 peer).
- **A sync-owned directory (`_crdt/`) that is itself a symlink to outside the book** is not contained.

## Tables and notes
- **USER DECISION PENDING: locked tables.** Grid edits on a lifecycle- or PIN-locked table bypass the proposal flow, and a locked table's source-text drafts never resurface in the grid.
- **`update_note`'s no-op is unreachable when the slug drifts**, and clean saves do not stamp `markdown_version`. An unedited save still writes fix-ups (inline `#tag` not in categories, slug mismatch).


# OPEN AFTER THE 2026-12-11 UX REVIEW PASS

Branch `ux/review-pass-2026-12`. Done: one prose stylesheet for Book/Read/Edit, Focus layout default, phone shell (pinned drawer footer, header overflow menus), tokens/contrast, shared `.btn`/`.segmented`/`.list-row`, every modal on `Dialog` with discard-guarded close, toasts, `describeError`, `lib/formatDate`. Leftovers:

- Not migrated (flagged do-not-migrate): EditorHeader icon buttons and mode switcher, Toolbar/find bar, Sidebar buttons, graph camera controls, switches, `stats-tab` underline tabs, link-style buttons (would need `.btn--link`), chips.
- ~~Category rows put the date in the meta line while Notebox puts it on the title row.~~ Both use the shared `.list-row__meta-line` with the sorted field's date last (2026-12-12).
- style_todo.md items 4, 5 and 8 are partly open (Notebox wide-window width and sorted-field date, summary-field affordance, desktop toolbar overflow, locale/label casing, the rest of the z-index ladder).
- A03s final sweep (Stress Book): no overflow except the Stats tab strip, which scrolls; Android Back closes the page-header menu. PSS was 1.18 GB because the phone (USB = charging) was embedding 1,566 queued notes; JS heap 31 MB.

# OPEN AFTER THE 2026-12-10 FEATURE WAVE
- **Manual desktop checks not run yet (`cargo tauri dev`):**
  - drop a world-map pin, copy the token, paste it into a note's location, and confirm the note's pin lands there
  - pin dots read on a colorful image world
  - set a book cover emoji, publish, and check the favicon
  - edit the Summarize prompt, run it, then Restore default
  - open a note 8 times and see Evergreen; an unlinked, category-less note shows Orphan

  Book View's narrow contents drawer was checked headless only.
- **Open-time mass-deletion refusal:**
  - The picked remote folder is not remembered on a refusal, so with several cloud copies the dialog's retry can resolve to a different folder and be refused again. Nothing is deleted, because the answer is fingerprint-bound.
  - The Rust test stops at the open-time sync layer; the full open needs a mock `AppHandle`.
  - A refusal the user cancelled shows again on the next open of that book in the same session.
- **Book cover:**
  - A save adopts a `book_id` that a peer changed on disk.
- **LLM prompt overrides:**
  - `LlmService::generate` and `generate_with_model_ref` ignore overrides. They have no production callers today.

# OPEN AFTER THE 2026-12-09 TODO WAVE
- **Manual desktop checks not run yet:** single-file HTML export with an image note opened offline; site publish with a Picture note; a hidden category gone from Book View headings and pickers but reachable through the sidebar's "Show hidden" toggle; purging a trashed table note leaves no `.csv`.
- **Merge drafts:** saved drafts are dropped when a note is PIN-locked from the editor, when the merge dialog opens and finds a participant now locked (sync, pack import), and when Trash purges a note. Scheduled sweeps and removed books are covered only by the 14-day draft expiry.
- **Single-file export inlines images with no size cap**, so a book with large pictures makes a large HTML file (each image is now read once).
- **Self-hidden categories, open questions:** only the on-screen Book View drops their headings; the Markdown/HTML exports and the published site keep them, so no note is attributed to the wrong chapter (user, 2026-12-10). Pack export lists them, marked "(hidden)" (user, 2026-12-10). The Tasks view leaves hidden categories out of its filter chips and card tags (2026-12-13). A category under an unreadable parent also counts as hidden (`CategoryPrivacyFlags::hides_category`), so its heading drops from Book View and it leaves the pickers; `docs/privacy-security.md` does not describe the Book View and picker effects yet.
- **Git wrappers kept (user, 2026-12-10):** core `git_init`/`git_push`/`git_stage_commit` (`app/git.rs`) have no callers since the UI was removed in b4f2070, but they and the privacy-checked commit/push behind them (`git_stage_commit_with_bin`, `remote::git_push_with_bin`) stay for a future commit/push UI.

# Production to Android and MacOS

64-bit native binaries must support 16 KB memory page sizes
Mandatory Console Paperwork: Before you can even push to Closed Testing/Production, we will need:

A Privacy Policy URL and a completed Data Safety form (make sure you accurately disclose Google Drive data handling)[4][13].

Developer identity verification and your Trader status declaration (required in Play Console)[12][14].

Account deletion declaration: Only required if your app lets users create an account inside your app[13]. If users only connect their existing Google account locally to sync files without creating a separate account with you, you do not need an account-deletion portal.

Target Android 12 as a minimum, but our main support just needs to be Android 16 and Android 17

Publishing an Android app with a Google Drive integration in late 2026 involves clearing two separate gates: **Google Play Console** (getting the app into the store) and **Google Cloud / OAuth** (allowing regular users to connect their Google Drive).

### Part 2: Taking Google Drive + OpenDAL Into Production

If you currently have a single developer "account token" (an OAuth access or refresh token you generated while building), that token only authenticates *your* Google Drive. To let end users access their own Drives, you need to set up proper OAuth 2.0 in **Google Cloud Console** and pick your Drive scopes very carefully.

#### 1. Choose Your Drive OAuth Scope Carefully (The Biggest Landmine)
Google divides Drive permissions ("scopes") into **Non-sensitive**, **Sensitive**, and **Restricted**. Which scope you request will make or break your launch timeline and budget:

* **Non-Sensitive Scopes (Strongly Recommended):**
  * `https://www.googleapis.com/auth/drive.file` — Gives your app access **only** to files and folders that *your app created* or that the user explicitly selected/shared with your app.
  * `https://www.googleapis.com/auth/drive.appdata` — Gives your app a hidden, app-only configuration/data folder in the user's Drive.
  * **Why you want these:** They do **not** trigger Google's heavy restricted-scope security audit. Verification is much faster and free.
  * **OpenDAL note:** Check how your app uses OpenDAL's `gdrive` backend with `drive.file`. Under `drive.file`, your app cannot freely browse arbitrary existing folders in a user's Drive—it can only list/read/write inside folders *it* created (or files explicitly picked by the user via a picker). Test OpenDAL with `drive.file` before committing to your architecture.

* **Restricted Scopes (Avoid Unless Truly Essential):**
  * `https://www.googleapis.com/auth/drive` or `drive.readonly` — Grants access to *all* files in a user's Google Drive.
  * **The catch:**
    1. You must pass Google's **Restricted Scope Verification** (typically 4–6+ weeks, requiring a YouTube demo video of the OAuth consent flow, a privacy policy, and justification for why `drive.file` won't work—Google limits broad Drive scopes to narrow categories like backup/sync or productivity tools).
    2. **CASA Security Assessment:** If your app transmits or stores restricted Drive data (or tokens) on **any backend server you run**, Google requires an **annual third-party CASA security audit**, which typically costs **$500 to $4,500+ every year**. *(If your Android app is 100% client-side—talking directly from the user's phone to Google Drive with zero backend servers touching the data—you can generally avoid the paid CASA audit, though you still face the strict restricted-scope verification review.)*

#### 2. How to Authenticate End Users into OpenDAL on Android
OpenDAL's `gdrive` backend accepts either a short-lived `access_token`, or a `refresh_token` + `client_id` + `client_secret`.

* **Do NOT embed a `client_secret` in your Android app.** In Google Cloud Console (*APIs & Services → Credentials*), create an **Android** OAuth 2.0 Client ID (not a Web or Desktop client). Android OAuth clients don't use a client secret; instead, Google verifies your app using its **package name** and **SHA-1 signing certificate fingerprint**.
* **The Play App Signing SHA-1 Gotcha:** When you publish via Google Play, Google re-signs your app with its own key. You **must** grab the **App signing key certificate SHA-1** from Play Console (*Test and release → Setup → App signing*) and register an Android OAuth Client ID for it in Google Cloud Console (in addition to your debug/upload SHA-1). Otherwise, Google Drive login will work locally and silently fail for everyone who installs from the Play Store.
* **Recommended token flow (on-device):** Use Google Play Services' **`AuthorizationClient`** (`com.google.android.gms:play-services-auth`) on Android to request the Drive scope from the user's signed-in Google account. Play Services handles the native consent prompt and token caching/refreshing securely on the device, returning a valid `access_token` that you can pass directly into OpenDAL's `gdrive` `access_token` option (refreshing via `AuthorizationClient` whenever it expires).

#### 3. Moving Google Cloud OAuth from "Testing" to "Production"
In **Google Cloud Console → Google Auth Platform (OAuth consent screen)**:
1. **While in Closed Testing on Play Store:** Your OAuth consent screen is likely in **External / Testing** mode. In Testing mode, only up to 100 email addresses explicitly added to your **Test users** list can connect Google Drive, and any refresh tokens expire after **7 days**. *(Remember to add your 12+ Play Store closed testers' Gmail addresses to this list if you haven't published the OAuth screen yet!)*
2. **Going Live for Regular Users:**
   * Fill out your **Branding** details (app name, support email, privacy policy link, and authorized domain).
   * Declare your exact Drive scopes under **Data Access**.
   * Under **Audience**, change the Publishing Status from **Testing** to **In production**.
   * **Submit for OAuth App Verification** (required if you use sensitive/restricted scopes, or if you display a custom app logo/homepage on the consent screen). Until verification is approved, public users requesting sensitive/restricted scopes will hit a scary *"Google hasn't verified this app"* block screen and a 100-user cap.

---

### Suggested Order of Operations
1. **Lock down your Drive scope:** Verify whether `drive.file` or `drive.appdata` works with your OpenDAL `gdrive` logic. Avoiding full `drive` scope will save you weeks of review and potentially thousands of dollars in annual audits.
2. **Build for API 36 & 16 KB pages:** Ensure your `.aab` targets Android 16 (API 36) and that any native Rust/OpenDAL `.so` binaries are 16 KB page-aligned.
3. **Register your Play App Signing SHA-1:** Upload your first `.aab` to Closed Testing so Google Play generates your App Signing SHA-1, then add that SHA-1 to an Android OAuth Client ID in Google Cloud Console.
4. **Run the 14-day Closed Test & OAuth Verification in parallel:** Start your 12+ tester closed test (recruiting ~15–20 people) and submit your Google Cloud OAuth app for production/verification at the same time so you aren't waiting on them sequentially.

### Test on a lower resource phone (done 2026-12-07; procedure in docs/android.md)

Still open:
- [ ] **Content is slow to appear on a big book, though the UI no longer freezes.** Fixed
  2026-12-07: Book View is windowed, and the slow commands run on workers
  (`with_book_on_worker`/`run_on_worker` in `book_lock.rs`). Sync commands ran on the main
  thread, and on Android the WebView JS thread waits for each one. That includes waiting for the
  book lock while a scan holds it. A03s stress book: on the cold path (open the book, Notebox,
  Book View, open a note), no freeze is longer than 0.3 s; before, single freezes reached 10 s. On
  a tour of every view, no IPC call holds the JS thread longer than 31 ms; before, calls took up to
  8 s. Calls removed: the sidebar refresh is one `sidebar_summary` scan and is skipped after
  read-only views. The Notebox derives its count from `list_notes`. The picker no longer fetches
  categories (the workspace does). The editor refetches categories only when a save names a new
  one. Still open:
  - Time to content is bound by whole-book scans, which take the book lock one at a time
    (about 3–4 s each on the A03s; `open_book` about 10 s). Open book to Notebox: 15 s. Notebox
    to Book View: 9 s while the open's scans drain, 3.8 s when idle. A shared in-memory note
    snapshot, or fewer scans per view, would fix this. `book_view` also sends 6 MB (summary and
    body for every note).
  - Writes stay sync on purpose, because sync commands run in call order. A write issued while a
    worker scans still freezes until the scan ends. So do the remaining ~70 sync commands that
    take the book lock (mostly user actions).
- [x] **Note switching on a big book** (branch `perf/note-switch`, 2026-12-09). Whole-book scans
  are off the switch path:
  - Prev/Next reads a cached book order.
  - The editor's secondary panels load after the body shows.
  - Lists send body previews, and the last list is held while the editor is open.
  - `note_sync_activity` no longer rewrites its log.
  - The unused-category cleanup is deferred to a worker.

  A03s stress book (1,573 notes), debug builds, `node cdp.mjs switch --dom` (tap until the
  content shows), median of 10/5/5 reps, before → after:
  - Next in read mode: 5.08 s → 0.17 s.
  - Open from the Notebox: 0.72 s → 0.17 s.
  - Back to the Notebox: 9.28 s → 0.17 s.
  - Edit, then Next: 16.3 s → 0.18 s.

  Lock timing (`book lock timing over threshold` at debug level): no switch command waited on
  the book lock, and `get_note` took at most 85 ms, so the RwLock change is not needed. Waits of
  several seconds remain only while `open_book`'s scans drain.

  Behaviour change: saves no longer sweep categories left unused by deletes, merges or sync.
  Book open finds those, and a worker job deletes them.
- [ ] **Layout:** Stats and Packs boxes are slightly cramped at 384 px. Style Cards chips and
  Statistics tabs scroll sideways, which is intended.
- [x] **On-device embeddings on the A03s** (feat/embed-android, verified 2026-12-11): EmbeddingGemma 2
  runs on arm64 phones, text-only and charging-only below 5 GB RAM. The probe confirmed 4 threads
  with arena off and the 1000 MB floor; download, charger, hide and trim checks passed. Results
  are in docs/android.md ("Local embedder on small phones"). The A03s run added a 60 s keep-loaded
  window after a search: a load takes 12 s there, a query under 2 s. The local LLM stays
  desktop-only; the ML Kit (Gemini Nano) direction is undecided.
- [ ] **Phone embedding is slow on long notes:** about 4 minutes for an 8,000-token note on the
  A03s, while charging. A stress-size book (1,500 notes) would take hours on first embed unless
  Drive brings a laptop's vectors.
- [x] **Stats shows a raw block reason while the phone downloads the model**: now "Waiting for
  the model download" (2026-12-11b wave).
- [ ] **Memory-trim hook** (commit 27988ae): verified on the A03s 2026-12-11 (BACKGROUND trim
  while hidden released caches and models; the next search rebuilt them in 150 ms). Still to check:
  Play vitals P90 memory and the DEX size in App bundle explorer once data exists.
- [ ] **Policy note:** the Gemma 4 E2B memory floor (5,120 MB) also hides the local LLM on
  desktops with less than 5 GB of RAM.
- [ ] **Picked-image names (2026-12-11b wave, `syllepsis-picked-file` plugin):** the copy is named
  from the provider's `DISPLAY_NAME`, but the Android photo picker (the one the image import
  opens) reports its media id ("1000000011"), so those picks are still titled "Picked image".
  Real names need DocumentsUI (`ACTION_OPEN_DOCUMENT`, image/*) instead of the photo picker, a UX
  trade-off (the photo picker needs no storage permission and shows albums). Needs a decision.

# OPEN AFTER THE 2026-12-11b TODO WAVE
Search ranking (query stopwords, `rrf_vector_weight`), the Edit-mode pipe-table grid, core/tauri
small fixes, frontend polish and Android picked-image names are on main. Verified on the A03s:
"fixing a bike" ranks Bicycle maintenance first; table add/delete row and column round-trip to the
correct source; task lists show disabled checkboxes; launch-screen Settings asks before
discarding; Search Open is an icon at 384 px with no overflow. Leftovers:
- **In-book Settings drops unsaved drafts silently** when the user switches views: `Workspace.tsx`
  mounts `SettingsView` without `onDirtyChange`. The aggregate dirty flag also covers only
  `useSectionDraft` panels (not LLM defaults/prompts or API-key inputs).
- **Pipe-table grid:** a grid edit rewrites the table in normalized form (spacing, `:---`
  separators, cell newlines as `<br>`, ragged extra cells become real columns). The column
  alignment row (`---:`) is kept in the source but Read mode doesn't apply it (renderer or
  sanitizer drops `align`/`style`). On phones the at-cell buttons sit under the sticky editor
  toolbar after the keyboard opens, so they're easy to mis-tap. Table notes send 8 grid buttons
  to the compact tools bar; check that it wraps. Before a fix in this wave, the Editor remounted every
  decorator on every render (inline `ErrorBoundary`); other decorators (plugin blocks, cloze)
  may have shown focus loss too and are worth a quick recheck.
- **`retired_model_caches`** and other module gates were checked by code review only for
  non-aarch64 Android; no build for that target was run.

# OPEN AFTER THE 2026-12-12 CAPTURE → PLACE → REVIEW WAVE
Branch `ux/capture-place-review-2026-12`, merged to main (not pushed). Done:
- **Place in book.** One "Place in book" dialog (`frontend/src/placement/`) for the editor and the Notebox, with a preview, Remove from book with two scopes, and Place and next. Backend: `place_note`, `preview_note_placement`, `placement_targets`, `remove_note_from_book`, `preview_note_removal`. The unused `insert_note_after` command is removed.
- **Notebox redesign:** scope and sort in the header, a Filters dialog, and an action strip on each row.
- **Sort and rows:** the sort menu is shared and persists per view. Category view uses the same row layout.
- **Search:** the session survives Back, there are first-line titles and word-snapped snippets, one click opens a result in Read, and arrow keys move through results.
- **Book View:** the contents list is indented by depth and highlights the current chapter. Passages open in Read, and an empty book shows a starting point.
- **Sidebar:** category tree with counts; the Tools group can collapse.
- **Editor:** heading aligned to the writing column, quiet save status, a category combobox, and keyboard shortcuts (Cmd/Ctrl+N, Cmd/Ctrl+K, Cmd/Ctrl+S).
- **Triage loop:** Previous/Next follow the Notebox order when a note was opened from it.
- **New notes:** an untouched new note (text notes only) goes to Trash when you leave it, with Undo.

Checked in the mocked Playwright harness (27 checks × desktop/phone × light/dark). Not checked on the A03s or in the desktop app.

**Decisions made during the wave (change them if they are wrong):**
- **Moving a note** carries its own followers with it. The alternative is to move only this note.
- **Remove "this note and following"** stops at the next heading and leaves subsections alone. Hidden notes in that range stay in the book and are counted in the preview.
- **Editor saves (`update_note`) now keep the stored `prior`.** Only the placement, merge, split and import paths change position.
- **Placement commands no longer run** the cleanup of unused default categories.
- **Sidebar category counts** show even when badges are hidden.
- **Search:** with single-click open, the related-notes carousel follows only the keyboard highlight.
- **Notebox Add category** keeps the row visible until the scope, filters or sort change or the list refetches. A placed note leaves the Not-in-book list at once.
- **New-note cleanup** only applies when every part of the note still matches its creation snapshot. It covers `note` type only, never tables, drawings or pictures. Any save, dirty state, pending save or placement keeps the note.
- **"New note"** is written in sentence case everywhere.

**Leftovers:**
- **Place in book on a phone:** check the dialog and Place and next on the A03s, including whether the keyboard covers the target list.
- **New-note cleanup:**
  - In the background path (leaving by switching view, not by Back or Next), the Notebox can briefly show the discarded note if it re-reads before the trash write lands.
  - Snapshots live in memory only.
- **Triage loop:** each Previous/Next step makes one `get_note` call per candidate.
- **Place in book dialog without an editor session:** it does not register `expectOwnNoteUpdate`, so another open editor on that note reloads.
- **Flaky under full-suite load** (they pass alone): `SettingsView.staleConfig.test.tsx`, `LlmPromptsPanel.test.tsx`, `DraftWithAiButton`, `BookView.windowing.test.tsx` (once).
- **Core `insert_note_after`** stays, because split uses it.
- **Legacy `.list-row__meta`** is no longer used by any view (`list-row.css`); remove it after a check.


## LLM prompts and replies (2026-12-12 prompt-contracts run)
- Import coverage guard in the app is not built (decided): the prompt eval (`examples/llm_prompt_eval.rs`) checks that every source line lands in a note; the app does not.
- Generate from summary replaces the body without the model seeing it, and no review warning fires, so with auto-accept on, body-only clozes, tags, locations and code are dropped (the old body is archived on apply). Consider a review warning that blocks auto-accept when the note already has a body.
- Fact-check gate with the Loro backend: when the parent moved on, apply writes the CRDT merge of the proposal and the newer parent text, while the verdict covers only the proposal text. The extra text is the user's own, so this is low severity; decide whether a merged apply needs a new check.
- Anthropic effort/thinking settings and structured outputs for the import JSON are not used.
- Cloud output cap is 16000 tokens for every Anthropic model. A legacy model with a lower output limit would reject every request (HTTP 400); there is no per-model cap table.
- The OpenAI-compatible request sends no `max_tokens`, so a local server without its own default can run until the 300 s timeout (pre-existing).
- Import chunk size has no upper bound in the panel: a chunk whose reply needs most of the 16000 tokens can hit the 300 s timeout, and then fails with the timeout message, not the "use a smaller chunk" advice.
- Note text goes into the user turn verbatim, so a note containing `</note_body>` closes the tag early. Accepted: the proposal/review flow is the safety boundary.
- A local gate check holds the proposal's plaintext in the local queue from job start to lane pickup; a relock in between still lets the local model run, but the store step refuses.
- The fact-check gate can only check body proposals (`for_proposal_id` is sent for body proposals only, as before), so a Summarize or category proposal on a gated note can never pass. Add a summary/categories check path if those should be applicable on gated notes.
- `ApplyCommentaryOptions.fact_check_passed` lets a caller bypass the gate (pre-existing; the panel sends false).


# OPEN AFTER THE 2026-12-13 UX WAVE (protect, find, track, source)
Branch `ux/review-wave-2026-12-13`, merged to main (not pushed). Plan: `~/.claude/plans/async-bouncing-island-of-c76f3c59-e2e6-4ffe-b410-3264f6ad0ff3.md`; ledger next to it.

**Built:**
- Import that keeps its draft and resumes after a failure, with import batches and review progress, plus Import as source with page ranges.
- Search passages with "n of m" landing, NotePeek and the reading trail, note links (`syllepsis://note/<id>#slug`) and backlinks.
- Tasks view (List and Board), completion dates, Finish with follow-up, and the completion log.
- Notebox scopes (Recent, To place, Uncategorized, This import), reference-only notes, bulk Add category.
- Editor property strip and rail, Split/Extract guards, Book View Arrange.
- Graph selection and its cluster panel.
- Local API: REST and MCP give the same response shape, and the Search API settings panel.
- V1 tokens sweep; V2 statistics, empty states and the Search Filters dialog.

Checked in the mocked Playwright harness (desktop 1280×820 and phone 390×844, light and dark). Not checked in the desktop app or on the A03s.

**Defaults chosen in the plan (change them if they are wrong):**
- Reopening a Done or Cancelled task clears `dates.completed`, and no history is kept. **Confirmed 2026-12-17**, on condition that a reopening is hard to do by accident: a reopening from the Tasks list, board (menu, drag, phone Move) or a Notebox row now shows "Reopened “title”" with Undo, which restores the status, dates, history and handoff exactly as core captured them at the reopening (`undo_task_reopening`, memory-only token; refused if the task changed since, and forgotten on restart). The editor's property strip has no toast.
- The completion log has an "Include archived" toggle (off by default, not persisted), built 2026-12-17: archived tasks are listed with an "Archived" tag; hidden, category-hidden and trashed notes stay out.
- "Todo archive (days)" only folds tasks in the display and never writes notes.
- Import drafts are stashed in memory per book, never in localStorage.
- Arrange has Move up, Move down, Move… and Undo, with no drag.
- The mocked harness lives in `frontend/e2e-mock/` (playwright-core devDependency, not in CI).
- `frontend/src/lib/searchRelevance.ts` was deleted as unused during Wave 2. **Resolved 2026-12-13:** the user wanted the match % back. Core now sets `SearchHit.relevance` (`relevance_from_ranking_signals`, shared with REST/MCP); the row shows it as before (`search/searchHitRelevance.ts`, with the hover breakdown). `CrossBookHitRow` is unchanged.
- Finish dialog has a third button, "Mark done without follow-up".
- A retry after a part-way import always sends the batch label. Picking another file while unsaved items wait keeps the source; the new file's details fill in at the next preview.

## Design notes (no code yet)
- **Conflict comparison.** When sync or an outside edit changes a note that is open with unsaved text, show both versions side by side and let the writer take parts of each, instead of today's keep-mine or keep-theirs. Needs a decision on the merge unit (paragraph or line) and on Loro vs LWW books.
- **Cross-book links.** `syllepsis://note/<id>` resolves only inside the open book. Options:
  - a book id in the URL (`syllepsis://book/<book-id>/note/<id>`) that opens the other book;
  - a read-only peek served from a second open store.
  Locked and hidden notes in the other book must stay unreadable.
- **Completion history on reopen.** Today reopening clears `dates.completed`. If history matters, keep an append-only `dates.completed_history` list (core-written only) and let the completion log show earlier finishes.
- **Drag in Arrange.** Needs a placement primitive that can make a move in one step that `place_note` cannot, e.g. `move_note_before`/`swap_adjacent_notes`. The same primitive would let Undo reverse a swap whose upper note carries a chain follower; that case is refused today, safely.
- **Real-device checks.** Run on the A03s and in the desktop app:
  - Tasks phone column return and scroll restore;
  - Place in book and Arrange on a phone;
  - the editor rail breakpoint;
  - PDF import as source with real plugin output;
  - Finish with follow-up in the editor.

## Leftovers
- **Search and passages:**
  - Image-caption landing is a no-op.
  - The `toLowerCase` length drift is pre-existing.
  - Identical headings land on the first one.
  - The Read-mode inline-comment heading slug can differ from core for a heading like `## Trial %%x%%`.
- **Links:**
  - ⌘Enter link text relies on the search index never holding PIN-locked notes.
  - The @ menu shows a locked note's real title (only the written text is neutral).
  - Lexical `<…>` link destinations are not accepted on import (pre-existing).
  - Back can name a stop that is gone.
- **Notebox / N1:** the frontend withheld-category check covers only known categories.
- **Editor / E1–E3:**
  - The checklist mirror approximates core; a core progress field would remove it.
  - The property strip can show a hidden or archived prior note's title.
  - The split guard compares 80 UTF-16 units each side, not the whole body.
  - Offsets past the end are refused (they used to be clamped).
  - Extract keeps a stale snapshot after a refusal.
- **Editor rail / E2:**
  - Undocking with a peek open remounts and reloads the peek.
  - A rare `%%comment%%` edge case can occur for nested headings that repeat an earlier line.
  - `useNoteBacklinks` does not retry.
- **Follow-up / F1:**
  - After a failure that wrote nothing, the dialog still says "Part of it may already be saved".
  - A git-exclusion refresh failure goes to the workspace notice and has no command-level test.
- **Import review / N2:**
  - `import_batches` reads every note on each request; serve it from the search corpus or a cache.
  - Any edit in the source box relabels the batch "Pasted text".
  - The resume card hides itself when the batch read fails.
- **Sources / P1:**
  - Insert citation is only in the lookup peek, the one peek with a caret.
  - The badge jump uses a Notebox scope; Search filters by Sources / My notes but never by `source_id`.
  - A badge listing follows the Private setting for hidden categories.
- **Arrange / B1:**
  - Hidden followers are not in `newly_following`, so re-pointing one is not caught.
  - Unplaced counts refresh only after Move….
- **Graph / G1:**
  - Canvas cluster labels can name hidden categories; core `graph_analysis` cluster_descriptions needs a filter.
  - Timeline still opens on click.
  - Restoring a cluster from real k-means/Louvain re-runs is unverified.
- **Local API / A1:**
  - The visibility scan opens a private store (one extra id pass).
  - API source reads run under the book lock (at most 100 per search).
- **Import provenance / C4:**
  - The split tail's page range.
  - A merge keeps the target's origin.
  - Packs drop `origin`.
- **Tokens / V1:**
  - `SearchView.css` `.search-input` and `.sv-filter-select` still repeat the shared field declarations from `styles/form-controls.css`.
  - Raw SVG label sizes remain in `TimelineCanvas.css` and RelatedCarousel.
- **Stats, empty states, filters / V2:**
  - The bottom-sheet rules are duplicated in `NoteboxHeader.css` and `SearchFiltersDialog.css`; a shared Dialog modifier could replace both.
  - The Search Filters controls are small (xs) next to the Notebox's 48px controls.
  - The `'tuneFilters (1)'` assertion in `SearchFiltersDialog.test.tsx` depends on the icon's text and breaks easily.
  - The Duplicate Review and Diagnostics error states have no retry action.
  - The Commentary empty-state action dropped `btn--sm`, and its look was not checked.
  - `StatTileGrid` has no direct unit test.
- **File sizes over 500 lines:** `app/text_import.rs` (810), `config.rs` (552).
- **Flaky under full-suite load** (they pass alone):
  - `BookView.windowing`
  - `TextImportView.partialCommit`
  - `TextImportView.workspace`
  - `SettingsView.staleConfig`
  - `useFindInNote.passageLanding`: two of its cases have flaked ("counts in the rendered text…" and "waits for the rendered body…").
  - sound-journal `tasks-return-to-column` once while cargo was running

# OPEN AFTER THE 2026-12-13 ANDROID REVIEW FOLLOW-UP (Back, keyboard, stable results)
Branch `ux/android-review-2026-12-13`, merged to main (not pushed). Plan: `~/.claude/plans/let-s-make-a-plan-enumerated-plum-of-f3e7d286-71c5-41dc-b09c-278b4bb332e5.md`; ledger `~/.claude/plans/let-s-make-a-plan-enumerated-plum-ledger.md`.

**Checked on the A03s** (debug build, 384×853 CSS px, synthetic book, removed afterwards):
- **Back.** The drawer closes and the app stays. Row menus close. Search → Tasks → Back returns to Search with the query. In Place in book with the keyboard up, Back 1 hides the keyboard, Back 2 cancels and Back 3 pops the view. Back on Finish cancels. At the root, Back sends the app to the background.
- **Search.** The first hit stays at y = 198 px through Searching…, text matches and full results (0 px shift; the reviewer measured 88–91 px).
- **Placement.** It opens on the preview, with no keyboard. After Change location the keyboard is up (visible viewport 93–588), and the filter, list and actions all sit above it.
- **Duplicate Review.** Page width is 384 = 384, with no sideways scroll. Pair 4's comparison is at 225–668 and its actions at 688–732 (the reviewer had y = 1,408).
- **Board.** No grips. The Move sheet for the bottom card is fully in view. Done with unchecked items opens Finish.
- **Graph pan.** Before the fix, a swipe moved the graph 0–0.45× the finger, because the A03s coalesced pointermoves and pointerup's position was ignored. After fix 3901cc90: 100 px → 100 ± 0.5 px on both axes.
- **Table.** The header cell is sticky. The context line reads "Trial 10 · Range". The property strip collapses while typing.

**Decisions taken during the run (confirm or change):**
- View history is its own small store (`lib/viewHistory.ts`, 20 entries; the newest 3 keep their list state). It is filled by subscribing to view changes. Opening a note is not recorded.
- At scrollTop 0, Search applies a re-rank without a scroll anchor, so the new best match leads. Reorders are held behind the pill only when shown rows would move.
- Dismiss is relabelled **Keep both**. It is synced, and it holds until either note's title, summary or text changes. **Skip** lasts for the session only (shortcut `s`).
- On the phone board, the status menu is replaced by Move rather than kept beside it.
- The Related strip stays mounted (hidden) while typing, so it does not refetch on every keyboard close.
- The orphan summary is read only while Notebox Filters is open or the filter is on, because the read builds the search corpus on a cold cache. Its count is for the current scope.

**Leftovers:**
- Placement: there are no recent *headings* yet, only recently placed-after notes. Move in book does not preselect the note's current anchor (needs a decision: Place would then change nothing).
- Placement sheet: its top edge runs under the status-bar area while the keyboard is up (cosmetic).
- The Back listener registers asynchronously, so a press just after the last layer closes does nothing. The next press leaves.
- Duplicate Review on template-like notes: unrelated topics with the same template score "100%", and the synthetic book showed 366 pairs for 31 intended. Check whether overlap should discount shared boilerplate.
- E4: the deletion-preview tint on a pinned cell mixes with transparent, so cells scrolled behind it can show through.
- The import draft shows the plugin Choose button briefly, until the plugin list settles.
- The selection-count live region mounts with the bar, so a screen reader may miss the first count.
- e2e-mock: the duplicate mock returns no overlap passages, so marked excerpts are covered by unit tests only.
- Flaky in full runs (all pass alone): BookView.windowing, SettingsView.staleConfig, LlmPromptsPanel, UnsortedQueue.placement, DraftWithAiButton, TextImportView.

## Design notes (no code yet)
- **Connections sheet.** One phone sheet for a note's related notes, links and backlinks, replacing the Related strip and rail on phones.
- **Android "Add source".** A source flow that works without WASM plugins (share-sheet text, or a native PDF text extractor).
- **Separate row editor** for wide tables on phones: one row as a form.
- **Optional gestures:** board swipe between columns, long-press to select in the Notebox.
- **Multi-cut preview** for Split.
- **Conflict emphasis in duplicates:** highlight where two notes disagree rather than where they overlap.

# OPEN AFTER THE 2026-12-15 FRONTEND REVIEW WAVE
The external frontend review of 2026-12-13 (f404a19c). Built: per-passage links and Peek, New in category, Notebox row hierarchy, comparison and open questions, text selection in Book View, task handoffs and checklist ticking, source line and annotations, collected reading list. Checked with unit tests and the mocked e2e only: not on the A03s, in WKWebView, or against a real book.

**Built since:** Find an existing note from a category (p3): the category page's search button opens Search filtered to that category, query focused (2026-12-17; mocked e2e `search-in-category`, not on the A03s). Compare with draft (p2), 2026-12-18; see COMPARE WITH DRAFT below.

**Review items not built:**
- **Fiction references** (p5): from a scene, peek at a character's latest timeline entry, map location or voice examples.
- **Book-and-note links across books**, and a route from a task to research in another book (p9, p10). Deferred since 2026-12-13.
- **Permanent collections** (p9). The review asks to validate demand with the temporary list first.

**Decisions to confirm:**
- PIN-locking a note deletes its open questions, after a warning, because their text may quote the note. **Confirmed 2026-12-17.**
- A mouse click in Book View opens the note after 350 ms, so that a double-click can select a word. **Confirmed for now 2026-12-17.**
- The collected list is kept in memory only and is lost on restart. Still undecided (2026-12-17).
- "Keep all as reference" at import is off by default.
- A new note whose only edit was removing its category is kept, not discarded.

**Leftovers:**
- The PIN-lock warning can undercount: core withholds questions whose other note is hidden, locked or in the Trash, yet locking deletes them too. An exact count needs a command.
- A permanent deletion goes ahead when a question file cannot be read, and leaves that file in place (logged only).
- Changing only the title in Edit saves the re-exported body, so a fact-check can then say "Text changed".
- Core does not treat `<!-- -->` as a comment: a checklist item inside one counts and can show as the next item.
- The unused-category cleanup can delete a category when its only note has it removed.
- A question deleted through sync may stay in another device's local sync trash (not investigated).
- "After existing note" import: a retried remainder chains to the same previous note as the first batch, not to the last one saved (read in `commit.rs`, not reproduced).
- `finish_task_with_follow_up` returns an empty `hidden_by_categories`; the UI reads the note back.
- Passage links: a hit does not say whether its heading repeats, so the note is read on hover or focus. A flag on `SearchHitPassage` would remove that read.
- A note PIN-locked after a search keeps its title in a link copied from those results.
- Collect is not offered in the graph's timeline mode. Two passages from one section give two identical links.
- Split tools in the outline: headings nested in a list or quote are offered as split points and may leave a bare `- ` behind (read in `split_points.rs`, not run). Each outline heading adds a Tab stop.

**Device checks:** long-press text selection in Book View; copying passage links in WKWebView and the Android WebView; keyboard focus after Add my note; `crypto.subtle` for "Text changed"; Back and the checklist sheet on the A03s.

# OPEN AFTER THE 2026-12-15 DESIGN REVIEW (all twelve pages)

**Review items not built (separate engineering):**
- **Links across books** (p9): a stable book + note link from a task to research, with an unavailable state that never shows a cached title.
- **Desktop concept** (p11): per-book shortcut to the view returned to most, a pinned reference beside a scene (last appearance, voice sample), a task book that opens on the Board and can hide the To place count, and shortcuts to the last cluster or a saved search.
- **AI fact-check from Compare** and **category suggestions for a reviewed group of notes** (p7).

**Leftovers:**
- "New linked note": if the app restarts before you go back, the link keeps the text "New note". The link still works.
- Graph link edges follow links to notes that still exist. A link to a note since merged into another draws no line, though opening it works.
- Excerpts in the Graph's list are read one note at a time as rows scroll into view; not measured on a large cluster on the A03s.
- The reviewer's proposed user tests (p12) have not been run.
- While too few notes are embedded, the Graph re-runs the whole analysis every 3 seconds and redraws, even when nothing changed (`GraphView.tsx`). It could poll the embedded count instead.
- Graph similarity lines are now drawn on a canvas (`graph/GraphSimilarityCanvas.tsx`, branch `perf/graph-canvas-edges`), with pan input applied once per frame and nodes and cluster outlines memoized. Not yet measured on the A03s with the 1,570-note stress book (was 0.05–2 s a redraw as SVG); check pan and pinch smoothness, line colour in dark mode, and that lines stay on the notes in a letterboxed canvas.
- After Back from a new linked note, the phone keyboard stays closed until you tap, though the caret is in place.

# EXACT PASSAGE LANDING (2026-12-17, branch search/exact-passage-highlight)
Built: opening a found passage (Search, Peek, quick lookup, collected list) marks the whole passage in Read and scrolls it to the middle, with Find's "n of m" on the match inside it. Core sends `SearchHitPassage.passage_range` (body bytes, first to last shown character; literal = the matching block, meaning = the stored passage less edge headings) and `passage_fingerprint` (FNV-1a of those bytes). The frontend checks the fingerprint, renders the body again with two private-use sentinels at the range ends, and maps them into Read's text (`lib/searchPassageRange.ts`). Any miss falls back to the quote-only landing. The mark lasts until Find closes or the note is edited.

**Not verified:** on a device, in WKWebView or the Android WebView, or against a real book (unit tests and the mocked e2e only). The second render on landing has not been timed on the A03s.
**Known misses (fall back to the quote):** a range end inside a `||cloze||` or an `@mention`; a body already holding U+E000/U+E001; any edit to or before the passage since the search; collected entries saved before this change.

# COMPARE WITH DRAFT (2026-12-18, branch search/exact-passage-highlight)
Built: "Compare with draft…" in the writing lookup (⌘K / Insert ▸ Link, for a passage row) and in its Peek. It is offered only with an editable draft that is not PIN- or lifecycle-locked (`isMergeableNote`), and only for a Peek of an unlocked note. The dialog shows the passage widened to whole lines (or the search's quote or excerpt, with a notice, when the note changed since) beside the draft side: the selection, else the heading section at the caret. Differing words are marked on both sides (core `compare_text_wording`, with a notice past `MAX_ALIGNED_OWN_WORDS`). Its two actions are each previewed first: "Insert passage at cursor" adds the passage and a `From [Note › Heading](link)` paragraph after the caret's block; "Replace selection with passage" puts the passage text in place of the selection (off when the passage changed since the search, since only its found words are known). In Source mode an insert goes after a whole fenced code block or list, never inside one. Each is one editor change, undone by one Ctrl/Cmd+Z or the toast's Undo, and refused if the captured text changed. Only autosave writes it.

**Not verified:** on a device, in WKWebView or the Android WebView, or against a real book. Source mode's change and undo rely on `execCommand('insertText')` and are checked only with a jsdom stand-in (no e2e). Edit mode shows the draft as its shown text, not markdown, so marks or links inside the selection are compared as plain words. A replace whose selection spans blocks follows Lexical's paste rules (the first passage block joins the text before the selection).

**Found while testing (pre-existing on main, not fixed):** typing about 170 characters at machine speed in Edit mode trips Lexical 0.45's cascading-update guard ("update listeners are endlessly enqueueing"), which drops the queued updates. The mocked e2e shows it on main with a draft opened from Search. Real typing has not been seen to trigger it, but a fast paste, IME or dictation path might. The likely suspects are the update listeners that run per keystroke (Edit-mode Find while open, autocomplete, the toolbar).
