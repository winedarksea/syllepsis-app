// Pure pieces behind import recovery: commit outcomes, the per-book draft stash, preview staleness.

import { describe, expect, it } from 'vitest';
import { assembleImportCommitItems, type ImportCommitSelection } from './assembleImportCommitItems';
import {
  COMMIT_SUCCEEDED_LOCK_REASON,
  frontmatterForCommitAttempt,
  outcomeForCommitReport,
  outcomeForRejectedCommit,
} from './commitOutcome';
import {
  draftForStash,
  draftWithCommitOutcome,
  emptyImportDraft,
  stashImportDraft,
  takeImportDraft,
} from './importDraftStash';
import { importPrimaryAction, previewBasisFor, previewInputsChanged } from './importPreviewBasis';
import { DEFAULT_OPTIONS } from './textImportDefaults';
import { commitReport, job, preview, previewItem } from './textImportTestFixtures';
import { toEditableImportItems } from './previewItemKeys';

function plainSelection(titles: string[]): ImportCommitSelection {
  return {
    items: toEditableImportItems(titles.map((title, index) => previewItem(index, title)), 1),
    chunkByPosition: new Map(),
    chunkSides: {},
    llmJobs: {},
    proposalChecks: {},
  };
}

function snapshotOf(selection: ImportCommitSelection) {
  return { selection, sentEntries: assembleImportCommitItems(selection) };
}

describe('outcomeForCommitReport', () => {
  it('counts saved, needs-retry and waiting notes for a part-way stop, and keeps the remainder', () => {
    const outcome = outcomeForCommitReport(
      commitReport({
        imported: ['n-alpha'],
        imported_item_positions: [0],
        first_note_id: 'n-alpha',
        failure: { item_position: 1, message: 'disk full' },
      }),
      snapshotOf(plainSelection(['Alpha', 'Beta', 'Gamma', 'Delta'])),
    );
    expect(outcome.recovery).toMatchObject({
      kind: 'stopped', savedCount: 1, needsRetryCount: 1, waitingCount: 2, firstNoteId: 'n-alpha',
    });
    expect(outcome.remainingItems?.map((item) => item.title)).toEqual(['Beta', 'Gamma', 'Delta']);
    expect(outcome.commitLockReason).toBeNull();
  });

  it('locks Import after full success and keeps the preview as it is', () => {
    const outcome = outcomeForCommitReport(
      commitReport({ imported: ['a', 'b'], imported_item_positions: [0, 1], first_note_id: 'a' }),
      snapshotOf(plainSelection(['Alpha', 'Beta'])),
    );
    expect(outcome).toEqual({
      recovery: { kind: 'imported', importedCount: 2, firstNoteId: 'a', importBatchId: commitReport({}).import_batch_id },
      remainingItems: null,
      commitLockReason: COMMIT_SUCCEEDED_LOCK_REASON,
      savedNoteIds: ['a', 'b'],
      savedUnderSourceId: null,
    });
  });

  it('locks Import when saved positions cannot be traced back, instead of guessing a remainder', () => {
    const outcome = outcomeForCommitReport(
      commitReport({ imported: ['n1'], imported_item_positions: [9], failure: { item_position: 1, message: 'disk full' } }),
      snapshotOf(plainSelection(['Alpha', 'Beta'])),
    );
    expect(outcome.recovery.kind).toBe('unmatched');
    expect(outcome.remainingItems).toBeNull();
    expect(outcome.commitLockReason).toMatch(/could not be matched/);
  });

  it('reports a rejected command as nothing saved, leaving the preview retryable', () => {
    expect(outcomeForRejectedCommit('disk full\nstack')).toEqual({
      recovery: { kind: 'not_saved', message: 'disk full' },
      remainingItems: null,
      commitLockReason: null,
      savedNoteIds: [],
      savedUnderSourceId: null,
    });
  });
});

describe('draftWithCommitOutcome', () => {
  it('replaces the items with the re-keyed remainder under the next preview generation', () => {
    const selection = plainSelection(['Alpha', 'Beta']);
    const draft = { ...emptyImportDraft(), items: selection.items, previewGeneration: 4 };
    const outcome = outcomeForCommitReport(
      commitReport({ imported: ['n1'], imported_item_positions: [0], failure: { item_position: 1, message: 'x' } }),
      snapshotOf(selection),
    );
    const next = draftWithCommitOutcome(draft, outcome);
    expect(next.items.map((item) => [item.title, item.preview_item_key, item.index])).toEqual([['Beta', '5:0', 0]]);
    expect(next.previewGeneration).toBe(5);
    expect(next.previewHasEdits).toBe(true);
    expect(next.recovery?.kind).toBe('stopped');
    expect(next.fileLevelFrontmatterAlreadySaved).toBe(true);
  });

  it('marks the file frontmatter as saved only when a note reached disk', () => {
    const draft = emptyImportDraft();
    expect(draftWithCommitOutcome(draft, outcomeForRejectedCommit('disk full')).fileLevelFrontmatterAlreadySaved).toBe(false);
    const stoppedBeforeAnySave = outcomeForCommitReport(
      commitReport({ imported: [], imported_item_positions: [], failure: { item_position: 0, message: 'x' } }),
      snapshotOf(plainSelection(['Alpha'])),
    );
    expect(draftWithCommitOutcome(draft, stoppedBeforeAnySave).fileLevelFrontmatterAlreadySaved).toBe(false);
  });

  it('keeps the import batch and saved notes across attempts, so a retry joins the same import', () => {
    const selection = plainSelection(['Alpha', 'Beta']);
    const stopped = draftWithCommitOutcome(
      { ...emptyImportDraft(), items: selection.items },
      outcomeForCommitReport(
        commitReport({ imported: ['n-alpha'], imported_item_positions: [0], failure: { item_position: 1, message: 'x' } }),
        snapshotOf(selection),
      ),
    );
    expect(stopped.importBatchId).toBe(commitReport({}).import_batch_id);
    expect(stopped.savedNoteIds).toEqual(['n-alpha']);

    const failedRetry = draftWithCommitOutcome(stopped, outcomeForRejectedCommit('disk full'));
    expect(failedRetry.importBatchId).toBe(stopped.importBatchId);
    expect(failedRetry.savedNoteIds).toEqual(['n-alpha']);
  });
});

describe('frontmatterForCommitAttempt', () => {
  const frontmatter = {
    created: '2024-01-02T00:00:00Z', updated: null, tags: ['travel'], aliases: ['Chen'], status: 'done' as const,
  };

  it('sends the file frontmatter whole on the attempt that saves the first note', () => {
    expect(frontmatterForCommitAttempt(frontmatter, false)).toBe(frontmatter);
    expect(frontmatterForCommitAttempt(null, true)).toBeNull();
  });

  it('drops status and aliases on a retry, keeping tags and dates for every note', () => {
    expect(frontmatterForCommitAttempt(frontmatter, true)).toEqual({ ...frontmatter, status: null, aliases: [] });
  });
});

describe('draftForStash', () => {
  it('keeps nothing for an untouched page', () => {
    const selection = plainSelection([]);
    expect(draftForStash(emptyImportDraft(), selection, [], false)).toBeNull();
  });

  it('keeps a draft whose only changes are options, placement or source kind', () => {
    const selection = plainSelection([]);
    const changedDrafts = [
      { ...emptyImportDraft(), options: { ...DEFAULT_OPTIONS, split_mode: 'outline' as const } },
      { ...emptyImportDraft(), placementMode: 'category' as const, placementCategory: 'journal' },
      { ...emptyImportDraft(), source: 'pdf-import' },
    ];
    changedDrafts.forEach((draft) => expect(draftForStash(draft, selection, [], false)).toBe(draft));
  });

  it('folds a chosen AI side into plain items, exactly as Import would send them', () => {
    const selection: ImportCommitSelection = {
      ...plainSelection(['Alpha', 'Beta']),
      chunkByPosition: new Map([[0, { index: 0, heading: null, text: 'Alpha', item_indices: [0], warnings: [] }]]),
      chunkSides: { 0: 'ai' },
      llmJobs: { 0: job('complete', ['Proposal one', 'Proposal two']) },
      proposalChecks: { 0: [true, false] },
    };
    const draft = { ...emptyImportDraft(), preview: preview(['Alpha', 'Beta']), items: selection.items, previewGeneration: 1 };
    const kept = draftForStash(draft, selection, assembleImportCommitItems(selection), false);
    expect(kept?.items.map((item) => item.title)).toEqual(['Proposal one', 'Beta']);
    expect(kept?.previewGeneration).toBe(2);
    expect(kept?.previewHasEdits).toBe(true);
  });

  it('keeps edited items as they are when the AI chunks are stale, instead of folding old proposals', () => {
    const editedItems = toEditableImportItems([previewItem(0, 'Alpha edited'), previewItem(1, 'Beta')], 1);
    const selection: ImportCommitSelection = {
      ...plainSelection(['Alpha', 'Beta']),
      items: editedItems,
      chunkByPosition: new Map([[0, { index: 0, heading: null, text: 'Alpha', item_indices: [0], warnings: [] }]]),
      chunkSides: { 0: 'ai' },
      llmJobs: { 0: job('complete', ['Proposal from old Alpha']) },
      proposalChecks: { 0: [true] },
    };
    const draft = { ...emptyImportDraft(), preview: preview(['Alpha', 'Beta']), items: editedItems, previewGeneration: 1 };
    const kept = draftForStash(draft, selection, assembleImportCommitItems(selection), true);
    expect(kept?.items.map((item) => item.title)).toEqual(['Alpha edited', 'Beta']);
    expect(kept?.previewGeneration).toBe(1);
  });
});

describe('import draft stash', () => {
  it('hands a draft back only to the same book, and only once', () => {
    const draft = { ...emptyImportDraft(), sourceText: 'pasted' };
    stashImportDraft('/books/a', { draft, pendingCommitOutcome: null });
    expect(takeImportDraft('/books/b')).toBeNull();
    expect(takeImportDraft('/books/a')?.draft.sourceText).toBe('pasted');
    expect(takeImportDraft('/books/a')).toBeNull();
  });
});

describe('preview staleness', () => {
  it('notices a changed source text or split option, but not an unchanged one', () => {
    const basis = previewBasisFor('text', 'one', DEFAULT_OPTIONS);
    expect(previewInputsChanged(basis, previewBasisFor('text', 'one', { ...DEFAULT_OPTIONS }))).toBe(false);
    expect(previewInputsChanged(basis, previewBasisFor('text', 'two', DEFAULT_OPTIONS))).toBe(true);
    expect(previewInputsChanged(basis, previewBasisFor('text', 'one', { ...DEFAULT_OPTIONS, split_mode: 'paragraph' }))).toBe(true);
  });

  it('ignores the text box for plugin sources, whose text comes from the picked file', () => {
    const basis = previewBasisFor('pdf-import', 'one', DEFAULT_OPTIONS);
    expect(previewInputsChanged(basis, previewBasisFor('pdf-import', 'two', DEFAULT_OPTIONS))).toBe(false);
  });
});

describe('importPrimaryAction', () => {
  it('makes exactly one next step primary', () => {
    const base = { hasPreview: true, previewIsStale: false, commitLocked: false, recoveryOffersAction: false };
    expect(importPrimaryAction(base)).toBe('commit');
    expect(importPrimaryAction({ ...base, hasPreview: false })).toBe('preview');
    expect(importPrimaryAction({ ...base, previewIsStale: true })).toBe('stale_notice');
    expect(importPrimaryAction({ ...base, previewIsStale: true, recoveryOffersAction: true })).toBe('stale_notice');
    expect(importPrimaryAction({ ...base, commitLocked: true })).toBe('preview');
    expect(importPrimaryAction({ ...base, recoveryOffersAction: true })).toBe('recovery');
  });
});
