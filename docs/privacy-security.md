# Privacy & Security

## Centralized Policy View

A dedicated UI panel provides a single place to manage:
- Tagging notes or categories with any of the three **privacy capabilities** below (or the **Private** preset that sets all three; see [sync-backup.md](sync-backup.md))
- Setting files or categories as **locked**
- Viewing and adjusting access control across the book
- Generally we want to expose as many settings as possible to the user, to give them full control (but many of these somewhat hidden to prevent overwhelming the user).

## Privacy capabilities

Privacy is split into three **independent** capabilities, so a note can (say) stay out of the public publish while remaining locally searchable. Both notes and categories carry all three:

- **Hidden** — kept out of the main UI and default views, and left out of the Markdown/HTML book export and of pack exports. Still searchable, and still included in the static-site publish, unless also flagged otherwise. On a category this flag means something narrower; see "Category hiding" below.
- **Excluded from search** — left out of search and RAG retrieval. May still appear in default views.
- **Excluded from publish** — added to `.gitignore` and withheld from the static-site / GitHub publish. Still visible and searchable locally. Always included in the full Google Drive backup — this capability only governs the *public* release surface.

### Category hiding

A category has two separate hiding flags:

- **Hidden** (`hidden`) hides only the category itself: it leaves the sidebar, the search facets and the category names the local REST/MCP API returns. Its notes stay visible everywhere. Category files written before this split keep `hidden: true` with this narrower meaning; nothing is migrated.
- **Hide tagged notes** (`hide_tagged_notes`) hides every note tagged with the category or one of its subcategories: out of default views, the book view and its Markdown/HTML export, the unsorted queue, the category's own page (which shows only "N notes hidden by this category"), the graph, maps, pack exports, the API, and search in every mode. Unlike a note-level hidden flag, the notes keep no search index rows or embedding sidecars; these are removed when the flag is turned on or a note is tagged into the category. The notes stay reachable from the Hidden notes view, each with a "Hidden by category X" badge (also shown in the editor header). Turning it on asks for confirmation and shows how many notes it will hide. Merging a hidden-by-category note into another note makes the target hidden too.
- **Hide tagged notes does not affect publish.** Hidden notes still publish, and so do notes a category hides. To keep a category's notes out of the static-site and git publish, use its **excluded from publish** flag.

A category file Syllepsis cannot parse has unknown flags, so it and its subcategories count as hidden, hiding their notes and excluded from search until the file parses again.

### The `private` preset

`private` is a convenience **preset**, not a separate flag: turning it on sets all three capabilities at once (hidden + excluded-from-search + excluded-from-publish; on a category also hide-tagged-notes), and turning it off clears them all. This is the one-click "make this fully private" action; the three capabilities remain individually toggleable for finer control.

### Git publish

The static-site publish copies into the site's `assets/` folder only the images that published notes embed; an image used only by a withheld or PIN-locked note is never copied.

A git publish carries exactly what the static-site publish withholds, worked out the same way: notes flagged excluded-from-publish, PIN-locked notes, excluded categories **and their subcategories**, notes tagged with any of those, and notes sitting inside an excluded chapter's section. Syllepsis lists every file holding that content in a managed block of the book's `.gitignore` (between the `# >>> syllepsis private (managed) >>>` and `# <<< syllepsis private (managed) <<<` markers): the note file, a Table note's `{id}.csv`, its commentary under `_commentary/` (sealed or not), images only those notes use (an image a public note also uses stays committable), the category files, and `_pinlock.json`. A note file Syllepsis cannot parse is listed too: its flags are unknown, so it is treated as private until it parses again. The block is rewritten whenever an exclude/private flag changes, on publish, and before every in-app git commit and push (git status only reads it and never changes the index). Lines outside the markers are yours and are never changed; if the file is not valid UTF-8 or has a start marker without an end marker, Syllepsis refuses to touch it and tells you which file to fix.

**Notes committed before they were made private.** `.gitignore` only stops *new* files from being added, so on each refresh Syllepsis also runs `git rm --cached` on every withheld file that is still tracked. The file stays on disk untouched; it just leaves the git index, and the next commit (the in-app commit includes it even when nothing else is selected) records its removal so later pushes no longer carry it. The in-app push checks every commit it would send (each commit not yet on any remote), not just the latest one, and refuses while any of them contains a withheld file, naming the commits and files. If only the latest commit carries them, commit once; if an earlier unpushed commit does, squash the unpushed work (e.g. `git reset --soft @{u}`, then commit) before pushing. **Git history is not rewritten:** every earlier commit, and any copy already pushed to a remote, still contains the note as it was. If that content must disappear from history, rewrite it yourself (e.g. `git filter-repo`) and force-push; Syllepsis does not do this for you.

**Repository scope and conflicts.** The in-app git commands only run when the book folder is its own repository root. A book nested inside a larger repository is refused (status says so) rather than committing into, or pushing, the enclosing repository; run `git init` in the book folder to give it its own. After a pull with conflicts, conflicted files are never pre-selected and commit is refused until the conflict is resolved, so conflict markers are not committed. A conflicted file is never untracked, even when it is private, because that would silently clear the conflict. The in-app pull fetches first and refuses when the incoming commits change a withheld file (git would otherwise overwrite the ignored file's text on disk with the remote's version); it then merges (or rebases, when `pull.rebase` is set) exactly the commit it checked.

### Legacy migration

Books written before the split stored a single `private: true` flag on a note's `lifecycle` or on a category. On load, that legacy flag is transparently expanded into all three capabilities, plus hide-tagged-notes on a category (matching its old meaning), and the legacy key is never written back. No user action is required, and a legacy private note keeps behaving exactly as before. (Cloud-sync behavior is intentionally untouched by this migration — see [sync-backup.md](sync-backup.md).)

## Locked Files

Locked notes are not intended to be easily edited. Two locking modes:

### Unlock Delay
Users can add commentary or propose a rewrite, but must wait a configurable period (e.g. 24 hours) before the proposed change can be merged as the official text. This protects users from impulsive edits (e.g. a late-night session corrupting carefully written notes).

### Fact-Check Gate
A note can require the fact-check LLM call to return a passing grade (e.g. `strong_evidence`) before a proposed rewrite can be merged.

## PIN-Locked Notes

One PIN per book encrypts a note's summary and body (XChaCha20-Poly1305, key derived with Argon2id). Locking also seals the note's commentary children (proposal and "previous version" bodies, merge-base copies of the note), purges its embedding, and replaces its CRDT history; unlocking reverses all of it. If unlock has to restore a body from an older plaintext copy because the stored ciphertext is damaged, the result says so (`recovered_from_stale_base`). Changing the PIN re-encrypts everything under the new key, rolls back on failure, and keeps a device-local journal (`_sync/`) so an interrupted change is finished the next time either PIN is entered. Book-wide PIN operations refuse to run while any note file fails to load.

AI tools (local or cloud) run on a PIN-locked note only while the session is unlocked and the user runs the tool on it explicitly; a note that is still locked is never sent. The result is stored as sealed commentary (body, merge-base text and both base hashes encrypted), is never auto-accepted, and applying it re-encrypts the note and seals the "previous version" footnote, so no plaintext copy reaches disk. The in-app job list drops the result text for such notes.

**Offline guessing.** `_pinlock.json` (the keycheck) is synced with the book, so anyone with a copy of the sync folder can try PINs offline against Argon2id (m=19 MiB, t=2) without any rate limit. The minimum is 4 characters, which is a floor, not a recommendation: a 4-digit PIN falls in seconds. Choose a long PIN or passphrase if the sync folder could be read by others.

**Biometric unlock (mobile).** On a phone, a successful biometric check can stand in for the PIN. Any biometric error (no sensor, nothing enrolled, lockout, plugin failure) falls back to the PIN prompt; the app never unlocks a book without one of the two checks. The PIN lock is meant to stop casual snooping on a device; locked notes still sync (encrypted at rest) to the user's own storage.

## Deletion Delay

Deleting or unlocking a note defaults to a 24-hour confirmation window. This is not about multi-user permissions — the assumption is one admin user — but about protecting users from themselves.

Deletion is implemented as "mark for deletion," with permanent removal after the configurable delay (default: 30 days for notes; runs on startup or user action). See [object-types.md](object-types.md#cleanup) for details.
