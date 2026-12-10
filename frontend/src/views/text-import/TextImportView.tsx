import { useCallback, useEffect, useMemo, useState } from 'react';
import { pickedFileDisplayName } from '../../lib/pickedFileDisplayName';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { useStore } from '../../lib/store';
import { categoriesForPickers } from '../../lib/categoryVisibility';
import { Icon } from '../../components/Icon';
import { PageHeader } from '../../components/PageHeader';
import type {
  NoteDto,
  PluginDescriptor,
  TextImportOptions,
  TextImportPlacement,
  TextImportPreview,
  TextImportPreviewItem,
  TextImportReport,
} from '../../types';
import { ImportControls, TEXT_SOURCE, type PlacementMode } from './ImportControls';
import { PreviewItemCard } from './PreviewItemCard';
import { CategorySuggestPanel } from './CategorySuggestPanel';
import { LlmImportPanel } from './LlmImportPanel';
import {
  assembleImportCommitItems,
  savedCommitEntriesFor,
  type ImportCommitEntry,
} from './assembleImportCommitItems';
import * as commitOutcome from './commitOutcome';
import { remainingItemsAfterPartialCommit } from './partialCommitRemainder';
import { useImportLlmSplit } from './useImportLlmSplit';
import { useImportDuplicateCheck } from './useImportDuplicateCheck';
import {
  toBackendImportItem,
  toEditableImportItems,
  type EditableImportItem,
} from './previewItemKeys';
import { DEFAULT_OPTIONS, TEXT_FILTER, frontmatterSummary } from './textImportDefaults';
import './TextImportView.css';

const DISCARD_PREVIEW_EDITS_PROMPT =
  'Replacing the preview discards your edits to it (titles, bodies, removed notes, categories, AI choices). Continue?';
const COMMIT_SUCCEEDED_LOCK_REASON =
  'These notes were imported. Re-run the preview to import again.';

/** Previews beyond this many items render compact cards behind a "show all" gate. */
const LARGE_PREVIEW_THRESHOLD = 800;
const RENDER_CAP = 200;

export function TextImportView() {
  const { categories, setCategories, setUnsortedCount, openEditor } = useStore();
  const [sourceText, setSourceText] = useState('');
  const [options, setOptions] = useState<TextImportOptions>(DEFAULT_OPTIONS);
  const [preview, setPreview] = useState<TextImportPreview | null>(null);
  const [items, setItems] = useState<EditableImportItem[]>([]);
  const [notes, setNotes] = useState<NoteDto[]>([]);
  const [importPlugins, setImportPlugins] = useState<PluginDescriptor[]>([]);
  const [source, setSource] = useState<string>(TEXT_SOURCE);
  const [placementMode, setPlacementMode] = useState<PlacementMode>('unsorted');
  const [placementCategory, setPlacementCategory] = useState('');
  const [placementNoteId, setPlacementNoteId] = useState('');
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [showAll, setShowAll] = useState(false);
  /** Bumped per applied preview; keys items and remounts per-preview panels. */
  const [previewGeneration, setPreviewGeneration] = useState(0);
  const [previewHasEdits, setPreviewHasEdits] = useState(false);
  /** Set after a fully successful commit, or a part-way one whose saved notes cannot be traced
   * back to the preview: re-committing would then duplicate notes. */
  const [commitLockReason, setCommitLockReason] = useState<string | null>(null);

  useEffect(() => {
    api.listNotes().then(setNotes).catch(console.error);
    api
      .listPlugins()
      .then((plugins) => setImportPlugins(plugins.filter((p) => p.kind === 'import_source')))
      .catch(console.error);
  }, []);

  const activePlugin = useMemo(
    () => importPlugins.find((p) => p.id === source) ?? null,
    [importPlugins, source],
  );

  const backendItems = useMemo<TextImportPreviewItem[]>(() => items.map(toBackendImportItem), [items]);
  const itemKeys = useMemo(() => items.map((item) => item.preview_item_key), [items]);
  const markPreviewEdited = useCallback(() => setPreviewHasEdits(true), []);
  const llmSplit = useImportLlmSplit({
    items,
    previewGeneration,
    onError: setError,
    onChoiceEdited: markPreviewEdited,
  });
  const resetLlmState = llmSplit.reset;
  const duplicateCheck = useImportDuplicateCheck(items, previewGeneration);

  const applyPreview = useCallback((nextPreview: TextImportPreview) => {
    const nextGeneration = previewGeneration + 1;
    setPreviewGeneration(nextGeneration);
    setPreview(nextPreview);
    setItems(toEditableImportItems(nextPreview.items, nextGeneration));
    setShowAll(false);
    setPreviewHasEdits(false);
    setCommitLockReason(null);
    resetLlmState();
  }, [previewGeneration, resetLlmState]);

  /** Resolves true when there is nothing to lose, or the user agreed to drop their preview edits. */
  const confirmDiscardPreviewEdits = useCallback(
    async () => !previewHasEdits || requestConfirmation({
      message: DISCARD_PREVIEW_EDITS_PROMPT,
      confirmLabel: 'Discard edits',
      destructive: true,
    }),
    [previewHasEdits],
  );

  const chooseFile = useCallback(async () => {
    const picked = await openDialog({
      multiple: false,
      title: 'Choose text or Markdown file',
      filters: TEXT_FILTER,
    });
    if (!picked || typeof picked !== 'string') return;
    setBusy(true);
    try {
      const text = await api.readTextImportFile(picked);
      setSourceText(text);
      setNotice(`Loaded ${pickedFileDisplayName(picked)}.`);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  const choosePluginFile = useCallback(async () => {
    if (!activePlugin) return;
    if (!(await confirmDiscardPreviewEdits())) return;
    const exts = activePlugin.import_extensions.length > 0 ? activePlugin.import_extensions : ['*'];
    const picked = await openDialog({
      multiple: false,
      title: `Choose a ${activePlugin.name} file`,
      filters: [{ name: activePlugin.name, extensions: exts }, { name: 'All files', extensions: ['*'] }],
    });
    if (!picked || typeof picked !== 'string') return;
    setBusy(true);
    try {
      const nextPreview = await api.previewPluginImport(activePlugin.id, picked, options);
      applyPreview(nextPreview);
      setError(null);
      setNotice(
        `${activePlugin.name}: previewed ${nextPreview.items.length} note${nextPreview.items.length === 1 ? '' : 's'} from ${pickedFileDisplayName(picked)}.`,
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [activePlugin, applyPreview, confirmDiscardPreviewEdits, options]);

  const runPreview = useCallback(async () => {
    if (!sourceText.trim()) {
      setError('Paste or choose text before previewing.');
      return;
    }
    if (!(await confirmDiscardPreviewEdits())) return;
    setBusy(true);
    try {
      const nextPreview = await api.previewTextImport(sourceText, options);
      applyPreview(nextPreview);
      setError(null);
      setNotice(`Previewed ${nextPreview.items.length} note${nextPreview.items.length === 1 ? '' : 's'}.`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [applyPreview, confirmDiscardPreviewEdits, options, sourceText]);

  const updateOption = useCallback(<K extends keyof TextImportOptions>(key: K, value: TextImportOptions[K]) => {
    setOptions((current) => ({ ...current, [key]: value }));
  }, []);

  const updateItemAt = useCallback((position: number, patch: Partial<EditableImportItem>) => {
    setItems((current) => current.map((item, index) => (index === position ? { ...item, ...patch } : item)));
    setPreviewHasEdits(true);
  }, []);

  const removeItemAt = useCallback((position: number) => {
    setItems((current) => current.filter((_, index) => index !== position));
    setPreviewHasEdits(true);
    // Chunk item positions are now stale; the AI panel starts over.
    resetLlmState();
  }, [resetLlmState]);

  const applySuggestion = useCallback((name: string, itemKeys: string[]) => {
    const targetKeys = new Set(itemKeys);
    setItems((current) =>
      current.map((item) => {
        if (!targetKeys.has(item.preview_item_key)) return item;
        if (item.categories.includes(name) || item.category_context === name) return item;
        return { ...item, categories: [...item.categories, name] };
      }),
    );
    setPreviewHasEdits(true);
    setNotice(`Added #${name} to ${itemKeys.length} note${itemKeys.length === 1 ? '' : 's'}.`);
  }, []);


  // ── Commit assembly: per-chunk side selection decides which items land ──

  const commitEntries = useMemo<ImportCommitEntry[]>(
    () => assembleImportCommitItems({
      items,
      chunkByPosition: llmSplit.chunkByPosition,
      chunkSides: llmSplit.chunkSides,
      llmJobs: llmSplit.jobs,
      proposalChecks: llmSplit.proposalChecks,
    }),
    [items, llmSplit.chunkByPosition, llmSplit.chunkSides, llmSplit.jobs, llmSplit.proposalChecks],
  );
  const commitItems = useMemo<TextImportPreviewItem[]>(
    () => commitEntries.map((entry) => entry.item),
    [commitEntries],
  );

  const placement = useMemo<TextImportPlacement>(() => {
    if (placementMode === 'category') {
      return { kind: 'category', category: placementCategory };
    }
    if (placementMode === 'after_note') {
      return { kind: 'after_note', note_id: placementNoteId };
    }
    return { kind: 'unsorted' };
  }, [placementCategory, placementMode, placementNoteId]);

  const commitDisabled =
    busy
    || llmSplit.running
    || llmSplit.chunksAreStale
    || !preview
    || commitLockReason !== null
    || commitItems.length === 0
    || (placementMode === 'category' && !placementCategory.trim())
    || (placementMode === 'after_note' && !placementNoteId);

  /**
   * After a part-way failure, keeps exactly the unsaved notes as a fresh, editable preview so a
   * retry cannot save any note twice (see remainingItemsAfterPartialCommit).
   */
  const replacePreviewWithUnsavedRemainder = useCallback((savedEntries: ImportCommitEntry[]) => {
    const nextGeneration = previewGeneration + 1;
    const remainingItems = remainingItemsAfterPartialCommit(
      {
        items,
        chunkByPosition: llmSplit.chunkByPosition,
        chunkSides: llmSplit.chunkSides,
        llmJobs: llmSplit.jobs,
        proposalChecks: llmSplit.proposalChecks,
      },
      commitEntries,
      savedEntries,
      nextGeneration,
    );
    setPreviewGeneration(nextGeneration);
    setItems(remainingItems);
    // The remainder cannot be reproduced by re-running the preview, so it counts as edited.
    setPreviewHasEdits(true);
    resetLlmState();
  }, [commitEntries, items, llmSplit.chunkByPosition, llmSplit.chunkSides, llmSplit.jobs, llmSplit.proposalChecks, previewGeneration, resetLlmState]);

  const commitImport = useCallback(async () => {
    if (!preview || commitDisabled) return;
    setBusy(true);
    let report: TextImportReport;
    try {
      report = await api.commitTextImport({
        items: commitItems,
        categories: preview.categories,
        placement,
        frontmatter: preview.frontmatter ?? null,
      });
    } catch (e) {
      // An Err means nothing was written, so the preview stays editable and retrying is safe.
      setError(String(e));
      setBusy(false);
      return;
    }
    const messages: string[] = [];
    try {
      if (report.failure && report.imported.length > 0) {
        // Lock before resolving the report: if the saved positions cannot be traced back (the
        // call below throws), the preview must not stay retryable with saved notes still in it.
        setCommitLockReason(commitOutcome.unmatchedPartialCommitLockReason(report));
        replacePreviewWithUnsavedRemainder(savedCommitEntriesFor(report.imported_item_positions, commitEntries));
        setCommitLockReason(null);
        messages.push(commitOutcome.partialImportMessage(report));
      } else if (report.failure) {
        messages.push(commitOutcome.partialImportMessage(report));
      } else {
        // Every item is on disk; another Import of this preview would duplicate all of them.
        setCommitLockReason(COMMIT_SUCCEEDED_LOCK_REASON);
        setPreviewHasEdits(false);
        setNotice(`Imported ${report.imported.length} note${report.imported.length === 1 ? '' : 's'}.`);
      }
      if (report.first_note_id) openEditor(report.first_note_id);
    } catch (e) {
      messages.push(`Imported, but updating the preview failed: ${String(e)}`);
    }
    try {
      const [freshCategories, freshUnsorted] = await Promise.all([
        api.allCategories(),
        api.unsortedNotes(),
      ]);
      setCategories(freshCategories);
      setUnsortedCount(freshUnsorted.length);
    } catch (e) {
      messages.push(`Imported, but refreshing the sidebar failed: ${String(e)}`);
    } finally {
      setError(messages.length > 0 ? messages.join(' ') : null);
      setBusy(false);
    }
  }, [commitDisabled, commitEntries, commitItems, openEditor, placement, preview, replacePreviewWithUnsavedRemainder, setCategories, setUnsortedCount]);

  const existingCategoryNames = useMemo(() => categories.map((c) => c.name), [categories]);
  // Datalist suggestions: hidden categories are left out, but names the preview already uses stay.
  const knownCategoryNames = useMemo(() => {
    const names = new Set(categoriesForPickers(categories).map((c) => c.name));
    items.forEach((item) => item.categories.forEach((category) => names.add(category)));
    preview?.categories.forEach((category) => names.add(category.name));
    return [...names].sort();
  }, [categories, items, preview]);

  const largePreview = items.length > LARGE_PREVIEW_THRESHOLD;
  const visibleItems = largePreview && !showAll ? items.slice(0, RENDER_CAP) : items;

  return (
    <div className="ti-root">
      <PageHeader
        title="Note Import"
        secondary={
          <p className="ti-subtitle">Bring in text from a paste, a file, or an import plugin, preview the split, then import as notes.</p>
        }
      />

      {notice && <div className="ti-notice" onClick={() => setNotice(null)}>{notice}</div>}
      {error && <div className="ti-error" onClick={() => setError(null)}>{error}</div>}

      <div className="ti-body">
        <section className="ti-panel ti-controls-pane">
          <ImportControls
            source={source}
            importPlugins={importPlugins}
            activePlugin={activePlugin}
            onSourceChange={async (nextSource) => {
              if (!(await confirmDiscardPreviewEdits())) return;
              setSource(nextSource);
              setPreviewHasEdits(false);
              setCommitLockReason(null);
              setPreview(null);
              setItems([]);
              resetLlmState();
            }}
            sourceText={sourceText}
            onSourceTextChange={setSourceText}
            onChooseFile={chooseFile}
            onChoosePluginFile={choosePluginFile}
            options={options}
            onOptionChange={updateOption}
            placementMode={placementMode}
            onPlacementModeChange={setPlacementMode}
            placementCategory={placementCategory}
            onPlacementCategoryChange={setPlacementCategory}
            placementNoteId={placementNoteId}
            onPlacementNoteIdChange={setPlacementNoteId}
            categories={categoriesForPickers(categories, placementCategory ? [placementCategory] : [])}
            notes={notes}
            busy={busy}
            onPreview={runPreview}
            commitDisabled={commitDisabled}
            commitCount={commitItems.length}
            onCommit={commitImport}
          />
        </section>

        <section className="ti-panel ti-preview-pane">
          {preview ? (
            <>
              <div className="ti-preview-header">
                <div>
                  <h3>Preview</h3>
                  <p>
                    {commitItems.length} note{commitItems.length === 1 ? '' : 's'} ready.{' '}
                    {preview.categories.length} detected section{preview.categories.length === 1 ? '' : 's'}.
                  </p>
                  {frontmatterSummary(preview.frontmatter) && (
                    <>
                      <p className="ti-frontmatter-summary">
                        Frontmatter: {frontmatterSummary(preview.frontmatter)}
                      </p>
                      <p className="ti-frontmatter-summary">
                        Tags and dates apply to every note. Status and aliases apply to the first
                        note only.
                      </p>
                    </>
                  )}
                  {commitLockReason && <p className="ti-warning">{commitLockReason}</p>}
                </div>
              </div>

              <div className="ti-preview-scroll">
                {preview.categories.length > 0 && (
                  <div className="ti-category-row">
                    {preview.categories.map((category) => (
                      <span key={category.name} className="ti-chip">#{category.name}</span>
                    ))}
                  </div>
                )}

                {preview.warnings.map((warning) => (
                  <div key={warning} className="ti-warning">{warning}</div>
                ))}
                {[duplicateCheck.checkError, duplicateCheck.coverageNotice].filter(Boolean).map((line) => (
                  <p key={line} className="ti-frontmatter-summary">{line}</p>
                ))}

                <CategorySuggestPanel
                  key={previewGeneration}
                  items={backendItems}
                  itemKeys={itemKeys}
                  existingCategories={existingCategoryNames}
                  onApply={applySuggestion}
                  onError={setError}
                />

                <LlmImportPanel
                  enabled={llmSplit.enabled}
                  onEnabledChange={llmSplit.setEnabled}
                  routeStatus={llmSplit.routeStatus}
                  promptOverride={llmSplit.promptOverride}
                  onPromptOverrideChange={llmSplit.setPromptOverride}
                  chunkMaxChars={llmSplit.chunkMaxChars}
                  onChunkMaxCharsChange={llmSplit.setChunkMaxChars}
                  chunks={llmSplit.chunks}
                  jobs={llmSplit.jobs}
                  chunkSides={llmSplit.chunkSides}
                  proposalChecks={llmSplit.proposalChecks}
                  running={llmSplit.running}
                  chunksAreStale={llmSplit.chunksAreStale}
                  chunkingError={llmSplit.chunkingError}
                  onRetryChunking={llmSplit.retryChunking}
                  progress={llmSplit.progress}
                  items={items}
                  onRunAll={llmSplit.runAll}
                  onRunChunk={llmSplit.runChunk}
                  onCancel={llmSplit.cancel}
                  onSideChange={llmSplit.setSide}
                  onProposalCheckChange={llmSplit.setProposalCheck}
                />

                <datalist id="ti-known-categories">
                  {knownCategoryNames.map((category) => (
                    <option key={category} value={category} />
                  ))}
                </datalist>

                <div className="ti-preview-list">
                  {visibleItems.map((item, position) => (
                    <PreviewItemCard
                      key={`${item.index}-${position}`}
                      item={item}
                      displayNumber={position + 1}
                      compact={largePreview}
                      duplicateMatches={duplicateCheck.matchesFor(item)}
                      confirmLeavePreview={confirmDiscardPreviewEdits}
                      onChange={(patch) => updateItemAt(position, patch)}
                      onRemove={() => removeItemAt(position)}
                    />
                  ))}
                </div>

                {largePreview && !showAll && (
                  <button className="ti-btn ti-show-all" onClick={() => setShowAll(true)}>
                    Show all {items.length} items
                  </button>
                )}
              </div>
            </>
          ) : (
            <div className="ti-preview-empty">
              <Icon name="visibility" size={32} />
              <p>Preview will appear here once you run an import.</p>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
