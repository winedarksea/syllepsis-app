# UI & Views

## Core Views

### Book View
Sorted notes rendered as a single continuous document. The primary reading and writing surface for polished content. See [core-concepts.md](core-concepts.md) for the sorting model.

- **Contents** lists chapters indented by depth and highlights the current one.
- **Arrange** (beside Contents) lists each chapter's notes with Move up, Move down and Move… (the Place in book dialog). Every move is checked first with the backend's placement preview. The neighbour preview is shown before anything is written, and a move that would also re-point notes the user was not shown is refused. Undo is offered in a toast. Drag is not built yet. Each chapter also links to "n unplaced notes tagged #x", which opens the Notebox focused on that category.
- **Completion log** (header overflow menu) is read-only. It lists finished tasks grouped by completion date, with Cancelled kept separate, and keeps the dated history of completions, handoffs and reopenings.

### Hybrid Book-Tree-Graph View (large screens)
Sorted notes in the main column; unsorted notes linked by shared categories branching off to the side. The side panel scrolls independently from the book column. Requires careful design given potentially many linked unsorted notes.

### Graph View
Notes as nodes with four organization lenses:

- **Categories** preserves the declared first-category grouping.
- **Pillars** uses a broad semantic projection and fixed-count clustering to reveal the book's main themes.
- **Communities** emphasizes local semantic neighborhoods and community detection to reveal tightly connected interests.
- **Density** identifies well-developed semantic regions while marking isolated notes as outliers.

Semantic-similarity edges are dashed and controlled by an interactive threshold. Links written in a note's text are solid lines, and book order has its own color. A link to a hidden, locked or deleted note draws nothing. Cluster regions are exploratory and never rewrite categories or note relationships. The canvas supports pan, zoom, title visibility controls, and advanced tuning for the active analysis mode.

Clicking a note or cluster selects it; opening it is an explicit button. With a selection, notes away from it are dimmed. The selected cluster's members are listed in a keyboard-reachable panel, each with an excerpt, why it belongs there and what it is (Procedure, Table…). The camera and selection survive a trip to the editor and Back, per book, in memory. "Name this cluster" previews and then adds a category to every member, with a per-note report. It never changes book order.

**Collect** gathers notes and passages from Search, Related and the Graph for the current session only. "Draft with n links" writes one note that links them, with imported sources listed apart from your own notes and carrying their page.

### Category View
Starts at the category level rather than the note level. Users browse categories first and drill into notes from there.

### Notebox (capture and placement)
Dedicated view for quick notes awaiting organization. Focused on categorizing, deduplicating, and refining raw captures into the overall structure.

- **Scopes:** Recent, To place (not in the book and not kept as reference), Uncategorized, and This import ("8 of 23 sorted · Resume later"). This import groups an import batch by category, with counts. Unresolved questions about its notes are a separate count that opens them. "Sorted" is derived from the notes' current state (placed, kept as reference, merged, or trashed); no counter is written to notes.
- **Compare:** with exactly two notes selected, **Compare…** shows them side by side (stacked on phones). A possible repeat's row offers **Compare…** with the note it repeats. Closing returns to the same group, selection and scroll position. The comparison can flag a question for review, or open the merge preview; neither note changes until a merge is confirmed.
- **Filters dialog:** includes Sources / My notes. A category focus opened from Book View shows as a clearable chip.
- **Rows:** show a task status menu, a source badge, and Place in book.
- Each book remembers its last view and Notebox scope. A new book starts on Notebox ▸ Recent.

### Tasks View
A sidebar view with List and Board layouts over every note that has a task status: Open, In progress, Needs clarification, Deferred, Done, Cancelled. Changing a status writes metadata only, never the body. Done or Cancelled stamps `dates.completed`, and reopening clears it. Choosing Done on a task with unchecked items offers **Finish with follow-up**. That creates a new to-do holding the chosen unfinished items and a link back, and only then marks the original done. The original's body is never edited, and a retry reuses the follow-up instead of creating a second one. Plain Done with nothing unchecked stays one click. On a phone, the Board remembers the column you were in.

### Search View
See [search.md](search.md) for full search details. Once a search is entered, the results are shown as a web of related content centered on the query. Options to:
- Start a chat with an LLM using selected context
- Click into notes to read or edit

Each hit lists its matching **passages**: heading, excerpt and match kind. Opening a passage lands on it in Read mode and shows "2 of 2" to step between matches. A hit's menu can copy or insert a link to the note or passage. Filters, including Sources / My notes, live in a Filters dialog like the Notebox's. The header button reads "Filters (n)" when n filters are on. Active filters always show as removable chips, and the dialog has "Clear all filters". Changes apply as they are made, and Done closes the dialog. On a phone the dialog opens as a bottom sheet. The search request sent to core is unchanged.

### Note Peek and the reading trail
Related notes, links and duplicate hints open a **peek**: a read-only preview that keeps the current view and draft in place, with Open as an explicit step. A peek opened on a search passage scrolls to it and marks it; a table shows its header and first rows. Back follows a reading trail. It skips stops whose note was merged away, trashed or deleted, and returns to Search with focus restored.

**Passage links.** Each matching passage in Search has its own copy-link control, and the editor's lookup (⌘K while writing) lists the passages under each note. Both link to the passage's section. When the passage has no heading, or its heading repeats in the note, they offer a link labelled as a note link instead, because a repeated heading's `#slug` depends on its position. The lookup searches words only; "Search by meaning" runs the full search on request.

### Phones (2026-12-13 Android review)
- **Back** closes one thing per press: the top dialog, menu, drawer or selection, then the open note, then the previous view. At the root it leaves the app. See [android.md](android.md#android-back-2026-12-13).
- **Dialogs and menus** fit the visible viewport above the soft keyboard. `Dialog sheet` docks as a bottom sheet at 640 px or less. Menus are fixed-position and flip up near the bottom edge.
- **Search** shows progress in a fixed slot under the query, so rows never shift. A re-rank that would move rows while you are touching, highlighting or focusing one waits behind **Updated results**.
- **Place in book** opens on the preview strip when there is a suggested anchor. Only **Change location** opens the filter and the keyboard.
- **Duplicate Review** (760 px or less) shows the selected pair first. A "4 of 31" queue picker sits in the header. Both excerpts appear with **Show context**, and the actions **Merge…, Link, Keep both, Skip** stay at the bottom. Keep both is the old Dismiss: it is synced, and it holds only until either note changes. Skip lasts for the session.
- **Task board** (single column): cards have **Move** (a status sheet) and a checklist sheet instead of drag. Filters open as sheets.
- **Tables**: the header row is sticky, and **Pin first column** is remembered per note for the session. On compact layouts a focused cell shows "Row · Column" in place of the table tools.
- **Editor while typing** (compact, keyboard open): the Related strip hides, and the property strip shrinks to status and position.
- **Notebox**: the Orphan badge is hidden in Recent. Filters offers "No incoming links or category (n)", counted in the current scope.
- **Import** lists only sources that can run here. On Android that is text only.

### Editor rail (wide screens)
At desktop widths the editor shows a rail with four sections:
- **Outline**, built from headings with the shared slug rule.
- **Related**, each with its reason (a shared category or similarity), opening a peek.
- **Links**, both "linked from" and "links to".
- **Commentary**, docked. Its empty state offers "Run fact-check". A stored fact-check shows its date, and "Text changed: check again" once the note differs from the text that was checked.

Phones and narrow windows keep the overlay instead.

### Import review and sources
Import keeps a resumable draft per book, in memory. A part-way failure stays on Import with edits intact, and a retry sends only the unsaved items under the same import batch. The preview has a section index. Over 60 notes it opens as groups (one per section, or runs of 50 notes without headings) with counts and the first and last note; one group opens at a time, and a category can go to a whole group or to the notes ticked in it. Duplicate hints peek at the matching note, labelled "In this import" or "Already in the book".

**Import as source** marks the notes as external material, recording the title, kind, file name and page range. Source notes show a badge such as "Chen et al. · PDF · p. 12". Clicking the badge lists everything from that source. Their commentary is labelled "My notes on this source", and a peek offers "Insert citation".

### Writing: linked notes and headings
**Insert ▸ New linked note** starts a separate thought from the caret. The open note is saved first, then the new note is made with a suggested (removable) category, linked at the caret and opened. A failed save starts nothing. Back returns to the sentence, with the link named after the new note and the caret after it. With text selected, Insert also offers **Extract selection…**.

On phones the header names the place Back goes to until the note's own title scrolls away, so only one title shows. **Headings…** (More menu) lists the headings to jump to or split at. The Related strip sits below the text, never over it.

### Knowledge Packs
Export starts with what will leave the book: chosen categories or the whole book, with the note count and exclusions from the exporter's own rules. PIN-locked notes are skipped unless you confirm readable copies. Import separates **Merge into this book**, which lists local edits first and skips them by default, from **Create new book…**, which waits for pending writes and stays put if one fails.

### Related Carousel
A note is displayed with similar notes surrounding it — similarity ranked by vector distance, with category membership used as an upweight.

### Constellation / Star Chart View
A visual "star chart" style display. Zooming into a cluster reveals a "solar system" style sub-view of a category and its notes.

### Spatial / Overlay View
Renders an [image-backed world](spatial-worlds.md#worlds) — a floorplan, a drawing, or any imported image — with an overlay of pins and clickable regions for notes and categories placed in it. Clicking a region (e.g. the `#kitchen` area of a floorplan) opens the linked notes or runs the category's [filtered sorted view](core-concepts.md#filtered-sorted-view). This is the primary lens for **mind palaces** and floorplan-tagged house books. Like the timeline, it is a view over location metadata, not a data type. Available in the first pass for image-backed worlds.

The same view renders Earth with a bundled Equal Earth country map. Earth and image worlds share
wheel zoom, drag pan, fit/reset, stable-size pins, cursor coordinates, and an optional numbered
grid. The header creates image worlds from existing or newly imported Picture/Drawing objects.

### Richer geographic maps (future)
Earth already supports offline country/world/continent views without tiles. Future work may add
optional projections or more physical/cultural layers, but street-level tile navigation remains
outside the intended precision. See [spatial-worlds.md](spatial-worlds.md#earth-map).

### Timeline View (future)
A future view that lays notes out along their date metadata. It is a UI view, not a data type — it renders the dates already stored on notes (see [object-types.md](object-types.md#date-metadata)).

### Stats Dashboard
Today the Overview tab opens with a progress row:
- **In book**: the share of notes placed in the book.
- **Categorized**: the share of notes that have a category.
- **Open tasks**, with its overdue count.

Percentages are whole numbers rounded down, so 99.6% shows as 99%, never 100%. The open and overdue counts both come from the Tasks list, which is read only while Overview is showing. Tile definitions live in `views/stats/statTiles.ts`.

Planned analytics:
- Vector alignment between views
- Note update times
- How often a note has been opened by the user
- How often a note has been retrieved by LLMs
- Other analytics used to rank note usefulness

### Diagnostics & Repair View
When there is nothing to fix, these views show an empty state with a next action:
- **Duplicate Review** offers "Open Diagnostics". It explains that a pair you keep both of (Keep both) stays out until either note changes, and a pair you link stays out while the link remains.
- **Questions**, a tab of Duplicate Review, lists open questions about two notes, flagged from a comparison or from a pair's **Flag for review…**. Each links to both notes (to the section when one was chosen) and can be compared, edited, resolved, reopened or deleted. On phones the tabs appear once a question exists. Questions are withheld while either note is locked, hidden or in the Trash, and locking a note with a PIN deletes its questions, after a warning that gives their number.
- **Diagnostics** offers "Run checks again", which shows as busy while the checks run.

Their error states do not offer a retry yet.

A dedicated tab grouping maintenance tools:
- **Broken links**: find and fix links that no longer resolve
- **Orphaned notes**: notes with no category or prior connection
- **Blind spot detection**: notes with the lowest vector similarity to their neighbors (suggests narrative gaps; see [llm-ai-features.md](llm-ai-features.md))

### LLM Management View
- Manage prompts and prompt templates
- Configure API tokens and provider connections
- Route specific task types (summarization, fact-check, etc.) to specific providers or local models

### Privacy & Policy View
A centralized UI for tagging categories as private or locked and configuring access control. See [privacy-security.md](privacy-security.md).

### Local Search API
Settings ▸ Search API lists the tools from the MCP catalogue and shows the active book and what is visible, with a sample result. REST and MCP search return the same response shape, with passages and source info. PIN-locked and hidden-category notes never appear in it.

### Read-Only Server View
A published website view (separate port from the edit view). Supports search and reading but not editing. Likely a PWA as well. The edit port stays private; the read-only port can be exposed to the internet.

## Adding Notes

Two entry points:
- **Insert between notes**: a "+" icon appears on hover near the link between two sorted notes, allowing a new note to be inserted in that position.
- **New unsorted note**: a "New Note" button creates an unsorted note. If another note is currently selected, the new note inherits its categories by default.

## Editing & Links

- Links between notes are written as `[Title](syllepsis://note/<id>)`, optionally with `#heading-slug` for a section. Type `@` or press ⌘K to insert one at the caret. Links survive renames and merges, and a link to a PIN-locked note shows "Locked note" instead of its title. Legacy `@<id>` mentions still work and render as links. Cross-book links are not supported yet.
- Links can point to sections inside a text object using markdown headers (e.g. `note-id#section-heading`). The general goal is to break large text into small individual objects, but section links exist for cases where keeping content together makes sense — e.g. importing an essay from a blog and preserving it as written.
- The long-term goal is WYSIWYG markdown. The initial POC does not require it.
- When a user drags or reorganizes notes inside a category on Android (touch), the UI supports drag-and-drop reordering.

## Device & Platform UX

- Editing views adapt to device size (laptop, tablet, phone).
- A common workflow: type on a laptop, then review and drag-reorganize on a tablet.
- New users with no books are prompted to download example books.
- Native spell check and auto-save on all platforms.

## Theming

Multiple themes supported, including custom user themes. Starting themes: light mode and dark mode. The first named visual direction is the [Nordic/Icelandic Material Design 3 theme](nordic-icelandic-style.md), which defines color, typography, shape, graph, book, and spatial-view treatment.

Icons/covers on each book for visual distinction.
Sync status (if linked to cloud) should be clearly displayed, likely a simple icon (green for all synced to cloud).
