import { useCallback, useEffect, useMemo, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { Icon } from '../../components/Icon';
import { PageHeader } from '../../components/PageHeader';
import type {
  NoteDto,
  PluginDescriptor,
  TextImportOptions,
  TextImportFrontmatter,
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
import { partialImportMessage } from './partialImportMessage';
import { useImportLlmSplit } from './useImportLlmSplit';
import {
  toBackendImportItem,
  toEditableImportItems,
  type EditableImportItem,
} from './previewItemKeys';
import './TextImportView.css';

const DISCARD_PREVIEW_EDITS_PROMPT =
  'Replacing the preview discards your edits to it (titles, bodies, removed notes, categories, AI choices). Continue?';
const COMMIT_SUCCEEDED_LOCK_REASON =
  'These notes were imported. Re-run the preview to import again.';

/// One-line summary of the file-level frontmatter applied to every imported note, e.g.
/// "created 2024-01-02 · 3 tags · status done · 2 aliases". Empty string when nothing applies.
function frontmatterSummary(fm: TextImportFrontmatter | null | undefined): string {
  if (!fm) return '';
  const parts: string[] = [];
  if (fm.created) parts.push(`created ${fm.created.slice(0, 10)}`);
  if (fm.updated) parts.push(`updated ${fm.updated.slice(0, 10)}`);
  if (fm.tags.length) parts.push(`${fm.tags.length} tag${fm.tags.length === 1 ? '' : 's'}`);
  if (fm.status) parts.push(`status ${fm.status.replace(/_/g, ' ')}`);
  if (fm.aliases.length) parts.push(`${fm.aliases.length} alias${fm.aliases.length === 1 ? '' : 'es'}`);
  return parts.join(' · ');
}

const TEXT_FILTER = [
  { name: 'Text or Markdown', extensions: ['txt', 'md', 'markdown'] },
  { name: 'All files', extensions: ['*'] },
];

const DEFAULT_OPTIONS: TextImportOptions = {
  split_mode: 'smart',
  detect_headings: true,
  detect_lists: true,
  detect_tables: true,
  detect_code_blocks: true,
  convert_indented_lists: false,
  outline_promote_min_lines: 6,
  outline_promote_min_chars: 400,
  outline_promote_max_depth: 3,
  outline_category_min_children: 2,
  outline_group_loose_lines: true,
};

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
  /** Set only after a fully successful commit: re-committing the same preview would duplicate notes. */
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
    backendItems,
    previewGeneration,
    onError: setError,
    onChoiceEdited: markPreviewEdited,
  });
  const resetLlmState = llmSplit.reset;
  const uncheckSavedProposals = llmSplit.uncheckSavedProposals;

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

  /** True when there is nothing to lose, or the user agreed to drop their preview edits. */
  const confirmDiscardPreviewEdits = useCallback(
    () => !previewHasEdits || window.confirm(DISCARD_PREVIEW_EDITS_PROMPT),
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
      setNotice(`Loaded ${picked.split('/').pop() ?? 'file'}.`);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  const choosePluginFile = useCallback(async () => {
    if (!activePlugin) return;
    if (!confirmDiscardPreviewEdits()) return;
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
        `${activePlugin.name}: previewed ${nextPreview.items.length} note${nextPreview.items.length === 1 ? '' : 's'} from ${picked.split('/').pop() ?? 'file'}.`,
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
    if (!confirmDiscardPreviewEdits()) return;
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
    || !preview
    || commitLockReason !== null
    || commitItems.length === 0
    || (placementMode === 'category' && !placementCategory.trim())
    || (placementMode === 'after_note' && !placementNoteId);

  /**
   * Drops saved items from the preview so a retry cannot save them twice. Editable items are removed
   * by key; their positions shift, so the AI split starts over (as removeItemAt does). Saved AI
   * proposals are only unchecked, which leaves the rest of the split intact.
   */
  const removeSavedCommitEntries = useCallback((savedEntries: ImportCommitEntry[]) => {
    const savedItemKeys = new Set<string>();
    const savedProposals: { chunkIndex: number; proposalIndex: number }[] = [];
    savedEntries.forEach(({ source }) => {
      if (source.kind === 'editable_item') {
        savedItemKeys.add(source.preview_item_key);
      } else {
        savedProposals.push({ chunkIndex: source.chunk_index, proposalIndex: source.proposal_index });
      }
    });
    if (savedItemKeys.size > 0) {
      setItems((current) => current.filter((item) => !savedItemKeys.has(item.preview_item_key)));
      setPreviewHasEdits(true);
      resetLlmState();
    } else if (savedProposals.length > 0) {
      uncheckSavedProposals(savedProposals);
    }
  }, [resetLlmState, uncheckSavedProposals]);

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
      if (report.failure) {
        removeSavedCommitEntries(savedCommitEntriesFor(report.imported_item_positions, commitEntries));
        messages.push(partialImportMessage(report));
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
  }, [commitDisabled, commitEntries, commitItems, openEditor, placement, preview, removeSavedCommitEntries, setCategories, setUnsortedCount]);

  const existingCategoryNames = useMemo(() => categories.map((c) => c.name), [categories]);
  const knownCategoryNames = useMemo(() => {
    const names = new Set(existingCategoryNames);
    items.forEach((item) => item.categories.forEach((category) => names.add(category)));
    preview?.categories.forEach((category) => names.add(category.name));
    return [...names].sort();
  }, [existingCategoryNames, items, preview]);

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
            onSourceChange={(nextSource) => {
              if (!confirmDiscardPreviewEdits()) return;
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
            categories={categories}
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
                    <p className="ti-frontmatter-summary">
                      Frontmatter: {frontmatterSummary(preview.frontmatter)}
                    </p>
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
