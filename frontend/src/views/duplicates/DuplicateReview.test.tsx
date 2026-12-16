import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DUPLICATE_REVIEW_EMPTY_TITLE, DUPLICATE_REVIEW_NARROW_MAX_WIDTH_PX, DuplicateReview } from './DuplicateReview';
import { QUEUE_SHEET_TITLE } from './DuplicateQueuePicker';
import { clearSkippedPairsForTests } from './duplicateReviewQueue';
import { fakeViewportWidth } from '../../test/fakeViewportWidth';
import { useStore } from '../../lib/store';
import { unlockedNote } from '../../editor/editorTestFixtures';
import type { DuplicateReviewPair, MergeNotesRequest, NoteDto, OverlapCandidate, WordingComparison } from '../../types';

const mocks = vi.hoisted(() => ({
  duplicateReviewQueue: vi.fn<() => Promise<DuplicateReviewPair[]>>(),
  dismissDuplicatePair: vi.fn<(firstId: string, secondId: string) => Promise<void>>(),
  linkDuplicatePair: vi.fn<(fromId: string, toId: string) => Promise<NoteDto>>(),
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  overlapCandidates: vi.fn<(id: string) => Promise<OverlapCandidate[]>>(),
  compareNoteWording: vi.fn<() => Promise<WordingComparison | null>>(async () => null),
  renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown?: string | null }) => `<p>${markdown ?? ''}</p>`),
}));

vi.mock('../../lib/api', () => ({ api: mocks }));

vi.mock('./MergePreviewDialog', () => ({
  MergePreviewDialog: ({ request, onCommitted }: {
    request: MergeNotesRequest;
    onCommitted: (result: { trashed_source_note_ids: string[] }) => void;
  }) => (
    <div role="dialog" aria-label="Merge preview">
      <span>{`target ${request.target_note_id} sources ${request.source_note_ids.join(',')}`}</span>
      <button type="button" onClick={() => onCommitted({ trashed_source_note_ids: request.source_note_ids })}>
        Commit stub
      </button>
    </div>
  ),
}));
vi.mock('./DraftWithAiButton', () => ({ DraftWithAiButton: () => null }));

const encoder = new TextEncoder();
const LONG_BODY = 'Intro.\n\nShared paragraph here.\n\nOutro.';
const SHORT_BODY = 'Shared paragraph here.';

function reviewPair(overrides: Partial<DuplicateReviewPair> = {}): DuplicateReviewPair {
  return {
    a_id: 'long', a_title: 'Long note', b_id: 'short', b_title: 'Short note',
    similarity: 0.8, kind: 'containment', score: 0.95, direction: 'b_in_a',
    a_position: { chapter_path: ['Kitchen', 'Wiring'], ordinal: 3 }, b_position: null,
    merge_target_id: 'long', link_from_id: 'short',
    ...overrides,
  };
}

const SECOND_PAIR = reviewPair({
  a_id: 'other', a_title: 'Other note', b_id: 'short', b_title: 'Short note', direction: 'mutual',
  kind: 'near_duplicate', merge_target_id: 'other', link_from_id: 'short',
});
const THIRD_PAIR = reviewPair({
  a_id: 'third', a_title: 'Third note', b_id: 'fourth', b_title: 'Fourth note', direction: 'mutual',
  kind: 'near_duplicate', merge_target_id: 'third', link_from_id: 'fourth',
});

beforeEach(() => {
  const notes: Record<string, NoteDto> = {
    long: unlockedNote({ id: 'long', title: 'Long note', body: LONG_BODY }),
    short: unlockedNote({ id: 'short', title: 'Short note', body: SHORT_BODY }),
    other: unlockedNote({ id: 'other', title: 'Other note', body: 'other body' }),
    third: unlockedNote({ id: 'third', title: 'Third note', body: 'third body' }),
    fourth: unlockedNote({ id: 'fourth', title: 'Fourth note', body: 'fourth body' }),
  };
  mocks.getNote.mockImplementation(async (id) => notes[id]);
  const longStart = encoder.encode('Intro.\n\n').length;
  const passageLength = encoder.encode(SHORT_BODY).length;
  mocks.overlapCandidates.mockImplementation(async (id) => (id === 'long' ? [{
    note_id: 'short', title: 'Short note', score: 0.95, direction: 'candidate_in_query',
    semantic_containment: 0.95, lexical_containment: 0.9, centroid_similarity: 0.8,
    matches: [{
      ranges: [{ byte_start: longStart, byte_end: longStart + passageLength }, { byte_start: 0, byte_end: passageLength }],
      query_text: SHORT_BODY,
      similarity: 0.97,
    }],
    query_position: null, candidate_position: null,
  }] : []));
  mocks.dismissDuplicatePair.mockResolvedValue(undefined);
  mocks.linkDuplicatePair.mockImplementation(async (fromId) => notes[fromId]);
});

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  clearSkippedPairsForTests();
  window.matchMedia = originalMatchMedia;
});

describe('DuplicateReview', () => {
  it('shows both notes side by side with chapter paths and the matched passage marked in each', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair()]);
    const { container } = render(<DuplicateReview />);
    expect(await screen.findByText(/Kitchen › Wiring/)).toBeTruthy();
    expect(screen.getByText(/not in book/)).toBeTruthy();
    await waitFor(() => expect(container.querySelectorAll('mark.dr-match')).toHaveLength(2));
    for (const mark of container.querySelectorAll('mark.dr-match')) {
      expect(mark.textContent).toBe(SHORT_BODY);
    }
  });

  it('leads with Flag for review, not Merge, where the notes give different values', async () => {
    const range = { byte_start: 0, byte_end: 2 };
    mocks.compareNoteWording.mockResolvedValueOnce({
      relation: 'different_values',
      differences: [{ own_text: '10', other_text: '20', own_range: range, other_range: range, is_value: true }],
    });
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair()]);
    const { container } = render(<DuplicateReview />);
    expect(await screen.findByText(/^Different values/)).toBeTruthy();
    const actions = [...container.querySelectorAll('.dr-actions button')].map((action) => action.textContent);
    expect(actions).toEqual(['Flag for review…', 'Link', 'Merge…', 'Keep both', 'Skip']);
    expect(container.querySelector('.dr-actions .btn--primary')?.textContent).toBe('Flag for review…');
  });

  it('links the contained note to the container and removes the pair', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), THIRD_PAIR]);
    render(<DuplicateReview />);
    fireEvent.click(await screen.findByRole('button', { name: 'Link' }));
    await waitFor(() => expect(mocks.linkDuplicatePair).toHaveBeenCalledWith('short', 'long'));
    await waitFor(() => expect(screen.queryByText('Long note · Short note')).toBeNull());
    expect(screen.getByText('Third note · Fourth note')).toBeTruthy();
  });

  it('moves with j and dismisses the selected pair with d', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    act(() => { fireEvent.keyDown(window, { key: 'j' }); });
    await screen.findByRole('button', { name: 'Third note' });
    act(() => { fireEvent.keyDown(window, { key: 'd' }); });
    await waitFor(() => expect(mocks.dismissDuplicatePair).toHaveBeenCalledWith('third', 'fourth'));
    await waitFor(() => expect(screen.queryByText('Third note · Fourth note')).toBeNull());
  });

  it('opens the merge preview with the container as target and drops pairs naming the merged source', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), SECOND_PAIR, THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    fireEvent.click(screen.getByRole('button', { name: 'Merge…' }));
    expect(screen.getByText('target long sources short')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Commit stub' }));
    await waitFor(() => expect(screen.queryByText('Other note · Short note')).toBeNull());
    expect(screen.queryByText('Long note · Short note')).toBeNull();
    expect(screen.getByText('Third note · Fourth note')).toBeTruthy();
  });

  it('keeps the pair and shows the error when an action is refused', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair()]);
    mocks.dismissDuplicatePair.mockRejectedValue('note long is not in the review queue');
    render(<DuplicateReview />);
    fireEvent.click(await screen.findByRole('button', { name: 'Keep both' }));
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByText('Long note · Short note')).toBeTruthy();
  });

  it('ignores held-key repeats for dismiss, link and merge', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    await waitFor(() => expect(mocks.overlapCandidates).toHaveBeenCalled());
    act(() => {
      fireEvent.keyDown(window, { key: 'd', repeat: true });
      fireEvent.keyDown(window, { key: 'l', repeat: true });
      fireEvent.keyDown(window, { key: 'm', repeat: true });
    });
    expect(mocks.dismissDuplicatePair).not.toHaveBeenCalled();
    expect(mocks.linkDuplicatePair).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('merges the non-target note even when the link direction was flipped', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair({ link_from_id: 'long' })]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    fireEvent.click(screen.getByRole('button', { name: 'Merge…' }));
    expect(screen.getByText('target long sources short')).toBeTruthy();
  });

  it('says the queue is empty and offers Diagnostics as the next step', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([]);
    useStore.getState().setView('duplicate_review');
    render(<DuplicateReview />);
    expect(await screen.findByText(DUPLICATE_REVIEW_EMPTY_TITLE)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Open Diagnostics' }));
    expect(useStore.getState().view).toBe('diagnostics');
  });

  it('shows the queue position beside the wide list', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    expect(screen.getByText('1 of 2')).toBeTruthy();
    expect(screen.getByRole('list', { name: 'Pairs to review' })).toBeTruthy();
  });

  it('offers Retry when the queue fails to load', async () => {
    mocks.duplicateReviewQueue.mockRejectedValueOnce('scan failed').mockResolvedValueOnce([reviewPair()]);
    render(<DuplicateReview />);
    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));
    expect(await screen.findByText(/Kitchen › Wiring/)).toBeTruthy();
    expect(mocks.duplicateReviewQueue).toHaveBeenCalledTimes(2);
  });

  it('skips a pair to the end of the queue for the session, writing nothing', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), SECOND_PAIR, THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByText(/Kitchen › Wiring/);
    fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    expect(await screen.findByRole('button', { name: 'Other note' })).toBeTruthy();
    const listedTitles = () => screen.getAllByRole('listitem').map((item) => item.textContent);
    expect(listedTitles()[2]).toContain('Long note · Short note');
    // A reload keeps the skip for this session.
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    await screen.findByRole('button', { name: 'Other note' });
    expect(listedTitles()[2]).toContain('Long note · Short note');
    expect(mocks.dismissDuplicatePair).not.toHaveBeenCalled();
  });
});

describe('DuplicateReview at narrow widths', () => {
  beforeEach(() => { fakeViewportWidth(DUPLICATE_REVIEW_NARROW_MAX_WIDTH_PX); });

  it('leads with the selected pair and picks others from the queue sheet', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair(), SECOND_PAIR, THIRD_PAIR]);
    render(<DuplicateReview />);
    await screen.findByRole('region', { name: 'Matched passages' });
    expect(screen.queryByRole('list', { name: 'Pairs to review' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Next pair, 2 of 3: Other note · Short note' }));
    expect(screen.getByRole('button', { name: 'Pair 2 of 3, show all pairs' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Pair 2 of 3, show all pairs' }));
    const sheet = screen.getByRole('dialog', { name: QUEUE_SHEET_TITLE });
    fireEvent.click(within(sheet).getByText('Third note · Fourth note'));
    expect(screen.queryByRole('dialog', { name: QUEUE_SHEET_TITLE })).toBeNull();
    expect(screen.getByRole('button', { name: 'Pair 3 of 3, show all pairs' })).toBeTruthy();
    expect(await screen.findByRole('region', { name: 'Third note' })).toBeTruthy();
  });

  it('shows both matched excerpts with Show context opening a read-only peek', async () => {
    mocks.duplicateReviewQueue.mockResolvedValue([reviewPair()]);
    const { container } = render(<DuplicateReview />);
    await screen.findByRole('region', { name: 'Matched passages' });
    await waitFor(() => expect(container.querySelectorAll('.dr-excerpts mark.dr-match')).toHaveLength(2));
    fireEvent.click(screen.getByRole('button', { name: 'Show context: Long note' }));
    const peek = await screen.findByRole('dialog', { name: 'Long note' });
    // A review shortcut typed inside the peek must not act on the pair behind it.
    act(() => { fireEvent.keyDown(peek, { key: 'd' }); });
    expect(mocks.dismissDuplicatePair).not.toHaveBeenCalled();
  });
});
