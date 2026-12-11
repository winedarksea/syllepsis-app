# Button migration (temporary — delete when every row is done)

Moves view-local button classes onto the shared primitives in `styles/buttons.css`
(`.btn`, `.btn--primary`, `.btn--ghost`, `.btn--danger`, `.btn--danger.btn--primary`, `.btn--sm`,
`.btn--icon`, `.segmented`, `.segmented__item`). Settings (`sv-btn*`) and the Notebox options
sheet Done button are already migrated and are the reference examples.

## Procedure for every row

1. In each listed TSX file, replace the **Old class** token in `className` with the **New
   classes**. Keep any other tokens on that element (state classes, test hooks) unless the row
   says otherwise. Template-literal conditionals keep their condition; only the class text
   changes (e.g. `` `pk-tab ${on ? 'active' : ''}` `` → `` `segmented__item ${on ? 'is-active' : ''}` ``).
2. **Keep as** column:
   - `—` → remove the old class from TSX and **delete every CSS rule whose selector targets it**
     (base, `:hover`, `:disabled`, `.active`, and its entry in shared selector lists).
   - `old-class { decl; … }` → keep the old class token in TSX *after* the primitives, and reduce
     its CSS to exactly the listed declarations (delete all others, including its `:hover` /
     `:disabled` rules unless also listed). Rules listed under "also keep" stay verbatim except
     for the stated edit.
3. Remove the class from `App.css`'s shared `@media (pointer: coarse)` list
   (`.sidebar-item, .picker-btn, .sc-new-btn, .bv-export-btn, .stats-refresh-btn { min-height: 44px }`)
   when you migrate it; `.btn` already enforces `--touch-target-min` on coarse pointers. Delete
   the rule once its list is empty.
4. Re-grep tests (`*.test.tsx`, `components/confirmDialogTestHelpers.tsx`) and
   `scripts/android-device-test/cdp.mjs` for the old class. If a test or the device script uses
   it as a selector, keep the old class as a bare hook (no CSS) rather than editing the test's
   intent.
5. Never add `!important`; primitives load before view CSS, so equal-specificity view rules win.
6. Gate: `cd frontend && npm run build && npm test && npm run lint`.

Colour notes: `--color-danger` (with `#c0392b` fallback) is retired — destructive = `.btn--danger`.
Filled accent buttons use `--color-accent-strong` through `.btn--primary`; never set
`--color-accent` / `--color-accent-hover` fills locally.

**WU3-owned files** (`editor/EditorHeader.tsx`, `components/Sidebar.tsx`, `BookPicker.tsx`,
`views/BookView.tsx`, and `components/ConfirmDialog.tsx` if WU3's Dialog replaces it): run those
rows only after WU3 has merged, and re-check the class still exists first. Rows are marked **[after WU3]**.

## A. Migrate — action buttons

| # | Old class | New classes | Keep as (local modifier) | TSX files | CSS file(s) |
|---|---|---|---|---|---|
| 1 | `picker-btn` + `picker-btn-primary` | `btn btn--primary` | `picker-btn { width: 100%; }`; also keep `.path-picker .picker-btn { width: auto; white-space: nowrap; }` | BookPicker.tsx **[after WU3]**, bookWizards.tsx, editor/CommentaryPanel.tsx, editor/LlmToolsMenu.tsx, editor/MergeDialog.tsx, editor/SplitDialog.tsx, views/duplicates/MergePreviewDialog.tsx | App.css |
| 2 | `picker-btn` + `picker-btn-secondary` (or `picker-btn` alone) | `btn` | same as row 1 | BookParentFolderField.tsx, BookPicker.tsx **[after WU3]**, CloudBookWizard.tsx, bookWizards.tsx, editor/CommentaryPanel.tsx, editor/LlmToolsMenu.tsx, editor/MergeDialog.tsx, editor/SplitDialog.tsx, views/duplicates/DraftWithAiButton.tsx, views/duplicates/MergePreviewDialog.tsx, views/duplicates/MergePreviewSections.tsx | App.css |
| 3 | `picker-retry` | (stays with row 2's classes) | `picker-retry { width: auto; margin-top: var(--sp-3); }` (unchanged) | BookPicker.tsx **[after WU3]** | App.css |
| 4 | `picker-settings-btn` | `btn btn--ghost btn--icon` | `picker-settings-btn { position: absolute; top: var(--sp-4); right: var(--sp-4); }` | BookPicker.tsx **[after WU3]** | App.css |
| 5 | `bv-export-btn` | `btn` | — (on the TOC toggle keep `bv-toc-toggle` and its two `display` rules unchanged) | views/BookView.tsx **[after WU3]** | views/BookView.css, App.css coarse list |
| 6 | `cv-edit-btn` | `btn` | — | views/CategoryView.tsx | views/CategoryView.css |
| 7 | `cv-edit-btn cv-edit-btn-primary` | `btn btn--primary` | — | views/CategoryView.tsx | views/CategoryView.css |
| 8 | `cv-delete-toggle` | `btn btn--ghost btn--icon btn--sm` | `cv-delete-toggle` keeps only `.cv-delete-toggle:hover:not(:disabled) { color: var(--color-error); }` | views/CategoryView.tsx | views/CategoryView.css |
| 9 | `cv-edit-toggle` | `btn btn--ghost btn--icon btn--sm` | `cv-edit-toggle { margin-left: auto; }` | views/CategoryView.tsx | views/CategoryView.css |
| 10 | `confirm-dialog-cancel` | `btn` | keep token as test hook, no CSS | components/ConfirmDialog.tsx **[after WU3]** | components/ConfirmDialog.css: delete `.confirm-dialog-actions button` |
| 11 | `confirm-dialog-accept` | `btn btn--primary`; when `destructive` → `btn btn--danger btn--primary` (conditional in TSX) | keep token as test hook, no CSS; delete `.confirm-dialog-destructive .confirm-dialog-accept` | components/ConfirmDialog.tsx **[after WU3]** | components/ConfirmDialog.css |
| 12 | `dg-run-btn` | `btn btn--primary` | — | views/Diagnostics.tsx | views/Diagnostics.css |
| 13 | `dr-action` | `btn` | — | views/duplicates/DuplicatePairCard.tsx | views/duplicates/DuplicateReview.css |
| 14 | `dr-action dr-action-primary` | `btn btn--primary` | — | views/duplicates/DuplicatePairCard.tsx | views/duplicates/DuplicateReview.css |
| 15 | `dr-refresh` | `btn` | — | views/duplicates/DuplicateReview.tsx | views/duplicates/DuplicateReview.css |
| 16 | `editor-tool-btn` (with `drawing-link-note-btn`) | `btn btn--sm` | keep `drawing-link-note-btn` as bare hook (it has no CSS) | editor/DrawingEditor.tsx | editor/Editor.css |
| 17 | `editor-banner-action` | `btn btn--sm` | keep token as bare hook (no CSS today) | editor/Editor.tsx | — |
| 18 | `gv-advanced-toggle` | `btn btn--ghost btn--sm` | — | views/GraphControls.tsx | views/GraphView.css |
| 19 | `kb-status-menu-button` | `btn btn--ghost btn--icon btn--sm` | `kb-status-menu-button { margin-left: auto; }`; also keep `.kb-star + .kb-status-menu-button { margin-left: 0; }` | views/KanbanCard.tsx | views/KanbanBoard.css |
| 20 | `llm-job-apply-btn` | `btn btn--primary btn--sm` | — (its rule had `!important`; delete it) | components/LlmJobTray.tsx | App.css |
| 21 | `llm-job-cancel-btn` | `btn btn--ghost btn--sm` | keep token as bare hook | components/LlmJobTray.tsx | App.css: delete `.llm-job-actions button` (keep `.llm-job-actions` itself) |
| 22 | other `.llm-job-actions` buttons (no class: Dismiss etc.) | `btn btn--ghost btn--sm` | — | components/LlmJobTray.tsx | App.css |
| 23 | `llm-job-history-btn` | `btn btn--ghost btn--sm` | — | components/LlmJobTray.tsx | App.css |
| 24 | `mdd-danger` | `btn btn--danger btn--primary` | keep token as bare hook | components/MassDeletionDialog.tsx | components/MassDeletionDialog.css: delete `.mdd-actions .mdd-danger` |
| 25 | other `.mdd-actions` buttons (no class) | `btn` | — | components/MassDeletionDialog.tsx | components/MassDeletionDialog.css: delete `.mdd-actions button` and `.mdd-actions button:disabled` |
| 26 | `overlap-banner-dismiss` | `btn btn--sm` | `overlap-banner-dismiss { flex-shrink: 0; }` | editor/OverlapBanner.tsx | editor/OverlapBanner.css |
| 27 | `page-header-menu` | `btn btn--ghost btn--icon` | `page-header-menu { display: none; flex: 0 0 auto; }`; also keep `@media (max-width: 900px) { .page-header-menu { display: inline-flex; } }` | components/PageHeader.tsx | components/PageHeader.css; in views/NoteboxHeader.css drop `.notebox-header .page-header-menu` and `…:focus-visible` from the shared selector (see row 28) |
| 28 | `notebox-options-trigger` | `btn btn--ghost btn--icon` | `notebox-options-trigger { position: relative; flex: 0 0 auto; min-inline-size: var(--notebox-control-size); min-block-size: var(--notebox-control-size); }`; also keep `.notebox-options-trigger[aria-expanded='true'] { color: var(--color-text); background: var(--color-accent-subtle); }`. Delete `border-radius: 50%`, `border: 0`, the `:active` and hover rules | views/NoteboxHeader.tsx | views/NoteboxHeader.css |
| 29 | `pk-btn` | `btn` | `pk-btn { margin: var(--sp-2) 0 var(--sp-5); }` | views/PacksView.tsx | views/PacksView.css |
| 30 | `pk-btn pk-btn-primary` | `btn btn--primary` | same as row 29 | views/PacksView.tsx | views/PacksView.css |
| 31 | `pk-tab` (+ `active`) | `segmented__item` (+ `is-active` instead of `active`) | — ; container `pk-tabs` gets `segmented pk-tabs` and `.pk-tabs` drops `display`/`gap` (delete the rule) | views/PacksView.tsx | views/PacksView.css |
| 32 | `pv-undo` | `btn btn--sm` | — | views/PrivacyView.tsx | views/PrivacyView.css |
| 33 | `tv-undo` | `btn btn--sm` | — | views/TrashView.tsx | views/TrashView.css |
| 34 | `rc-toggle` | `btn btn--ghost btn--sm` | `rc-toggle { margin-bottom: var(--sp-2); }` | components/RelatedCarousel.tsx | components/RelatedCarousel.css |
| 35 | `sc-btn` | `btn` | — | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 36 | `sc-btn sc-btn-primary` | `btn btn--primary` | — | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 37 | `sc-btn sc-btn-danger` | `btn btn--danger` | — | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 38 | `sc-new-btn` | `btn btn--primary` | — | views/StyleCardsView.tsx | views/StyleCardsView.css, App.css coarse list |
| 39 | `sc-back-btn` | `btn btn--ghost` | `sc-back-btn` keeps only `display` declarations wherever they appear (incl. inside `@media (max-width: 640px)`); delete colour/padding/radius/min-height/hover | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 40 | `sc-add-exemplar-btn` | `btn btn--sm` | — | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 41 | `sc-remove-btn` | `btn btn--ghost btn--icon btn--sm` | `sc-remove-btn` keeps only `.sc-remove-btn:hover:not(:disabled) { color: var(--color-error); }` (rewrite selector from `:hover`) | views/StyleCardsView.tsx | views/StyleCardsView.css |
| 42 | `stats-refresh-btn` | `btn` | `stats-refresh-btn { white-space: nowrap; }` | views/StatsView.tsx, views/stats/LocalAiSection.tsx | views/StatsView.css, App.css coarse list |
| 43 | `table-ctrl-btn` | `btn btn--sm` | keep token; delete the base/hover/disabled rules in editor/Editor.css; keep `.editor-compact-tools .table-ctrl-btn { … }` in editor/EditorLayout.css unchanged (phone toolbar keeps its fixed 44px floor on any pointer) | editor/TableGridEditor.tsx | editor/Editor.css, editor/EditorLayout.css |
| 44 | `ti-btn` | `btn` | — ; rewrite `.ti-field-row .ti-btn { flex-shrink: 0; }` → `.ti-field-row .btn { flex-shrink: 0; }` | views/text-import/{CategorySuggestPanel,DuplicateHint,ImportControls,LlmImportPanel,TextImportView}.tsx | views/text-import/TextImportView.css |
| 45 | `ti-btn ti-btn-primary` | `btn btn--primary` | — | views/text-import/ImportControls.tsx, LlmImportPanel.tsx | views/text-import/TextImportView.css |
| 46 | `ti-btn ti-btn-small` | `btn btn--sm` | — | views/text-import/CategorySuggestPanel.tsx, LlmImportPanel.tsx | views/text-import/TextImportView.css |
| 47 | `ti-show-all` (with `ti-btn`) | `btn` | `ti-show-all { margin-top: var(--sp-3); align-self: center; }` (unchanged) | views/text-import/TextImportView.tsx | views/text-import/TextImportView.css |
| 48 | `ti-duplicate-untick` (with `ti-btn`) | `btn btn--sm` | `ti-duplicate-untick { margin-left: auto; }` | views/text-import/DuplicateHint.tsx | views/text-import/TextImportView.css |
| 49 | `ti-icon-btn` | `btn btn--icon` | `ti-icon-btn { margin-left: auto; }`; also keep `.ti-preview-item-header .ti-icon-btn { margin-left: 0; }` | views/text-import/CategorySuggestPanel.tsx, PreviewItemCard.tsx | views/text-import/TextImportView.css (it shares a selector list with `.ti-btn`; delete that list rule) |
| 50 | `ti-accept-btn` / `ti-accept-btn-on` (with `ti-icon-btn`) | as row 49 | keep both tokens; keep `.ti-accept-btn-on { color: var(--color-accent); }` unchanged | views/text-import/PreviewItemCard.tsx | views/text-import/TextImportView.css |
| 51 | `tv-btn` | `btn` | — | views/TrashView.tsx | views/TrashView.css |
| 52 | `tv-btn tv-btn--danger` | `btn btn--danger` | — | views/TrashView.tsx | views/TrashView.css |
| 53 | `upm-btn` | `btn` | — | components/UnlockPinModal.tsx | components/UnlockPinModal.css |
| 54 | `upm-btn upm-btn-primary` | `btn btn--primary` | — | components/UnlockPinModal.tsx | components/UnlockPinModal.css |
| 55 | `wlh-apply` | `btn btn--primary btn--sm` | `wlh-apply { align-self: flex-start; }` | components/WorldLocationHelper.tsx | components/WorldLocationHelper.css |
| 56 | `wv-create-button` | `btn btn--primary` | keep token as hook; remove it from the `!important` active rule | views/WorldView.tsx | views/WorldView.css |
| 57 | `wv-import-button` | `btn` | `wv-import-button { justify-self: start; }` (unchanged) | views/WorldView.tsx | views/WorldView.css |
| 58 | `wv-world-tab` (+ `active`) | `btn` | `.wv-world-tab.active { border-color: var(--color-accent); color: var(--color-accent); background: var(--color-accent-subtle); }` (no `!important`) | views/WorldView.tsx | views/WorldView.css |
| 59 | buttons inside `.wv-header-actions`, `.wv-stage-toolbar`, `.wv-dialog` (no class) | `btn` (toggles keep their `active` token) | delete the three `… button` / `… button:hover` rules; rewrite `.wv-header-actions button.active` → `.wv-header-actions .btn.active { border-color: var(--color-accent); color: var(--color-accent); background: var(--color-accent-subtle); }` (no `!important`) | views/WorldView.tsx, views/WorldStage.tsx | views/WorldView.css |
| 60 | `sv-segmented` / `sv-segment` (+ `active`) | container `segmented sv-segmented`, items `segmented__item` (+ `is-active`) | `sv-segmented { display: inline-grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); }`; keep `sv-segmented` in the `@container settings` width list; replace `.sv-segment` with `.segmented__item` in that container query's min-height list | views/SettingsView.tsx | views/settings/SettingsControls.css |
| 61 | `sv-filter-toggle` (+ `active`) | `btn btn--sm`; when active add `btn--primary` instead of `active` | `sv-filter-toggle { flex-shrink: 0; white-space: nowrap; }` | views/SearchView.tsx | views/SearchView.css |
| 62 | `sv-filter-clear` | `btn btn--ghost btn--sm` | `sv-filter-clear` keeps only `.sv-filter-clear:hover:not(:disabled) { color: var(--color-error); }` | views/SearchView.tsx | views/SearchView.css |
| 63 | `sv-theme-delete` | `btn btn--ghost btn--sm` | `sv-theme-delete` keeps only `.sv-theme-delete:hover:not(:disabled) { color: var(--color-error); }` | views/SettingsView.tsx | views/SettingsView.css |
| 64 | `uq-card-suggestion-accept` | `btn btn--ghost btn--sm` | `uq-card-suggestion-accept { min-block-size: 48px; min-inline-size: 48px; color: var(--color-text); font-size: inherit; font-weight: 600; }` | views/PlacementSuggestionLine.tsx | views/UnsortedQueue.css |
| 65 | `wizard-close` | `btn btn--icon` | — ; also delete `.sv-launch .wizard-close` media rule in views/SettingsView.css | bookWizards.tsx | App.css, views/SettingsView.css |
| 66 | `tracked-book-forget` | `btn` | `tracked-book-forget { align-self: center; margin-right: var(--sp-3); }` | BookPicker.tsx **[after WU3]** | App.css |
| 67 | `dp-priority-btn` (`aria-pressed`) | `segmented__item` | `dp-priority-btn { flex: 1; }`; container `dp-priority-group` gets `segmented dp-priority-group` (keep its existing layout rules; drop any border/radius declarations it has) | editor/MetaPanel.tsx | editor/Editor.css |
| 68 | `dp-date-clear` | `btn btn--ghost btn--sm` | `dp-date-clear { flex-shrink: 0; }`; `.dp-date-clear:hover:not(:disabled) { color: var(--color-error); }` | editor/MetaPanelParts.tsx | editor/Editor.css |
| 69 | `gv-mode-segments` / `gv-preset-group` buttons (+ `active`) | container gets `segmented` before its class; buttons `segmented__item` (+ `is-active` instead of `active`) | delete `… button`, `button:last-child`, `button:hover`, `button.active` rules; keep `.gv-preset-group` / `.gv-mode-segments` container layout declarations other than border/radius | views/GraphControls.tsx | views/GraphView.css |
| 70 | `gv-timeline-color` buttons (+ `active`) | `btn btn--sm` | rewrite `.gv-timeline-color button.active` → `.gv-timeline-color .btn.active` with its existing declarations | views/GraphControls.tsx | views/GraphView.css |
| 71 | `kb-section-tabs` buttons (+ `active`) | `btn` | `.kb-section-tabs .btn { flex: 1; }`; rewrite `.kb-section-tabs button.active` → `.kb-section-tabs .btn.active` with its existing declarations | views/KanbanBoard.tsx | views/KanbanBoard.css |
| 72 | banner buttons: `.note-load-issues-banner button`, `.workspace-notice-banner button`, `.bv-repair-callout button`, `.editor-repair-banner button` (no class) | `btn btn--sm` | rewrite each to `<container> .btn { flex-shrink: 0; }`; delete their `:hover` rules | workspaceBanners.tsx, WorkspaceNoticeBanner.tsx, CloudReconnectNoticeBanner.tsx, views/book/BookBlockView.tsx, editor/Editor.tsx | App.css, views/BookView.css, editor/Editor.css |
| 73 | `.editor-locked-actions button` (no class) | first button `btn btn--primary btn--sm`, others `btn btn--sm` | delete all four `.editor-locked-actions button…` rules | editor/Editor.tsx | editor/Editor.css |
| 74 | `.editor-pinlock-placeholder button` (no class) | `btn btn--primary` | delete `.editor-pinlock-placeholder button { min-height: 44px; }` | editor/EditorChrome.tsx | editor/EditorLayout.css |

## B. Do NOT migrate (reason)

| Class / selector | Files | Reason |
|---|---|---|
| `editor-save-btn` (+ `is-dirty`) | editor/EditorHeader.tsx | Stateful save indicator whose dirty fill is the signal; WU3 owns EditorHeader. Revisit after WU3. |
| `editor-header-icon`, `editor-commentary-btn`, `editor-header-back`, `editor-header-focus`, `editor-header-mode-trigger`, `editor-header-more-trigger` | editor/EditorHeader.tsx | WU3 is restructuring the header (compact-mode `:is(...)` sizing rules depend on these). Candidate mapping after WU3: `btn btn--ghost btn--icon`. |
| `.editor-mode-switcher button` | editor/EditorHeader.tsx | Source of `.segmented`; WU3 owns the file. After WU3: container `segmented`, items `segmented__item`. |
| `editor-header-menu-item`, `.editor-header-mode-menu button`, `sidebar-new-menu-item`, `kb-menu-action`, `.kb-status-menu button`, `.editor-toolbar-menu-panel button`, `editor-syntax-item`, `.editor-autocomplete-menu button` | EditorHeader.tsx, Sidebar.tsx, KanbanBoard.tsx, KanbanCard.tsx, Toolbar.tsx, editorLexicalPlugins.tsx | Menu items, not buttons; WU3's OverflowMenu replaces them. |
| `sidebar-sync-btn` (+ `--busy`), `sidebar-theme-btn`, `sidebar-switch-book`, `sidebar-show-hidden`, `sidebar-new-note`, `sidebar-new-caret`, `sidebar-mobile-close`, `sidebar-desktop-collapse`, `sidebar-item` | components/Sidebar.tsx | WU3 owns Sidebar; sync button carries a CSS tooltip (`::after`) and busy animation; `sidebar-item` is navigation. Revisit after WU3 (`sidebar-switch-book` → `btn btn--sm` is the likely mapping). |
| `mobile-sidebar-toggle`, `mobile-sidebar-backdrop`, `desktop-sidebar-tab` | Workspace.tsx | Fixed-position app chrome with safe-area offsets and z-index ladder; not an in-flow button. |
| `.editor-format-toolbar button` (+ `active`), `.editor-find-bar button`, `.commentary-panel-header button`, `.commentary-detail-header button`, `open` | editor/Toolbar.tsx, editor/EditorChrome.tsx, editor/CommentaryPanel.tsx | Dense icon toolbars with format-active semantics and their own touch floor; `.btn` borders/padding would break the strip. |
| `.gv-camera-controls button` | views/GraphCanvas.tsx, views/TimelineCanvas.tsx | Stacked map zoom control with shared borders; canvas overlay chrome. |
| `gv-switch`, `sv-toggle` (+ `on`) | views/GraphControls.tsx, views/KanbanBoard.tsx, views/settings/SettingsFields.tsx | Switch controls (knob + track), not buttons. |
| `stats-tab` (+ `active`) | views/StatsView.tsx | Underlined tab bar — a different pattern from `.segmented`; leave until a shared tabs primitive exists. |
| `dg-link`, `dg-review-link`, `pv-name`, `tv-name`, `gv-model-download`, `ti-link-btn`, `wlh-toggle-btn`, `overlap-banner-link`, `bv-publish-link`, `meta-chip-link`, `dr-note-link` | Diagnostics.tsx, PrivacyView.tsx, TrashView.tsx, GraphView.tsx, DuplicateHint.tsx, WorldLocationHelper.tsx, OverlapBanner.tsx, BookView.tsx, MetaPanel.tsx, DuplicatePairCard.tsx | Link-styled inline text actions. A `.btn--link` variant would be needed; out of scope. |
| `pv-cap`, `dp-modifier-chip`, `dp-privacy-chip*`, `dp-privacy-preset`, `dp-status-chip`, `editor-category-chip`, `meta-chip-x`, `ti-chip-remove`, `sv-chip`, `sv-facet`, `sv-facets-more` | PrivacyView.tsx, MetaPanel.tsx, MetaPrivacySection.tsx, EditorHeading.tsx, MergeDialog.tsx, PreviewItemCard.tsx, SearchView.tsx | Chips/toggle tags, not buttons. |
| `sv-menu-item`, `sv-menu-back`, `sv-theme-card`, `sv-hit-open`, `cloud-book-row`, `tracked-book-main`, `dr-list-item*`, `rc-card`, `rc-label`, `commentary-card`, `commentary-error`, `editor-merge-row`, `dp-section-head`, `meta-panel-toggle`, `editor-details-toggle`, `uq-card` | SettingsLayout.tsx, SettingsView.tsx, SearchView.tsx, CloudBookWizard.tsx, BookPicker.tsx, DuplicateReview.tsx, RelatedCarousel.tsx, CommentaryPanel.tsx, DrawingEditor.tsx, MetaPanelParts.tsx, MetaPanel.tsx, EditorHeading.tsx, NoteboxRow.tsx | Whole-row / card / disclosure hit targets. Candidates for `styles/list-row.css` (`.list-row__body`), not `.btn`. |
| `wizard-close` in launch screens | — | Migrated (row 65); listed here only to note `.sv-launch` overrides are removed with it. |
