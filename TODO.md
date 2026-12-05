# TODO
Test the merge, split, and fork note tools

Device storage vs app storage for the app (like Obsidian, able to choose with more permissions for the book)

When the user is going across the world map, it shows the coordinates (useful). What might be nice is when a user clicks (perhaps click, drops a temporary pin, then has a 'copy' button), it copies those coordinates (perhaps world / x /y) such that they can paste them exactly into a note's location metadata.

The current "dots" for notes placed on worlds can be difficult to see when the world map/image is colorful.

Add basic OTel logging / telemetry option

Consider adding "aliases" to the metadata for the notes.
stylistic_elements are not used

Graph
Future extension: have an option to drag to select notes, then run the "merge notes" tool to combine those notes.

Badges on notes (shown in notebox). Badges should be able to vary by theme.
"Evergreen" badge: A note that the user searches for and opens constantly.
"Dusty" badge: A note that hasn't been opened in 2 years (maybe it needs archiving).
"Orphan" badge: A note with no links to it and no tags (hard to find).
"Cluster Hub" badge: A note that your vector model identifies as the absolute semantic center of a massive cluster of other notes.

Settings
Settings should be able to edit the prompts for each LLM tool (with a "restore to default" option too).

side by side note comparison

Stats view
Show stats that reward the user for making progress on adding and sorting notes. Maybe a new trending or pattern page. Like a fitness app, encouraging fitness. A "completeness" or build out statistic.

Embeddings need to be switchable. We will have only one bundled version, but we may update that in a year or two. Also if users select another (heavier or lighter) embedding model, it needs to regenerate all embeddings.
Future extension: see if we can get "generate summary" working on images too. (Image to Text LLM)

It's not clear the setting `Unload model after idle (seconds)` is worth it. It might actually be wasting compute to load and reload it (the embedding model is actually fairly small in memory, only 200MB which is fine here). It should maybe only clean up on app exit?

Book view should maybe have a toggle for "show tree". Showing the tree would show for cateogries and notes any other side branches that don't fit the main flow (just showing title and summaries for these).
Book view needs a clear layout on screen size, and no overlap of the table of contents

Tree view and recommended view that sorts in a 'proposed' book order (via embedding or possibly LLM) and then users can drag or confirm the sort to speed up note sorting

Privacy
"leave off managed cloud sync" (OpenDAL managed) capability — deferred, see [docs/sync-backup.md](docs/sync-backup.md#deferred-exclude_from_cloud_sync) for why (both sync engines need to become metadata-aware plus a cloud cleanup pass for already-synced notes).

Review what happens if a user, using git and Loro, was to rollback to an earlier commit version of their notes:  If _crdt/ is deleted or a device does a fresh git clone (no sidecars), reconcile calls new_document(body) (engine.rs:290), creating a Loro doc with independent lineage (new peer/op ids). If two such independently-seeded sidecars for the "same" note are ever merged — which only happens over the cloud-drive _crdt SyncProvider, not git — Loro treats them as two independent whole-body inserts and the merge duplicates/concatenates the entire body

It's prompting for use of the keychain all the time (presumably whenever a cloud sync needs to happen), and it's always three requests back to back. Can't we store the token in some way that we don't need to ask permissions to use it every time? We want it to be secure, but if users have to do this more than once per session (ideally never, after first setup of cloud sync) they will not use the app.

Categories and commentary don't get Loro management

Test knowledge pack import/export, and import of a new version of an existing knowledge pack

Consider aligning the types with ts-rs or tauri-specta. tauri-specta requires annotating all ~149 commands and only helps the Tauri boundary (your REST/MCP servers in rest.rs and mcp.rs wouldn't benefit). ts-rs is a smaller change and helps all three boundaries, but leaves the command-wrapper layer hand-typed.

Make the book "cover" (like the category icon) visible in settings. Can be either an emoji character or an SVG. Either way it becomes the favicon/icon of the published site, if published.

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

Update to EmbeddingGemma2, which also works on images

Review the key: data storage. Make sure that everything is well design, so users on the first version shouldn't have much that needs to migrate to later versions


# CODE REVIEW FINDINGS (2026-12-04)
From a multi-agent review of the whole codebase. Items marked ✔ were checked against the code by hand during triage. The rest are single-reviewer findings with a clear code path that has not been reproduced yet. Paths are relative to `crates/syllepsis-core/src` (core), `crates/syllepsis-tauri/src` (tauri), or `frontend/src`.

## Critical: note loss or corruption
- ✔ **Sync hard-deletes every unchanged note when the remote folder is missing or empty.** In `LocalFolderSync`, `open()` runs `create_dir_all` and `collect()` returns Ok for a missing root, so a remote that is unmounted, signed out, or newly pointed at an empty folder lists as empty. Then `plan.rs:100-104` emits `DeleteLocal` for every note synced before, and `engine.rs:309-311` unlinks each one with `let _ = remove_file` (no trash). Fix: make a missing root an error, refuse mass DeleteLocal when the remote is empty but state is not, and send DeleteLocal targets to the trash.
- ✔ **A sync merge drops the local edit when the remote has no `_crdt` sidecar.** `engine.rs:470-478` calls `fold_remote_note_body` → `doc.set_text(remote_body)`, which replaces the local text instead of merging it, and the pass still reports "merged". The human-readable cloud engine does not publish sidecars, so on that path every concurrent edit loses one side. Fix: when there is no remote sidecar, write a `.conflict-*` copy of the local body.
- **Sync Pull/DeleteLocal act on fingerprints taken before the pass.** `engine.rs:288-291` and `571-576` never re-hash the local file before overwriting or deleting it, and the cloud pass holds no book lock. An editor save made during a sync pass can be overwritten. Fix: re-hash before Pull or DeleteLocal and route a mismatch to Merge.
- ✔ **Editor: edits typed while a save is in flight are marked clean and never saved.** `Editor.tsx:595` returns false when a save is already running and queues nothing. `Editor.tsx:655` then clears `dirty` unconditionally, so the follow-up autosave timer is dropped and Back/unmount skip the flush. Fix: queue a trailing save, and clear dirty only when `revision` has not changed since the snapshot.
- ✔ **Editor: Back, Merge, and Split go ahead after a failed or skipped save.** `handleBack` (`Editor.tsx:696-700`), `handleMerge`, and `handleSplit` ignore `save()`'s return value. Merge and Split then run against the on-disk body, so the split offset is computed from editor text that was never saved. `handleFork` already checks the result; do the same for these three.
- ✔ **The Editor component is reused across notes, so a late save can mix two notes.** `App.tsx:779` renders `<Editor>` with no `key`. When note A's save resolves after note B has loaded, `setNote(A)` combines A's id with B's title and body, and the next autosave writes that mix to A. Fix: add `key={noteId}`, or ignore save results whose id is not the current note.
- ✔ **Saving an unlocked PIN-locked note runs a CRDT merge on ciphertext.** The editor sends `baseline_body` as plaintext, while `stored.body` is ciphertext with a random nonce, so `reconcile_crdt_on_save` (`app/commands.rs:595,632`) always takes the stale path. Under Loro (the default `crdt_backend`) it merges two ciphertext strings, which can make the note undecryptable. Under LWW every save writes a spurious proposal that contains ciphertext. Needs a regression test. Fix: skip reconciliation for `is_pin_locked()` notes.
- **PIN-locked notes that also have a lifecycle lock mode get corrupted on save.** At `app/commands.rs:566-575`, the re-encrypted body differs from the stored body, so it becomes a proposal holding ciphertext, and the stored ciphertext is saved together with the *new* nonce.
- ✔ **Commentary and LLM "apply" paths write plaintext into PIN-locked notes.** `app/commentary.rs:~297-314` (apply_proposal_commentary) and `app/llm.rs:~416-460` (accept_proposal) set `parent.body`/`summary` and call `save_note` directly. Neither file checks `is_pin_locked`. The file ends up with plaintext under encryption metadata, so it cannot be unlocked. The LLM prepare paths (`app/llm.rs:206-242`) also do not block locked notes. Fix: refuse in both apply paths and in prompt preparation.
- ✔ **Plugin `replace_body` bypasses the PIN guard.** `plugin/note_write.rs:61-71` builds the DTO from `get_note`, which copies `encryption`, so `update_note`'s `key_matches` check passes. The plugin's plaintext overwrites the ciphertext and the encrypted summary is erased.
- ✔ **A `---` line inside a multi-line frontmatter value ends the frontmatter early.** `markdown/frontmatter.rs:62` checks `line.trim() == "---"`, but serde_yaml writes multi-line strings as indented `|-` blocks. A summary containing `---`, or any commentary whose `base_body` copies a parent with a horizontal rule, then fails to load. Fix: match the closing fence at column 0 only, and add a round-trip test.
- ✔ **The `rename_over` fallback can lose both the old and new bytes.** `storage/atomic.rs:100-102` removes the target and then renames. If that rename fails, `write_atomic` (`:49-51`) deletes the temp file too. This is the gap left after the earlier "safer rename_over" fix. Fix: never delete the temp file once the target is gone; return an error that names the temp path.
- ✔ **Trash purge deletes images that other notes still reference, and can delete outside the book.** `app/image_assets.rs:323-328` (`delete_inline_assets`, called from `lifecycle.rs:248,256,276,284`) does no reference check. Forks and merges share assets, so a purge breaks their images. `extract_inline_asset_paths` (`:379-393`) does not reject `assets/../../x`. Fix: drop the inline delete and rely on the orphan sweep, which checks references.
- ✔ **The orphan-asset sweep on book open deletes images that are still in use.** `app/image_assets.rs:336-358` builds its reference set from `note.body`. PIN-locked notes have ciphertext bodies, and `read_all_notes()` omits notes that fail to parse, so their images look orphaned and are deleted after 5 minutes. Fix: skip the sweep when there are parse issues, and record asset references for locked notes in plaintext metadata.
- ✔ **Pack import overwrites local edits.**
  - `app/pack.rs:663`: an existing note with an empty `packs` list is classified `New` and replaced. This covers re-importing your own export and forks left by a Duplicate resolution.
  - `:647`: modification detection hashes only the body, so local title, summary, and category edits are silently replaced.
  - `:695-712`: "Merge (Loro 3-way)" quietly becomes Overwrite whenever Loro or a Loro baseline is missing.
- **Text import commit is not atomic.** `app/text_import.rs:293-341` saves notes one by one and stops at the first error, for example a category containing `/`. The frontend (`TextImportView.tsx:372-396`) keeps the preview, so clicking Import again duplicates every note already saved. Fix: validate all items before the first write.
- ✔ **An empty number field in Settings saves 0.** `SettingsView.tsx:493` maps `''` to `0`, and `commands/config.rs:57-61` does not validate the value. `deletion_delay_days=0` purges the whole Trash on the next book open. `default_vanish_days=0` makes new vanishing notes due immediately. Fix: reject empty or out-of-range values in both the UI and the backend.
- **`split_note` writes the truncated first note before the second note exists.** At `app/commands.rs:942-957`, if the second save fails, the tail text is gone. Fix: write the second note first.
- ✔ **An unreadable category file is replaced with a blank one.** `app/lifecycle.rs:179-185` (`edit_category`) and `app/text_import.rs:893-895` treat any read error as "missing" and write `Category::new`, losing the parent, icon, and long_name. Only `NotFound` should create a new category.
- ✔ **Sync folder names collide across notebooks.** `safe_folder_name` (`tauri commands/sync.rs:2396`) strips non-ASCII characters, so all-CJK names become `/Syllepsis//` and "Café" maps to the same folder as "Caf". Two books with the same name also share a remote root, and nothing checks the remote `book_id`. Notes then leak between notebooks. Fix: key the remote root on `book_id`.
- **Stale or unreadable cloud-index fragments can make sync push over a newer remote edit.** `tauri commands/sync.rs:1470-1477` swallows fragment read and parse errors. `sync/cloud_index.rs:188` trusts any live revision, and `publish_index` restamps old revisions as new. Puts have no precondition, so a stale index leads to an unconditional Push.
- **Legacy cleanup deletes managed patches it never imported.** `tauri commands/sync.rs:852-865` and `:1663-1679` delete the whole `syllepsis-sync/books/{id}/` prefix after each human-readable sync, so patches from a device still on the legacy build are lost. Managed sync also brings back purged notes, because the manifest has no tombstones (`sync/managed.rs:224-248`).
- **Concurrent LWW edits keep one whole body, with no conflict copy, and the winner is picked by wall clock.** See `crdt/lww.rs:134-137`. Either keep the losing body as a conflict copy or default concurrent-capable books to Loro.

## Privacy and security
- **Locking a note leaves plaintext copies in its commentary.** `app/pinlock.rs:116-129` does not touch child commentary. `base_body`, the Loro snapshot, "previous version" entries, and proposal bodies stay on disk in plaintext, are synced, and remain searchable.
- **A failed lock leaves plaintext CRDT history that cannot be repaired.** At `app/pinlock.rs:126-129` the note is encrypted before the sidecar purge and reseed. If either step fails, retrying hits "already locked".
- **Decrypted plaintext stays on screen after the PIN session relocks.** `Editor.tsx:452-463` only reacts when the session unlocks, so `note.unlocked` stays true.
- ✔ **Style card ids become filenames without validation.** `tauri commands/style_cards.rs:254-256,321,330` lets `../` write or delete JSON files outside the book. Use `validate_single_path_component_name`.
- ✔ **Cloud notebook download joins remote paths without a containment check.** `tauri commands/sync.rs:1104-1127` bypasses the core `is_containable_segment` filter.
- **Plugin trust boundary is weak.**
  - `create_note` and `replace_body` are registered for every plugin regardless of declared capabilities (`plugin/host.rs:147-152`), and render and export calls can reach them.
  - No Extism `with_timeout` or `with_max_pages` limit is set, and plugins run on the main thread while holding the book lock.
  - Plugin HTML goes unsanitized into exported and published pages (`publish/mod.rs:134-141,257-261`).
- **Published sites pass raw HTML and `javascript:` links through.** `publish/mod.rs:212-250` forwards `Event::Html` and does not filter link destinations, and category `long_name` is inserted unescaped (`sort/book_render.rs:191-197`).
- **Several read paths ignore `exclude_from_search` and hidden flags.**
  - ✔ `search_across_books` (`tauri commands/search.rs:137`) filters on visibility instead of `is_searchable()`, so excluded notes and ciphertext snippets show up.
  - REST and MCP `get_note`, `recent`, and `category` (`server/rest.rs:176-190`, `server/mcp.rs:213-235`, `app/query.rs`) have no privacy gate.
  - Search in Archived and Trash modes indexes ciphertext (`app/search.rs:58-63`).
  - Pack export ignores hidden notes (`app/pack.rs:95-101`).
- **Testing a cloud LLM connection caches an unsaved base URL together with the stored API key.** At `tauri commands/cloud_llm.rs:289-290`, later Summarize and Rewrite calls send note text and the key to that host.
- **Git privacy has gaps.**
  - The managed `.gitignore` block misses `{id}.csv` table data and the commentary of excluded notes.
  - The block is not refreshed when exclude flags change or on publish.
  - Notes that were committed before being marked private are still pushed.
  - ✔ `refresh_private_gitignore` (`app/publish.rs:830-832`) runs `read_to_string(..).unwrap_or_default()` and then overwrites, so a non-UTF-8 `.gitignore` loses the user's rules.
- **No CSP is set.** `tauri.conf.json` has `"csp": null`, so DOMPurify is the only barrier in front of a webview with full IPC access.
- **Embedding jobs queued before a lock still write a sidecar.** `embeddings/repository.rs:98-138` does not re-check `is_pin_locked`.

## Crashes and hangs
- ✔ **A failed bundled-LLM extraction stops the app from launching.** `model_bootstrap.rs:64-67` returns the error into `setup` with `?` (`lib.rs:113`), and this repeats on every launch. Fall back to the download path, as the embedding model does.
- ✔ **A search snippet can panic and poison the book mutex.** `search/engine.rs:524-535` mixes char indices from the lowercased string with indices into the original string, and "İ" lowercases to 2 chars. Once `start` passes the end of the text, `chars[start..end]` panics, and every later `with_book!` call panics too.
- ✔ **The graph Communities view panics when exactly 2 notes have embeddings.** `graph_analysis/algorithms.rs:36` calls `clamp(2, count-1)`, which panics when min > max.
- ✔ **The local AI worker busy-spins when an overdue note job is blocked.** This happens when embeddings are off or paused on battery. `next_note_wait` returns 0, so `wait_timeout(0)` spins at 100% CPU and spawns `pmset` on every pass (`local_ai.rs:438-463,612-617`).
- ✔ **`truncate_for_error` byte-slices `&body[..500]`.** At `tauri commands/cloud_llm.rs:854-860` this panics on multi-byte characters, leaving queued jobs stuck in Running.
- **The book mutex is held during long operations.** Local LLM `generate_proposal` holds it for the whole inference (`tauri commands/llm.rs:478-486`). The cloud upload path holds it across the OAuth refresh and keychain reads (`tauri commands/sync.rs:826-849`). `download_builtin_model` is a sync command that blocks the main thread.
- **Other crash paths:**
  - `percent_decode` in the OAuth callback can panic on a non-ASCII character after `%` (`tauri commands/sync.rs:2328`).
  - A symlink cycle causes a stack overflow in `collect_note_files` (`storage/store.rs:435`) and in the sync `collect`.
  - A huge `deletion_delay_days` overflows chrono and panics in the startup purge.

## Keychain prompts (partial root cause for the open item above)
- ✔ `CachedSecretsVault::vault` (`secrets.rs:309-312`) caches the vault only after a successful load. A denied, cancelled, or failed read, or a legacy migration that aborts on one item, retries on every `credentials_for` call, so each sync prompts again. Cache the failure for the session, and let migration skip unreadable legacy items.

## Functional bugs
- ✔ **The Toolbar "Cloze" snippet inserts `{{cloze text}}`**, but the parser and ClozeNode expect `||text||` (`Toolbar.tsx:22`).
- ✔ **DOMPurify strips note-to-note links.** `syllepsis://note/…` hrefs are removed by `sanitize.ts`, so read mode never navigates (tested: the output is `<a>x</a>`). Relative links are not `preventDefault`ed and navigate the webview away, which unloads the SPA (`MarkdownRenderer.tsx:56-68`). Clicking a revealed cloze again does not hide the answer.
- **Lexical markdown export rewrites note structure on every edit-mode save.** `$convertToMarkdownString` (`Editor.tsx:549`) runs without `shouldPreserveNewLines` and with no table transformer, so pipe tables break and blank lines are inserted.
- **Several paths discard unsaved editor text:** commentary Apply/Replace, MetaPanel lock and PIN toggles (whose errors are also swallowed), and a failed drawing export (which clears dirty).
- **`accept_proposal` stores no base-body hash.** Accepting a Rewrite overwrites edits made after the proposal was generated (`app/llm.rs:416-437`).
- **Grammar and Rewrite results are applied without safeguards:**
  - Accepting one silently deletes `%%comments%%`.
  - A generation cut off at `max_new_tokens` is accepted as complete, with no truncated flag.
  - An empty model reply becomes a proposal.
- **Unknown frontmatter keys are dropped on every save.** `model/note.rs` and `metadata.rs` have no `#[serde(flatten)]` extra map, which matters for the planned `aliases` field and for sync peers on newer builds. Hashtags inside code fences (`#include`) also become categories.
- **Hiding, archiving, or trashing a mid-chain note moves all its successors to the end of the book.** See `sort/tree.rs:205-221`. Publish has the same problem for subcategories of excluded categories.
- ✔ **A manual "Sync now" during an in-flight sync reports success with nothing done** (`tauri commands/sync.rs:812-815`). `sync_to_folder` and the open-time engine runs never take `sync_lock`.
- **Deleting a notebook leaves its human-readable `/Syllepsis/{name}/` copy in the cloud.** Only the legacy prefix is deleted (`tauri commands/sync.rs:1584-1669`).
- **Kanban: dropping a card into its own column rewrites its status.** `deferred` becomes `open` and `cancelled` becomes `done` (`KanbanBoard.tsx:186-188`).
- **`install_user_plugin` copies a bare `.wasm` that discovery never loads**, because discovery expects `plugins/<id>/plugin.json`.
- **Settings controls that do nothing:** `auto_accept` and `confirmation_delay_hours` are read nowhere. A failed update check shows "You're up to date".
- **Text import has several bugs:**
  - The AI-split poll loop spins forever once its job is cleared, leaving Import disabled and Cancel dead.
  - Re-running the preview discards all preview edits without warning.
  - A leading `---` horizontal rule followed by a later `---` deletes the text between them.
- **The search view has no request id, so slower responses overwrite newer results** (`SearchView.tsx:134-175`).
- **`update_book_config` changes the in-memory config before `save_config`**, so a failed save still applies the setting (`tauri commands/config.rs:116-121`).
- **Git integration has two hazards.** A book nested inside an enclosing repo commits into that repo, because `git commit` has no pathspec. After a conflicted pull, the default staging selection includes unmerged `UU` files, so conflict markers get committed.

## Release and CI
- **No CI workflow runs `cargo test`, `clippy`, or the frontend tests.** Release tags build untested code. Add `ci.yml` and make the release job depend on it.
- **`release.yml` has these gaps:**
  - The tag version is never checked against `tauri.conf.json`.
  - Actions are pinned to mutable tags, not SHAs.
  - `contents: write` and the signing secrets are available workflow-wide, with no environment gate.
  - Apple secrets are interpolated into shell source.
- **The rc updater rehearsal in `docs/release.md` cannot work**, because `releases/latest` excludes prereleases.
- **The bundled LLM manifest pins `revision: "main"`** (`onnx/manifest.rs:262`). Pin it to a commit SHA as the embedder already is. Bundled or cached models are checked by size only, never by sha256, on load.
- **Docs disagree with the code.** `docs/sync-backup.md` says no client secret is bundled, but the Google secret is baked in. The status docs still say cloud sync and git are not implemented.

# CODE REVIEW FINDINGS, ROUND 2 (2026-12-05)
Second multi-agent pass (19 reviewers, each on one slice), run against HEAD `01df599`. Nothing below repeats the 2026-12-04 list. Items marked ✔ were checked against the code by hand during triage. The rest have a clear code path but have not been reproduced. Weak, latent, and purely stylistic findings were dropped. Paths use the same prefixes as above: core, tauri, frontend.

**Correction to the 2026-12-04 list:** the item "Legacy cleanup deletes managed patches it never imported" is probably backwards. OpenDAL 0.57's `op.list` is non-recursive by default, so that cleanup removes only the top-level `manifest.json` (see the first item under Privacy and security below).

## Critical: note loss or corruption
- ✔ **Loro proposal apply and stale-save reconcile reuse the device's peer id, so ops collide.** `app/commentary.rs:363-375` loads the proposal doc and the live sidecar under the same `actor_id_for(book)`. The proposal's `set_text` ops get `(peer, counter)` ids that the live doc already holds with different content, so `merge` skips them. Edit a note after a proposal is generated, then Apply: the body is unchanged and the proposal is still marked applied. The same thing happens in `app/commands.rs:643,679`, where an "ancestor" is regenerated from text under the device actor and then overwrites the real sidecar history, and in `app/pack.rs:680` (`capture_baseline`). Fix: give every derived replica its own actor, as pack import already does with `pack-import-{id}`, and load the existing sidecar instead of rebuilding it from text. Add a regression test that edits after a proposal is generated and then applies it.
- ✔ **Two files with the same frontmatter id: one silently shadows the other.** `storage/store.rs:107-110` (`refresh`) keeps whichever file was scanned last. Sync conflict copies and Finder duplicates trigger this. Saves then overwrite the canonical file with the shadow's content and delete the shadow (`write_note`, `:216-219`). `delete_note` removes only the indexed file, so the note comes back on the next scan. Fix: report duplicate ids as a load issue and refuse write and delete until it is resolved.
- ✔ **`update_note` skips every guard when the stored note cannot be read.** `app/commands.rs:539` and `tauri commands/notes.rs:159` use `read_note(..).ok()`, so a parse failure, an I/O error, or NotFound is treated as a brand-new note. The PIN guard, the lifecycle-lock proposal path, and the CRDT stale merge are all skipped. Examples: a git conflict in the frontmatter is overwritten by the next autosave, and a note deleted by sync is recreated as plaintext without its encryption metadata. Fix: propagate errors other than NotFound, and treat NotFound on a note the editor opened as a refusal, not a create.
- ✔ **Managed sync overwrites a locally unparseable note with the cloud copy.** `sync/managed.rs:236-246` builds `local_ulids` from `read_all_notes()`, which omits files that fail to parse, so `reconstruct_note_from_cloud` writes over the broken local file. Those local edits were never uploaded either. Fix: build the local id set from the store index, which includes parse failures, and skip those ids.
- ✔ **Pack Overwrite and Merge write plaintext into PIN-locked notes.** `app/pack.rs:458-483` replaces the body and title on a note that still has `encryption` set, so the note can never be unlocked again. A locked note always shows as LocallyModified, so the user is offered these options. Fix: refuse Overwrite and Merge for locked notes.
- ✔ **Pack import overwrites an indexed note that fails to parse.** `app/pack.rs:641-643` maps any `read_note` error to `New`, and `save_note` then writes to the indexed path. Fix: only NotFound means New.
- ✔ **Merge and Split bypass the lifecycle lock.** `merge_notes` (`app/commands.rs:900-904`) and `split_note` (`:940`) save the new body directly. Only `update_note:566` turns a body change on an UnlockDelay or FactCheckGate note into a proposal. Fix: call `guard_locked_merge` in both, and hide lock-mode notes in MergeDialog.
- ✔ **A proposal created before UnlockDelay was set skips the delay gate.** `app/commentary.rs:278` gates only when the commentary's own status is `Locked`, which is set at creation. `accept_proposal` checks the live lock, so the two apply paths disagree. Fix: gate on `parent.metadata.lifecycle.lock` at apply time. Also reject apply for Merged or Dismissed proposals, and stop `update_commentary` from trusting client-sent `status`, `parent_note_id`, and `base_body_sha256`.
- ✔ **One bad file in `_commentary/` makes the book unopenable and breaks Trash purge.** `storage/book.rs:363` uses `?` on every parse, and `Book::open` (`:184`) propagates that error. In `purge_expired` (`app/lifecycle.rs:248-250`), inline images are deleted before the commentary read fails, so on every launch the note's images are gone while the note itself stays in Trash. `categories()` (`storage/store.rs:294-299`) has the same `?` per file, so one bad category file breaks the book view. Fix: skip and report bad files, as `read_all_notes` does, and delete the note before deleting its assets.
- ✔ **Editor: switching notes while a table or drawing is dirty writes A's data into B.** The unmount flush (`Editor.tsx:689-694`) runs `saveRef.current`, which already captures `noteId=B` but still holds A's `rowsRef` or drawing SVG, so it calls `saveTableData(B, A's rows)` or `saveDrawingSvg(B, A's svg)`. Prev and Next call `openEditor` directly. This is a more damaging trigger of the known missing-`key` item, and `key={noteId}` fixes both.
- ✔ **Table notes: CSV typed in source mode is never saved.** The table branch of `save()` (`Editor.tsx:604-607`) writes `rowsRef.current` and ignores `rawText`, then clears dirty. Fix: parse `rawText` before saving when in source mode.
- ✔ **Table notes: pasting any text with a tab or newline replaces the whole table.** `handleTablePaste` (`Editor.tsx:790-797`) is attached to the scroll container and ignores which cell has focus. Autosave commits the change 1.5 s later. Fix: only replace the whole table for a clear grid paste with no focused cell, and otherwise fill in from the focused cell.
- **Drawing canvas remounts after every save and drops strokes made during the save.** `DrawingEditor.tsx:272` depends on the `note.asset` object, which is replaced on every response. Fix: depend on `note.asset?.uuid`.
- **A table CSV that fails to load becomes an empty grid, and the first edit overwrites the file** (`Editor.tsx:424,442-447`). Fix: make the table read-only after a load failure.
- **Sync: conflict resolution overwrites the local note before the conflict copy exists.** At `sync/engine.rs:506-507`, if writing the conflict copy fails, the local edit is lost. Fix: write the conflict copy first.
- **Sync: merge trusts a remote sidecar that may not match the remote body.** At `sync/engine.rs:470-486`, push writes the note before its sidecar, so a reader can see the new body with the old sidecar and the remote edit is dropped. Fix: check the sidecar text against the remote body and push the sidecar first.
- ✔ **Rotating or removing the PIN orphans locked notes that fail to parse.** `pinlock/rotation.rs:116` iterates `read_all_notes()` and never checks `load_issues()`. After the keycheck is replaced, the skipped note's key no longer exists. `remove_book_pin` has the same problem. Fix: refuse while there are load issues. Related problems: rotation is not crash-safe, because the keycheck is swapped before the note loop and there is no journal; and rollback stops at the first failed write (`:161-163`).
- ✔ **The PIN session survives opening a cloud notebook.** `open_downloaded_cloud_book` (`tauri commands/sync.rs:1082`) does not call `pin_session.lock()`, unlike the three paths in `book.rs`. Locking a note in the new book then stamps it with the old book's key, and no PIN can open it afterwards. Fix: clear the session there and in `delete_current_book`, and bind the session to the book_id.
- ✔ **Style cards: "+ New" while editing saves over the card being edited.** `<CardEditor>` has no `key` (`StyleCardsView.tsx:365`), so `useState(initial)` keeps card A's id. Switching cards also throws away unsaved edits.
- ✔ **Text import: an AI job from an earlier preview writes its proposals into the new preview.** The poll loop (`TextImportView.tsx:263-275`) never checks for a reset, so the old job marks the new chunk complete and "Run all" skips it. Category suggestions keep stale `item_indices` after an item is removed or the preview is re-run, so Apply tags the wrong notes (`CategorySuggestPanel.tsx`).
- **Outline import doubles bullet markers.** `normalize_lines` (`app/text_import/outline.rs:129`) keeps the leading `- `, and the renderer adds another, so `- - child` ends up in the body.
- **Pack re-import duplicates bundled commentary every time.** The dedupe at `app/pack.rs:558-574` looks up the pack's commentary id, but `new_commentary_note` creates a new id.

## Privacy and security
- ✔ **Deleting a notebook leaves its note content in the cloud.** `OpenDalManagedObjectStore::list` (`tauri commands/sync.rs:1398-1405`) is non-recursive and filters to files only, so `delete_cloud_book_prefix` deletes only `manifest.json`. All `notes/{ulid}/patches` and snapshots remain, and the UI reports success. The test double is recursive, so the unit test misses this. Fix: list recursively, and test against non-recursive semantics.
- ✔ **Sync can push PIN-locked plaintext to the cloud.**
  - Human-readable engine: when one side is locked and the other plain, `merge_note` (`sync/engine.rs:447-450`) falls to `resolve_conflict`, which picks the winner by hash. The plaintext goes up either as the winner or as a `.conflict-*` file.
  - Managed engine: `select_crdt_backend` is used without the `is_pin_locked` check that `doc_backend_for` does (`sync/managed.rs:144,261,307,333,394`), so Loro can interleave two ciphertexts.
  - Fix: the locked side always wins, the plaintext loser stays local, and locked notes use LWW in managed sync.
- ✔ **Notes that were later locked, excluded, or purged leave their plaintext in `_derived/search.sqlite`.** That file is only rewritten on the next search, using `DELETE` without `VACUUM` or `secure_delete` (`search/sqlite_index.rs:52`). It is local only (gitignored and not synced). Fix: drop the affected rows and VACUUM when a note is locked, excluded, or purged, or keep the index in memory.
- ✔ **Publish leaks the titles of excluded notes through link labels.** At `publish/mod.rs:233`, an unpublished link target drops the href but keeps the label. DrawingEditor writes `- [<title>](syllepsis://note/<id>)` into bodies (`DrawingEditor.tsx:100`), and autolinks print the whole URL.
- **Publish and git exclusion is not transitive.** Subcategories of an excluded category, and notes whose `prior` is an excluded note, are published as loose or "Uncategorized" text and are left out of the managed `.gitignore` (`app/publish.rs:130-135`, `sort/tree.rs:213-221`). Fix: compute the withheld set across category parents and prior edges.
- ✔ **An unterminated managed `.gitignore` block deletes the user's rules below it.** `publish/mod.rs:337-338` drops everything from the start marker to EOF on every git status.
- ✔ **`read_text_import_file` reads any path the webview sends** (`tauri commands/text_import.rs:26`; pack preview is the same). With no CSP, this lets an injected script read any file on disk. Fix: only allow paths that came from the file dialog.
- **The OpenAI-compatible provider sends the bearer key to any host, including over plain `http://`** (`tauri commands/cloud_llm.rs:768-803`). Fix: require https except for loopback and LAN hosts.
- ✔ **Android auto-backup copies the search-API token to Google.** `AndroidManifest.xml` does not set `allowBackup`, and `search_api_config.json` stores the token in plaintext.
- ✔ **The mobile biometric gate fails open on any native error** (`frontend lib/biometric.ts:19-21` returns true from the catch). Fix: return true only on desktop.
- **The PIN minimum length is enforced only in the UI**, while the synced `_pinlock.json` allows offline guessing (Argon2 m=19 MiB, t=2). Fix: enforce a minimum in core, and raise the KDF cost or document the exposure. Also, unlock recovery accepts a stale `base_body` without telling the user (`app/pinlock.rs:238-240`).
- **`note_neighbors` returns ciphertext summaries for locked neighbours** (`app/commands.rs:436`). This bypasses the `NoteDto` redaction.

## Crashes and hangs
- ✔ **A local-AI worker panic, or a search during local generation, freezes the app.** The worker thread has no `catch_unwind` (`local_ai.rs:142`). After a panic, every `submit_query` or `submit_llm_job` blocks in `recv()` forever. Search holds the book mutex across `submit_query` (`tauri commands/search.rs:43`), and the worker runs all LLM jobs before queries (`local_ai.rs:439-446`), so even without a panic, a search during local generation freezes every book command until the generation finishes. A JoinError leaves the job in Running (`commands/llm.rs:323-325`). Fix: catch_unwind per job, release the book guard before `submit_query`, and give queries their own lane.
- ✔ **A malformed nonce panics under the book mutex.** `XNonce::from_slice` panics if the slice is not 24 bytes (`pinlock/notecrypt.rs:53`, `keycheck.rs` `verify_pin`), and that poisons the mutex for every later command.
- ✔ **The embedding sidecar header's dimension is checked against itself.** `embeddings/sidecar.rs:165,245-252` passes the header value as "expected", so a corrupt or synced sidecar can reach `Vec::with_capacity(~u32::MAX)` and abort the process.
- ✔ **OAuth token refresh has no timeout.** `reqwest::blocking::Client::new()` at `tauri commands/sync.rs:2140,2204` runs while `sync_lock` and the book mutex are held. A stalled connection then hangs sync, and every book command, permanently.
- ✔ **Cloud LLM model-list and connection-test commands are sync `fn`s** (`tauri commands/cloud_llm.rs:129-153`). They run blocking HTTP on the main thread and freeze the UI for 15-30 s against an unreachable server.

## Functional bugs
- ✔ **Opening a cloud notebook syncs even when the book's sync is disabled** (`tauri commands/sync.rs:976-1008,1051`). Only the upload path checks `config.sync.enabled`.
- ✔ **Cloud LLM credentials: saving one field on a cold cache drops the other.** `merge_cached_credentials` (`tauri commands/cloud_llm.rs:707-721`) seeds `None` for the field that was not edited, and `credentials_for` trusts the cache over the vault. The result is 401s or "not configured" until restart.
- ✔ **An LLM result with "store as commentary" unchecked cannot be applied or viewed.** No frontend code calls `acceptLlmJobResult`, and the tray only opens the note. Either remove the option or render the proposal with an Apply button.
- ✔ **Cloud LLM replies cut off at 2048 tokens are accepted as complete.** No `stop_reason` or `finish_reason` is read (`tauri commands/cloud_llm.rs:760,827-852`). This is the cloud side of the known local item. Grammar and Rewrite prompts also put `Title:` and `Summary:` lines in the text whose reply replaces the body verbatim (`llm/prompts.rs:110-123`).
- ✔ **Pack export never reports skipped locked notes.** Rust sends `skippedLockedNotes` (camelCase), but `types.ts:1137` and `PacksView.tsx:91` read `skipped_locked_notes`. The test mock uses the same wrong key.
- **Import-as-book (`PacksView.tsx:263`) swaps the book without resetting per-book UI.** The load-issues banner, the Sidebar's cloud provider (so Sync attaches book B to book A's provider), the PIN status, the active world, and the LLM job tray all carry over. Fix: `<Workspace key={book.path}>` plus the closeBook reset.
- ✔ **Notebook delete never shows its result or cloud-cleanup errors.** `closeBook()` unmounts SettingsView before `flash` or `reportError` runs (`SettingsView.tsx:298-313`).
- ✔ **Some async UI actions swallow errors:** create note, import image, and create drawing (`App.tsx:711-730`); the startup updater; CategoryView save (`CategoryView.tsx:23-38`, no catch); and the Stats "Download model" and "Queue stale" buttons (`StatsView.tsx:475-478`).
- **Delete notebook does not take `sync_lock`**, so an in-flight pass can recreate the deleted folder (`tauri commands/sync.rs:914`).
- **OAuth connect:** the fixed-port listener stays bound for 5 minutes after an abandoned attempt, so Reconnect fails with address-in-use (`:444`). Any stray connection to that port also ends the flow (`:2247`).
- **One unparseable cloud `_book.md` or manifest hides every cloud notebook** (`tauri commands/sync.rs:666,691`).
- **Non-atomic state files.** `cloud-provider.json`, `cloud-sync-connected-providers.json`, and the managed-sync state are written with `fs::write` (`tauri commands/sync.rs:1266,1347`, `sync/managed.rs:557-575`). A truncated file then blocks every cloud command. Fix: use `write_atomic`, and treat a bad file as absent.
- **Table CSV loses carriage returns** (`app/commands.rs:1122`: `\r` is dropped even inside quotes and is not quoted on write).
- **`delete_category` and its auto-cleanup count usage only from notes that parse** (`app/commands.rs:974`). A category used only by a broken note is deleted. Auto-cleanup also does one full book scan per bare category on every save (`:1030`).
- **Category, `_book.md`, and `_config.yaml` rewrites drop unknown keys.** This extends the known note-frontmatter item. Add a `#[serde(flatten)] extra` to each.
- **Stale embedding vectors keep ranking after edits.** `NoteVectors.stale` is set but never read (`embeddings/repository.rs:86-92`). Also, `RuntimeCache` has a single slot, so embedder and LLM jobs evict each other and the multi-GB decoder reloads (`local_ai.rs:419-429,541-591`).
- **Kanban:**
  - Unchecking any category hides every uncategorized note (`kanbanModel.ts:66`).
  - Enter on a card's status menu bubbles up and opens the note (`KanbanBoard.tsx:378-380`).
- **Request races with no sequence guard:**
  - WorldView overlay and backdrop (`WorldView.tsx:46-59`).
  - UnsortedQueue's private and archived toggles (`UnsortedQueue.tsx:97-109`).
- **MCP:** notifications such as `notifications/initialized` get a `-32601` error instead of `202`, and `ping` is unsupported (`tauri server/mcp.rs:165`). Strict clients may reject the handshake.
- **pdf-import silently drops pages whose text extraction fails** (`plugins/pdf-import/src/lib.rs:23`).

## Release and CI
- **Unconfirmed: `release.yml` builds `latest.json` from three parallel matrix jobs** that use `includeUpdaterJson` against one draft release (`:184-186`). If tauri-action merges per job, a platform entry can be lost. Generate it once in a final job.
