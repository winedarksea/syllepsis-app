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
- **A lost sidecar can duplicate the note body on the first merge.** It happens when an in-app save reseeds the sidecar first (`app/commands/save_reconcile.rs:35`), or when the local body already differs from the remote. Nothing is lost. Avoiding it needs a three-way merge with the remote sidecar as the base.
- **A stale but present Loro sidecar can still reuse op ids**, for example one restored from an old backup. It continues the device counter from its own version vector. Detect it, or mint a fresh epoch when its version vector is behind the remote's.
- **The Loro peer id is derived with `DefaultHasher`** (`crdt/loro_backend.rs`), which std does not guarantee stable across Rust releases. Counters are still safe, but a stable hash would keep peer ids fixed.
- **Sync local-apply gate does not cover external writers.** Since WU1 (2026-12-06), every local write made by a sync pass re-hashes the file under the book mutex (`sync/engine/local_apply_gate.rs`, tauri `book_mutex_gate.rs`). External editors do not take that mutex, so an external edit that lands between the gated re-hash and the atomic rename can still be overwritten. The local-AI worker's own `Book` writes `_embeddings/` without the mutex, and the legacy `ManagedCloudSyncEngine` writes are ungated.

## Privacy and security
- **An unreadable category file blocks all git operations** (commit, status, push, pull) and site publish, because its privacy flags are unknown (`app/publish.rs` `categories_refusing_unreadable_files`, added 2026-12-05). This fails closed, but the error says "refusing to publish" even for pull. A pull could also be what repairs the file. Consider a pull-only exemption and clearer wording.
- **No CSP is set** (`tauri.conf.json` has `"csp": null`). DOMPurify and the picked-file allowlist are the only barriers. Not addressed yet.
- **Sync can apply a remote lock-mode change directly**, which skips the local confirmation delay. Needs a design decision.
- **`embeddings/repository.rs` still writes embedding sidecars for notes excluded only through a category.** Fix: use `CategoryPrivacyFlags::note_may_have_search_artifacts`. Pack export also keeps its own copy of the hidden-category logic.
- **`unlock_book` silently recovers stale bodies when it resumes an interrupted rotation.** The other recovery paths now report this.

## Functional bugs
- **Pack "Duplicate" resolution never receives later pack updates.** Needs a design that maps pack ids to local ids.
- **Managed cloud sync only runs in `open_legacy_managed_cloud_book`.** Everyday sync uses the folder SyncEngine, so the whole-file exchange for locked notes only helps the legacy path. Decide whether to keep the legacy managed engine.
- **The managed sync manifest has no tombstones**, so purged notes come back (legacy managed engine only). The original item's "legacy cleanup deletes patches" half was refuted.
- **Whole-note cloud revisions are never pruned.** A head with the right size but corrupted bytes is skipped by other devices and never repaired automatically.
- **Sync folder edge cases:**
  - There is no "forget sync state" option for when the user points sync at a new, empty remote on purpose.
  - Renaming a notebook keeps the old remote folder name in use until the notebook is deleted.
  - SyncState is keyed by provider, not by remote folder.
  - The mass local-deletion guard (more than 2 files and more than 50% of the book) fails the pass, and the UI has no override.
- **Locked or unparseable sync conflict losers are kept as verbatim `.conflict-*.md.txt` files** that need manual recovery. Plaintext losers of lock-state conflicts go to the sync trash and expire.
- **Assets purge (F3): notes locked before `locked_asset_refs` existed keep the orphan sweep disabled.** This is safe and is only logged.
- **The plugin `note_write` capability has no caller** (`PluginHost::run_import_with_note_writes` is unused). Previews are read-only.
- **Category and `_book.md` rewrites drop body text below the frontmatter (partly fixed).** Unknown keys, including nested ones, now survive.
- Code that sets `lifecycle.lock` directly (pack import, sync) should go through `set_note_lock_at` so `lock_set_at` and pending-downgrade fields stay consistent.
- `update_note` runs inline tag extraction over a PIN-locked note's ciphertext body.
- Re-initialising `gen/android` drops the `allowBackup` setting; re-apply it after any re-init.

## Release and CI
- **No CI workflow runs `cargo test`, `clippy`, or the frontend tests.** Release tags build untested code. Add `ci.yml` and make the release job depend on it.
- **`release.yml` gaps:**
  - The tag version is not checked against `tauri.conf.json`.
  - Actions are pinned to tags, not SHAs.
  - `contents: write` and the signing secrets are available to the whole workflow.
  - Apple secrets are interpolated into shell source.
- **The rc updater rehearsal in `docs/release.md` cannot work**, because `releases/latest` excludes prereleases.
- **The bundled LLM manifest pins `revision: "main"`** (core `onnx/manifest.rs:262`). Models are checked by size only on load, never by sha256.
- **Unconfirmed: `latest.json` is built by three parallel matrix jobs** that use `includeUpdaterJson` against one draft release, so a platform entry may be lost. Generate it once in a final job.

## UI follow-ups
- PrivacyView says "unlocks <time>" for a pending downgrade to unlock delay.
- PacksView shows lifecycle-locked notes as "locally edited". Add a "locked" label.
- There is no notice for `NoteDto.body_recovered_from_stale_copy` or `PinChangeStatus.notes_recovered_from_stale_base`.
- tauri `commands/book.rs` and `sync/open.rs` discard `TrashPurgeOutcome.deletion_delay_rejected` and the orphan-sweep skip reasons with `let _ =`, so they only reach the log.
- The managed sync report has no UI beyond the keycheck-conflict notice.
- StatsView `togglePolicy` reverts silently when the device-policy update fails.
- A single Enter in the editor is now saved as a single newline (a line break, not a new paragraph), because blank lines are preserved. Confirm that this is the markdown behaviour we want.
- The UnsortedQueue "Include private" test failed once under heavy machine load and passed on rerun, so it is timing-sensitive.

# OPEN AFTER 2026-12-06 REVIEW (unification, merge/split, publish, import, API)
An outside review, with every item re-checked against the code on 2026-12-06. Paths use the same prefixes as above. Dropped from the review: section links in single/per-chapter publish point to the note rather than the section. That is deliberate (`publish/links.rs:10-15`, heading ids get de-duplication suffixes) and would need a per-note heading-id map. Print styling for the site is also dropped, because the single-file HTML export already prints.

## Near-duplicate unification workflow (roadmap)
Detection, merge and placement each exist but don't connect.
1. **Partial overlap is invisible.** Duplicates, related notes and the graph compare one centroid per note (`embeddings/note.rs` `from_sidecar`: full-note vector, else summary). The full-note embedding keeps only the head and tail of a long note (`embeddings/input.rs`), so a short capture repeating a middle paragraph never reaches `duplicate_similarity` (0.92). Chunk embedding (`embed_note`, `chunk_text`) is reached only from tests. The `note.rs` module doc still describes chunk parts and is out of date. There is no lexical signal.
   - Plan: per-paragraph vectors in the sidecar, best-passage matching, a shingle-containment check, and results that carry the matching passage and its book position.
2. **Nothing checks at capture.** `RelatedCarousel.tsx` fetches once per `noteId` (while a new note is still empty) and never refetches. Each save restarts the 60 s embed debounce (tauri `local_ai.rs` `enqueue_note`). Leaving the note does expedite (`note_editing_finished`), but only after the user has finished the capture.
   - Plan: expedite the first embed of a new note. When it lands, run a per-note "overlap candidates" query and show "possibly already in the book".
3. **Pair review is slow and never ends.** Diagnostics duplicates (`views/Diagnostics.tsx`) show two titles and a percentage: no content, no side-by-side, no dismiss. `MergeDialog` filters only on id, title and summary, never body text, and shows the first 40 by title.
   - Plan: a review queue showing both notes with the matched passages, and Merge / Link / Dismiss actions. Persist dismissals by id pair plus both content hashes, so a pair returns only if either note changes. Folds in the existing "side by side note comparison" idea above.
4. **Merge leaves the duplicate in the book** (decided 2026-12-06: trash + pointer). `merge_split.rs` joins bodies with `---` and saves only the target. Sources stay live, so the text appears twice and the pair stays flagged. Source titles are dropped from the merged body.
   - Plan: show an editable preview first. Once the target write succeeds, trash the sources (recoverable) and record a "merged into" pointer so links and `prior` edges to them resolve.
   - A "unify A and B" LLM task would fit the accept/reject flow. Today every `LlmTask` takes one note.
5. **Placement is manual.** The MetaPanel "after note" picker is a title-sorted `<select>` that defaults to `otherNotes[0]`, usually an "(untitled)" note, and untitled entries can't be told apart. UnsortedQueue cards show no suggested category, position or similar notes.
   - Plan: rank picker targets by similarity, and propose "insert after X" from the nearest already-sorted notes.
6. **Import and the agent API skip it.** Text import never compares items against existing notes (pack import matches by id only). MCP/REST expose five read-only tools (search, get_note, recent, core, by-category). Add related notes, duplicates, outline and unsorted.

## Merge and split bugs
- **Merge leaks private text.** Sources' `hidden` / `exclude_from_search` / `exclude_from_publish` flags and category privacy are neither checked nor carried over, so a hidden or excluded source's text becomes searchable and publishable inside the target (`merge_split.rs` ~80-107).
- **Merge does not de-duplicate source ids**, so the same id twice appends its body twice. The target-among-sources check is an exact string match, so the target under a stale slug (same ULID) gets past it.
- **Split offset units disagree.** `SplitDialog.tsx` and `Editor.tsx` send a UTF-16 index; core (`merge_split.rs` ~144) treats it as bytes. On non-ASCII text the cut lands early, or the split is refused with a confusing char-boundary error. No text is lost.
- **The split tail lands after the rest of the chain.** The tail's prior is the original note, but the original's existing successor is not re-pointed. Siblings sort by ULID (`sort/tree.rs` ~163), so the order becomes original → successor subtree → tail. The tail also always joins as `NewParagraph`, even when split from a list item.
- **Split copies `metadata.packs` onto the new tail**, so a note the pack never shipped claims pack membership. Merge also doesn't set `locally_modified` on pack targets. That flag is unused by pack classification (content hash), but it is inconsistent with `note_save.rs`.
- **MergeDialog merges hidden selections.** Notes ticked under an earlier query, or pushed past the 40-row limit, stay selected and are merged unseen. Only the "Merge N" count hints at them.

## Detection, related notes and graph bugs
- **Notes without an embedding show as "Empty notes".** Missing, unreadable and model-incompatible sidecars all become `NoteVectors::missing()` (zero vector, `stale: false`), which `search/engine.rs` diagnostics classes as empty. After a model change the whole book reads as empty.
- **The carousel's "% similar" is the category-boosted score**: `raw × category_upweight (1.25)`, capped at 1.0, so a raw 0.80 shows as 100%. The only cutoff is `raw > 0`, so all 8 slots always fill. Show the raw cosine and add a minimum.
- **The semantic graph falls back to categories permanently when one note is search-excluded.** `graph_analysis/mod.rs` ~118-131 falls back whenever `embedded_count < embeddable_count`. The corpus keeps `exclude_from_search` notes, which are never embedded. One stale (recently edited) note also triggers the fallback until it is re-embedded.
- **A body-only edit drops the note from vector search, related notes and the graph until re-embedded** (`embeddings/repository.rs` ~87: stale if either vector is stale). The summary vector has its own hash and is still valid; use it meanwhile.
- **The final save on leaving a note isn't awaited before `noteEditingFinished`** (`Editor.tsx` ~576-586). The expedited embed can read the previous version, and then the final save waits the full debounce.

## Book, export and publish bugs
- **Book view note links open the containing note.** `MarkdownRenderer` link clicks bubble to the note's `onClick` in `BookView.tsx` (~224) and the second `openEditor` wins. The same happens to cloze clicks and external links. Fix with `stopPropagation` in `renderedLinkClicks.ts`.
- **List-item notes are collapsed to one line** (`sort/book_render.rs` ~207 `single_line`), which breaks code fences and multi-paragraph bodies in markdown export, HTML export and every publish mode. The in-app BookView is unaffected.
- **`list_depth` is a `u8`** (`book_render.rs` ~147). 256+ consecutive list notes panic in debug and wrap in release.
- **Publish never copies assets**, so `![image](assets/…)` breaks. Pages under `chapters/` and `notes/` also need `../assets` rewriting. Locked and private notes' assets must stay withheld.
- **Recursion depth equals chain length** in `sort/tree.rs` `build_note` and `book_render.rs` `flatten_notes`. Callers are sync Tauri commands on the main thread (1 MB stack on Windows, 8 MB on macOS); REST/MCP run on ~2 MB blocking threads. A few thousand-note chain likely overflows (not measured). Make both iterative.
- Docs: `docs/privacy-security.md:15` says hidden notes stay out of "exports". Check that against the code and fix the line. Hidden notes still publishing is intended (decided 2026-12-06).

## Import bugs
- **Pack import overwrites a category file it cannot parse** (`app/pack/import.rs` ~463-473: any `read_category` error falls through to `write_category`). This loses user data and can drop `hidden` / `exclude_*` flags, making a private category publishable and git-committable. It is also reported as "created". Refuse on any error but NotFound, as `text_import/commit.rs` ~261-277 already does, and add a store-level guard like `write_world`'s.
- **The AI side of text import uses unticked and stale items.** Chunks are built from every item, ignoring `accepted` (`TextImportView.tsx` ~81, `previewItemKeys.ts`). They are rebuilt only when the item count or preview changes (`useImportLlmSplit.ts`), so title and body edits are ignored on the AI side.
- **`# Learning C#` becomes "Learning C"** (`app/text_import.rs` ~551 `trim_matches('#')`). Strip only a CommonMark closing sequence (preceded by a space), and only at the end.
- **File frontmatter is applied to every split note** (`text_import/commit.rs` ~312-332, by design per `frontmatter.rs`). Tags and dates are fine as provenance. Aliases ("Also known as…" in every empty summary) and status are wrong for fragments. Limit those to the first note, or show the scope in the preview with an opt-out.

## LLM and local API bugs
- **The API token is all zeros when `/dev/urandom` can't be read**, which is always the case on Windows (tauri `search_api_config.rs` ~49-56, errors ignored). Use `rand`/`getrandom` and fail loudly.
- **REST/MCP payloads leak private note ids**: `prior` (`app/dto.rs` ~89), `metadata.relative_to` and `forked_from` are passed unfiltered. Ids embed a title slug. `PriorRef::Category` can name a private category. Filter against the same visibility rule `query.rs` uses.
- **A category-suggest refusal becomes tags.** `parse_category_list` (`llm/service.rs` ~151-171) turns prose into `i-cannot-determine-the-category`, and auto-accept (off by default) would apply it. Cap token length and word count, and drop prose-like entries.
- **Manual accept of a body rewrite doesn't archive the old body.** Auto-accept writes a "Previous version" footnote (`app/llm/results.rs` ~169); `commentary/apply.rs` ~108 doesn't.
- **Cloud LLM gate** (decided 2026-12-06): any note may go to a cloud model when the user explicitly runs the tool on it and is authorised to view it. A locked note that hasn't been unlocked must never be sent. Today `refuse_pin_locked_note` (`app/llm.rs` ~349) refuses PIN-locked notes even after the user unlocks them, because the store holds ciphertext. To allow it, pass the session-decrypted text and re-encrypt any result. The fact-check gate auto-enqueues on proposal submit (`Editor.tsx` ~1024). That is acceptable because the user chose the gate, but it should follow the same rule.
- **"Generate from summary" is not marked stale when the summary changes** (`app/llm/results.rs` ~120-127 checks the summary hash only for Summarize). `base_summary_sha256` is already captured.
- **Queued LLM jobs bind to the book that is open when they finish**, not the one they were queued in (tauri `commands/llm/queued_jobs.rs` ~253). Usually this fails as "not found", losing the result. In a copied book or re-imported pack the ULIDs match and the result lands on the other book's note. Record the book root on the job.
- **Local LLM jobs have no cancel or timeout** (tauri `local_ai.rs` `submit_llm_job`, `queued_jobs.rs`; core `llm/onnx.rs` decode loop bounded only by `max_new_tokens` 2048). Dismiss only hides the result.
- **API search holds the book lock while waiting for the query embedding** (tauri `server/rest.rs` ~107, `mcp.rs` `call_search_tool`). In-app search releases it (`commands/search.rs`). Every book command stalls behind it.
- **Regenerating the API token races the old listener.** `ServerHandle::stop` only signals; `start` rebinds the same port immediately, giving EADDRINUSE (tauri `commands/serve.rs` ~84-91). The new token is saved and `enabled` stays true, so the API is down while settings say on. `set_search_api_enabled(true)` on a running server has the same race.
- **Graph layout changes every run.** umap-rs 0.4.5 takes no seed (OS RNG plus Hogwild threads), and the layout isn't cached (tauri `state.rs` `analyze_graph`). Cache the layout per corpus hash, or switch to a seedable implementation.

## Performance at book scale
- **Every embed job and query embed calls `Book::open`**, a full read and parse of every note and commentary file (tauri `local_ai/runners.rs` ~136-150). A re-embed sweep is N × N reads, and every search pays one full scan. Keep a cached `Book`/store in the worker.
- **Related notes and diagnostics rebuild the whole search engine, BM25 included, on every call** (`app/search.rs` `engine_for`), and neither uses BM25. `related_notes` runs on every note open, as a sync command holding the book lock (likely on the UI thread). Diagnostics is an on-demand O(N²·d) pass with an uncapped `duplicates` list.
- **The vector rank merge is quadratic** (`search/sqlite_index.rs` ~223 `iter_mut().find`). Rows are ordered by `note_index`, so comparing with the last entry makes it linear. Minor.

## Code size (files over 500 lines)
- `graph_analysis/mod.rs` magic numbers: mode UMAP neighbour defaults 50/8/15 and clamps (2,100), k-means (2,12), HDBSCAN (2,50), Louvain fallback `>= 4`, timeline paddings, percentiles and span cutoffs, no-signal placement offsets, and lane-layout consts duplicated inside two functions. Also `MAX_SEMANTIC_NEIGHBORS`, and `n_epochs` 250 in `algorithms.rs`. Move these into `GraphAnalysisRequest`/config alongside the split below.
- 23 unused `lib/api.ts` wrappers: builtinModelCacheStatuses, createBook, exportMarkdown, getCommentary, getLlmJob, getVersion, gitInit, gitPush, gitStageCommit, listImportLlmJobs, llmStatus, noteTokenCount, resolveLocation, setCategoryPrivate, setLocationLookupEntry, setNotePrivate, setPinHint, setPrior, startFileWatch, stopFileWatch, syncActivity, updateCommentary, uploadBookToCloud. Some (createBook, git*, setPrior) may be wanted UI that was never built: decide per wrapper whether to wire it up or delete it, together with its Tauri command.
- Frontend: `views/SettingsView.tsx` (1954), `editor/Editor.tsx` (1490; its save path is still inline and could move into a hook), `types.ts` (1468), `editor/DrawingEditor.tsx` (585), `views/SearchView.tsx` (531).
- Core: `graph_analysis/mod.rs` (1259), `app/text_import.rs` (768), `llm/onnx.rs` (718), `search/engine.rs` (686), `app/text_import/outline.rs` (666), `storage/book.rs` (584), `llm/service.rs` (527).
- Tauri: `commands/notes.rs` (615), `secrets.rs` (553), `commands/book.rs` (551).
