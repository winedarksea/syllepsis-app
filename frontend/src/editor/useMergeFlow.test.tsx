import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useMergeFlow } from './useMergeFlow';
import { unlockedNote } from './editorTestFixtures';
import { useMergePreviewDraftStore } from '../views/duplicates/mergePreviewDraftStore';
import type { MergeDraft, NoteDto } from '../types';

const mocks = vi.hoisted(() => ({ prepareMerge: vi.fn() }));

vi.mock('../lib/api', () => ({
  api: {
    prepareMerge: mocks.prepareMerge,
    listNotes: vi.fn(async () => []),
    commitMerge: vi.fn(),
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    llmRouteStatuses: vi.fn(async () => []),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

afterEach(() => {
  cleanup();
  useMergePreviewDraftStore.setState({ pendingByTargetId: {} });
});

function MergeFlowHarness({ note }: { note: NoteDto }) {
  const { mergeDialogs } = useMergeFlow({
    note,
    persistBeforeLeaving: async () => true,
    unsavedTextBlockedMessage: 'blocked',
    onMerged: vi.fn(),
  });
  return <>{mergeDialogs}</>;
}

const DRAFT: MergeDraft = {
  target_note_id: 'target', source_note_ids: ['source'], title: 'T', summary: '', body: 'proposed',
  categories: [], successor_repoints: [], base_content_hashes: { target: 'h1', source: 'h2' },
  privacy: { flags: { hidden: false, exclude_from_search: false, exclude_from_publish: false }, lock: 'none', warnings: [] },
};

describe('useMergeFlow', () => {
  it('reopens an unfinished merge preview with its edits when the target note is opened again', async () => {
    useMergePreviewDraftStore.getState().savePendingMergePreview({
      request: { target_note_id: 'target', source_note_ids: ['source'] },
      draft: DRAFT,
      edited: { title: 'T', summary: '', body: 'my unfinished edit' },
      conflictNotice: null,
      unconfirmedConflictFields: [],
    });
    render(<MergeFlowHarness note={unlockedNote({ id: 'target', title: 'T' })} />);

    expect(((await screen.findByLabelText('Merged body')) as HTMLTextAreaElement).value).toBe('my unfinished edit');
    expect(mocks.prepareMerge).not.toHaveBeenCalled();
    // The preview offers the AI unify draft beside its body.
    expect(screen.getByRole('button', { name: 'Draft with AI' })).toBeTruthy();
  });

  it('opens nothing for a note without an unfinished preview', () => {
    render(<MergeFlowHarness note={unlockedNote({ id: 'other', title: 'Other' })} />);
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
