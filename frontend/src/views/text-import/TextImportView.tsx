import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { noteCountText } from '../../lib/noteCountText';
import { useStore } from '../../lib/store';
import { categoriesForPickers } from '../../lib/categoryVisibility';
import { Icon } from '../../components/Icon';
import { PAGE_HEADER_NARROW_SHELL_QUERY, PageHeader } from '../../components/PageHeader';
import { useMediaQuery } from '../../lib/useMediaQuery';
import type {
  NoteDto,
  TextImportOptions,
  TextImportPlacement,
  TextImportPreview,
  TextImportPreviewItem,
} from '../../types';
import { ImportActions } from './ImportActions';
import { ImportControls, TEXT_SOURCE } from './ImportControls';
import { useImportPluginList } from './useImportPluginList';
import { ImportPreviewGroupList } from './ImportPreviewGroupList';
import { IMPORT_PREVIEW_GROUPS_CONFIG } from './importPreviewGroups';
import { PreviewItemCard } from './PreviewItemCard';
import { CategorySuggestPanel } from './CategorySuggestPanel';
import { LlmImportPanel } from './LlmImportPanel';
import { ImportRecoveryPanel } from './ImportRecoveryPanel';
import { ImportPreviewHeader, ImportPreviewSections } from './ImportPreviewHeader';
import { useImportPreviewRunner } from './useImportPreviewRunner';
import {
  assembleImportCommitItems,
  type ImportCommitEntry,
  type ImportCommitSelection,
} from './assembleImportCommitItems';
import { useImportLlmSplit } from './useImportLlmSplit';
import { useImportDuplicateCheck } from './useImportDuplicateCheck';
import { useImportCommit } from './useImportCommit';
import { useImportDraftPersistence, type LatestImportViewState } from './useImportDraftPersistence';
import { draftFieldsForNewImport, emptyImportDraft, type ImportDraft } from './importDraftStash';
import { importCommitOriginFor } from './importBatchOrigin';
import { keepAsReferenceRequestField } from './importKeepAsReference';
import { importPreviewSections, previewCardAt, type ImportPreviewSection } from './importSectionIndex';
import { ImportReviewResumeCard } from '../import-review/ImportReviewResumeCard';
import { openImportReview } from '../import-review/openImportReview';
import { importPreviewSummary } from './importPreviewSummary';
import { importPrimaryAction, previewBasisFor, previewInputsChanged } from './importPreviewBasis';
import {
  sourceChoiceCommitBlockReason, sourceChoiceForNewImport, sourceChoiceForPickedFile, type ImportSourceChoice,
} from './importSourceChoice';
import {
  addCategoryToItems,
  toBackendImportItem,
  toEditableImportItems,
  type EditableImportItem,
} from './previewItemKeys';
import './TextImportView.css';

const DISCARD_PREVIEW_EDITS_PROMPT =
  'Replacing the preview discards your edits to it (titles, bodies, removed notes, categories, AI choices). Continue?';

export function TextImportView() {
  const { categories } = useStore();
  const bookPath = useStore((s) => s.book?.path ?? null);
  const [draft, setDraft] = useState<ImportDraft>(emptyImportDraft);
  const {
    sourceText, options, source, placementMode, placementCategory, placementNoteId, keepAsReference,
    preview, items, previewGeneration, previewHasEdits, commitLockReason, recovery, previewBasis,
    fileLevelFrontmatterAlreadySaved, importBatchId, importBatchLabel, sourceFileName, savedNoteIds, sourceChoice,
  } = draft;
  const updateDraft = useCallback(
    (update: Partial<ImportDraft> | ((current: ImportDraft) => ImportDraft)) => setDraft((current) => (
      typeof update === 'function' ? update(current) : { ...current, ...update }
    )),
    [],
  );
  const [notes, setNotes] = useState<NoteDto[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [previewsRun, setPreviewsRun] = useState(0);
  const previewPaneRef = useRef<HTMLElement>(null);
  // One column: the form, then the preview, with Preview and Import held under both.
  const actionsBelowForm = useMediaQuery(PAGE_HEADER_NARROW_SHELL_QUERY);

  useEffect(() => {
    api.listNotes().then(setNotes).catch(console.error);
  }, []);

  const { importPlugins, activePlugin } = useImportPluginList({ source, updateDraft });

  const backendItems = useMemo<TextImportPreviewItem[]>(() => items.map(toBackendImportItem), [items]);
  const itemKeys = useMemo(() => items.map((item) => item.preview_item_key), [items]);
  const markPreviewEdited = useCallback(() => updateDraft({ previewHasEdits: true }), [updateDraft]);
  const llmSplit = useImportLlmSplit({
    items,
    previewGeneration,
    onError: setError,
    onChoiceEdited: markPreviewEdited,
  });
  const resetLlmState = llmSplit.reset;
  const duplicateCheck = useImportDuplicateCheck(items, previewGeneration);

  /** `basisSourceText` / `basisOptions` are the inputs the preview was requested with, which
   * the user may have changed while the request ran. */
  const applyPreview = useCallback((
    nextPreview: TextImportPreview, basisSourceText: string, basisOptions: TextImportOptions, pickedFileName?: string,
  ) => {
    updateDraft((current) => {
      const nextGeneration = current.previewGeneration + 1;
      const nextSourceFileName = pickedFileName ?? current.sourceFileName;
      return {
        ...current,
        preview: nextPreview,
        items: toEditableImportItems(nextPreview.items, nextGeneration),
        previewGeneration: nextGeneration,
        previewHasEdits: false,
        commitLockReason: null,
        recovery: null,
        previewBasis: previewBasisFor(current.source, basisSourceText, basisOptions),
        fileLevelFrontmatterAlreadySaved: false,
        // A new preview is a new import; its source prefills from the file it came from.
        ...draftFieldsForNewImport(current),
        sourceFileName: nextSourceFileName,
        sourceChoice: sourceChoiceForNewImport(current.sourceChoice, nextSourceFileName),
      };
    });
    resetLlmState();
    setPreviewsRun((count) => count + 1);
  }, [resetLlmState, updateDraft]);

  // Stacked below the form, a new preview would arrive out of sight. A restored draft does not
  // count: the writer may have been in the form.
  useEffect(() => {
    if (previewsRun > 0 && actionsBelowForm) previewPaneRef.current?.scrollIntoView?.({ block: 'start' });
  }, [actionsBelowForm, previewsRun]);

  /** Resolves true when there is nothing to lose, or the user agreed to drop their preview edits. */
  const confirmDiscardPreviewEdits = useCallback(
    async () => !previewHasEdits || requestConfirmation({
      message: DISCARD_PREVIEW_EDITS_PROMPT,
      confirmLabel: 'Discard edits',
      destructive: true,
    }),
    [previewHasEdits],
  );

  const { chooseFile, choosePluginFile, runPreview } = useImportPreviewRunner({
    activePlugin, sourceText, options, confirmDiscardPreviewEdits, applyPreview,
    onSourceTextLoaded: (text, pickedFileName) => updateDraft((current) => ({
      ...current,
      sourceText: text,
      sourceFileName: pickedFileName,
      sourceChoice: sourceChoiceForPickedFile(current.sourceChoice, pickedFileName),
    })),
    setBusy, setNotice, setError,
  });

  const updateOption = useCallback(<K extends keyof TextImportOptions>(key: K, value: TextImportOptions[K]) => {
    updateDraft((current) => ({ ...current, options: { ...current.options, [key]: value } }));
  }, [updateDraft]);

  const updateItemAt = useCallback((position: number, patch: Partial<EditableImportItem>) => {
    updateDraft((current) => ({
      ...current,
      items: current.items.map((item, index) => (index === position ? { ...item, ...patch } : item)),
      previewHasEdits: true,
    }));
  }, [updateDraft]);

  const removeItemAt = useCallback((position: number) => {
    updateDraft((current) => ({
      ...current,
      items: current.items.filter((_, index) => index !== position),
      previewHasEdits: true,
    }));
    // Chunk item positions are now stale; the AI panel starts over.
    resetLlmState();
  }, [resetLlmState, updateDraft]);

  const applySuggestion = useCallback((name: string, itemKeys: string[]) => {
    const { addedCount } = addCategoryToItems(items, name, itemKeys);
    if (addedCount === 0) {
      setNotice(`#${name} was already on ${itemKeys.length === 1 ? 'that note' : 'all of those notes'}.`);
      return;
    }
    updateDraft((current) => ({
      ...current, items: addCategoryToItems(current.items, name, itemKeys).items, previewHasEdits: true,
    }));
    setNotice(`Added #${name} to ${noteCountText(addedCount)}.`);
  }, [items, updateDraft]);

  const changeSource = useCallback(async (nextSource: string) => {
    if (!(await confirmDiscardPreviewEdits())) return;
    updateDraft((current) => ({
      ...current,
      source: nextSource,
      preview: null,
      items: [],
      previewHasEdits: false,
      commitLockReason: null,
      recovery: null,
      previewBasis: null,
      fileLevelFrontmatterAlreadySaved: false,
      ...draftFieldsForNewImport(current),
      sourceFileName: null,
    }));
    resetLlmState();
  }, [confirmDiscardPreviewEdits, resetLlmState, updateDraft]);

  // ── Commit assembly: per-chunk side selection decides which items land ──

  const commitSelection = useMemo<ImportCommitSelection>(() => ({
    items,
    chunkByPosition: llmSplit.chunkByPosition,
    chunkSides: llmSplit.chunkSides,
    llmJobs: llmSplit.jobs,
    proposalChecks: llmSplit.proposalChecks,
  }), [items, llmSplit.chunkByPosition, llmSplit.chunkSides, llmSplit.jobs, llmSplit.proposalChecks]);
  const commitEntries = useMemo<ImportCommitEntry[]>(
    () => assembleImportCommitItems(commitSelection),
    [commitSelection],
  );
  const commitSnapshot = useMemo(
    () => ({ selection: commitSelection, sentEntries: commitEntries }),
    [commitEntries, commitSelection],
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

  const currentPreviewBasis = useMemo(
    () => previewBasisFor(source, sourceText, options),
    [options, source, sourceText],
  );
  const previewIsStale = preview !== null && previewInputsChanged(previewBasis, currentPreviewBasis);

  const commitDisabled =
    busy
    || llmSplit.running
    || llmSplit.chunksAreStale
    || !preview
    || previewIsStale
    || commitLockReason !== null
    || commitEntries.length === 0
    || (placementMode === 'category' && !placementCategory.trim())
    || (placementMode === 'after_note' && !placementNoteId)
    || sourceChoiceCommitBlockReason(sourceChoice) !== null;
  const changeSourceChoice = useCallback(
    (nextChoice: ImportSourceChoice) => updateDraft({ sourceChoice: nextChoice }),
    [updateDraft],
  );

  const importOrigin = useMemo(
    () => importCommitOriginFor({ importBatchId, importBatchLabel, sourceFileName, sourceChoice }),
    [importBatchId, importBatchLabel, sourceFileName, sourceChoice],
  );
  const keepReferenceField = useMemo(
    () => keepAsReferenceRequestField({ keepAsReference, placementMode }), [keepAsReference, placementMode],
  );
  const { commitImport, resumePendingCommit, pendingCommitOutcomeRef } = useImportCommit({
    preview,
    snapshot: commitSnapshot,
    placement,
    origin: importOrigin,
    keepReferenceField,
    fileLevelFrontmatterAlreadySaved,
    commitDisabled,
    updateDraft,
    setBusy,
    setError,
    resetLlmState,
  });

  type RenderedImportState = Omit<LatestImportViewState, 'pendingCommitOutcome'>;
  const llmChunksAreStale = llmSplit.chunksAreStale;
  const latestRenderedStateRef = useRef<RenderedImportState>({
    draft, selection: commitSelection, commitEntries, llmChunksAreStale,
  });
  useEffect(() => {
    latestRenderedStateRef.current = { draft, selection: commitSelection, commitEntries, llmChunksAreStale };
  });
  const readLatestState = useCallback((): LatestImportViewState => ({
    ...latestRenderedStateRef.current,
    pendingCommitOutcome: pendingCommitOutcomeRef.current,
  }), [pendingCommitOutcomeRef]);
  const restoreDraft = useCallback((restored: ImportDraft) => {
    latestRenderedStateRef.current = { ...latestRenderedStateRef.current, draft: restored };
    setDraft(restored);
  }, []);
  useImportDraftPersistence({ bookPath, readLatestState, restoreDraft, resumePendingCommit });

  const retryCount = commitEntries.length;
  const recoveryOffersAction = recovery !== null && (
    recovery.kind === 'imported'
      ? recovery.importBatchId !== null
      : (recovery.kind === 'stopped' || recovery.kind === 'not_saved') && retryCount > 0 && !commitDisabled
  );
  const primaryAction = importPrimaryAction({
    hasPreview: preview !== null,
    previewIsStale,
    commitLocked: commitLockReason !== null,
    recoveryOffersAction,
  });

  const existingCategoryNames = useMemo(() => categories.map((c) => c.name), [categories]);
  // Datalist suggestions: hidden categories are left out, but names the preview already uses stay.
  const knownCategoryNames = useMemo(() => {
    const names = new Set(categoriesForPickers(categories).map((c) => c.name));
    items.forEach((item) => item.categories.forEach((category) => names.add(category)));
    preview?.categories.forEach((category) => names.add(category.name));
    return [...names].sort();
  }, [categories, items, preview]);

  // By the size the preview arrived with, so removing notes never switches the layout mid-review.
  const showsGroups = (preview?.items.length ?? 0) > IMPORT_PREVIEW_GROUPS_CONFIG.listEveryNoteUpTo;
  const savedNoteIdSet = useMemo(() => new Set(savedNoteIds), [savedNoteIds]);
  const sections = useMemo(() => (showsGroups ? [] : importPreviewSections(items)), [items, showsGroups]);
  const previewListRef = useRef<HTMLDivElement>(null);
  const jumpToSection = useCallback((section: ImportPreviewSection) => {
    const card = previewListRef.current && previewCardAt(previewListRef.current, section.firstPosition);
    card?.scrollIntoView?.({ block: 'start' });
    card?.focus({ preventScroll: true });
  }, []);

  const importActions = (
    <ImportActions
      source={source}
      activePlugin={activePlugin}
      hasPreview={preview !== null}
      previewDisabled={busy || (source === TEXT_SOURCE && !sourceText.trim())}
      onPreviewText={runPreview}
      onChoosePluginFile={choosePluginFile}
      commitDisabled={commitDisabled}
      commitCount={commitEntries.length}
      onCommit={commitImport}
      primaryAction={primaryAction}
    />
  );

  return (
    <div className="ti-root">
      <PageHeader title="Note Import" />

      <div className="ti-scroll">
      {notice && <div className="ti-notice" onClick={() => setNotice(null)}>{notice}</div>}
      {error && <div className="ti-error" onClick={() => setError(null)}>{error}</div>}
      {recovery && (
        <ImportRecoveryPanel
          recovery={recovery}
          retryCount={retryCount}
          retryDisabled={commitDisabled}
          ownsPrimaryAction={primaryAction === 'recovery'}
          onRetry={commitImport}
          onReviewImportedNotes={openImportReview}
        />
      )}
      {/* After an Import the recovery panel offers its own review; this is for earlier imports. */}
      {!recovery && <ImportReviewResumeCard />}

      <div className="ti-body">
        <section className="ti-panel ti-controls-pane">
          <div className="ti-controls-scroll">
            <ImportControls
              source={source}
              importPlugins={importPlugins}
              activePlugin={activePlugin}
              onSourceChange={changeSource}
              sourceText={sourceText}
              sourceTextIsFromFile={sourceFileName !== null}
              onSourceTextChange={(text) => updateDraft({ sourceText: text, sourceFileName: null })}
              onChooseFile={chooseFile}
              options={options}
              onOptionChange={updateOption}
              placementMode={placementMode}
              onPlacementModeChange={(mode) => updateDraft({ placementMode: mode })}
              placementCategory={placementCategory}
              onPlacementCategoryChange={(category) => updateDraft({ placementCategory: category })}
              placementNoteId={placementNoteId}
              onPlacementNoteIdChange={(noteId) => updateDraft({ placementNoteId: noteId })}
              categories={categoriesForPickers(categories, placementCategory ? [placementCategory] : [])}
              notes={notes}
              sourceChoice={sourceChoice}
              onSourceChoiceChange={changeSourceChoice}
              keepAsReference={keepAsReference}
              onKeepAsReferenceChange={(keep) => updateDraft({ keepAsReference: keep })}
              busy={busy}
              commitCount={commitEntries.length}
            />
          </div>
          {!actionsBelowForm && importActions}
        </section>

        <section className="ti-panel ti-preview-pane" ref={previewPaneRef} aria-label="Import preview">
          {preview ? (
            <>
              <ImportPreviewHeader
                preview={preview}
                summary={importPreviewSummary({
                  readyCount: commitEntries.length,
                  detectedSectionCount: preview.categories.length,
                  possibleRepeatCount: items.filter((item) => duplicateCheck.matchesFor(item).length > 0).length,
                  destination: draft,
                  previousNoteTitle: placementNoteId ? notes.find((note) => note.id === placementNoteId)?.title || 'Untitled' : null,
                })}
                commitLockReason={commitLockReason}
                previewIsStale={previewIsStale}
                staleNoticeOwnsPrimaryAction={primaryAction === 'stale_notice'}
                busy={busy}
                onRefreshStalePreview={source === TEXT_SOURCE ? runPreview : choosePluginFile}
                onKeepStalePreview={() => updateDraft({ previewBasis: currentPreviewBasis })}
              />

              <div className="ti-preview-scroll">
                {/* Read-only while a preview or commit request runs: its outcome replaces the
                    items wholesale, so an edit made meanwhile would be silently dropped. */}
                <fieldset className="ti-preview-fieldset" disabled={busy}>
                  <ImportPreviewSections preview={preview} sections={sections} onJumpToSection={jumpToSection} />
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

                  {showsGroups ? (
                    <ImportPreviewGroupList
                      key={`groups-${previewGeneration}`}
                      items={items}
                      categories={categories}
                      duplicateMatchesFor={duplicateCheck.matchesFor}
                      savedNoteIdsThisImport={savedNoteIdSet}
                      onChangeItem={updateItemAt}
                      onRemoveItem={removeItemAt}
                      onAddCategory={applySuggestion}
                    />
                  ) : (
                    <div className="ti-preview-list" ref={previewListRef}>
                      {items.map((item, position) => (
                        <PreviewItemCard
                          key={`${item.index}-${position}`}
                          item={item}
                          displayNumber={position + 1}
                          compact={false}
                          duplicateMatches={duplicateCheck.matchesFor(item)}
                          savedNoteIdsThisImport={savedNoteIdSet}
                          onChange={(patch) => updateItemAt(position, patch)}
                          onRemove={() => removeItemAt(position)}
                        />
                      ))}
                    </div>
                  )}
                </fieldset>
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
      {actionsBelowForm && importActions}
    </div>
  );
}
