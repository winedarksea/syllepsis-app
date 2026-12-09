import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { OverlapBanner } from './OverlapBanner';
import type { NoteEmbedded, OverlapCandidate } from '../types';

const mocks = vi.hoisted(() => ({
  overlapCandidates: vi.fn<(id: string) => Promise<OverlapCandidate[]>>(),
}));
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('../lib/api', () => ({ api: { overlapCandidates: mocks.overlapCandidates } }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { useStore } from '../lib/store';

const BODY = 'Intro paragraph.\n\nThe pantry shelf story.';
const PASSAGE = 'The pantry shelf story.';
const PASSAGE_START = BODY.indexOf(PASSAGE);

const CANDIDATE: OverlapCandidate = {
  note_id: 'c1',
  title: 'Kitchen draft',
  score: 0.62,
  direction: 'query_in_candidate',
  semantic_containment: 0.62,
  lexical_containment: 0.5,
  centroid_similarity: 0.7,
  matches: [{
    ranges: [
      { byte_start: PASSAGE_START, byte_end: PASSAGE_START + PASSAGE.length },
      { byte_start: 0, byte_end: PASSAGE.length },
    ],
    query_text: PASSAGE,
    similarity: 0.98,
  }],
  query_position: null,
  candidate_position: { chapter_path: ['Ch. 2', 'Kitchen'], ordinal: 3 },
};

const SPACING_MS = 2000;

function emitNoteEmbedded(payload: NoteEmbedded) {
  const handler = listeners.get('note-embedded') as ((event: { payload: NoteEmbedded }) => void) | undefined;
  act(() => handler?.({ payload }));
}

async function settle() {
  await act(async () => { await Promise.resolve(); });
}

describe('OverlapBanner', () => {
  beforeEach(() => {
    mocks.overlapCandidates.mockReset();
    mocks.overlapCandidates.mockResolvedValue([CANDIDATE]);
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
  });

  afterEach(() => {
    cleanup();
    listeners.clear();
    vi.useRealTimers();
    useStore.setState({ book: null });
  });

  it('says which paragraph appears in which note and where it sits in the book', async () => {
    render(<OverlapBanner noteId="n1" savedBody={BODY} />);
    expect(await screen.findByText('Possibly already in the book')).toBeTruthy();
    const line = screen.getByRole('listitem');
    expect(line.textContent).toBe('Paragraph 2 appears in Kitchen draft (Ch. 2 › Kitchen)62%');
  });

  it('opens the overlapping note from its title', async () => {
    const originalOpenEditor = useStore.getState().openEditor;
    const openEditor = vi.fn();
    useStore.setState({ openEditor });
    try {
      render(<OverlapBanner noteId="n1" savedBody={BODY} />);
      fireEvent.click(await screen.findByText('Kitchen draft'));
      expect(openEditor).toHaveBeenCalledWith('c1');
    } finally {
      useStore.setState({ openEditor: originalOpenEditor });
    }
  });

  it('renders nothing when no note overlaps', async () => {
    mocks.overlapCandidates.mockResolvedValue([]);
    const { container } = render(<OverlapBanner noteId="n1" savedBody={BODY} />);
    await settle();
    expect(container.textContent).toBe('');
  });

  it('refetches for its own embedding only, spaced from the last query', async () => {
    vi.useFakeTimers();
    render(<OverlapBanner noteId="n1" savedBody={BODY} />);
    await settle();
    expect(mocks.overlapCandidates).toHaveBeenCalledTimes(1);

    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other' });
    await act(async () => { vi.advanceTimersByTime(SPACING_MS); });
    await settle();
    expect(mocks.overlapCandidates).toHaveBeenCalledTimes(1);

    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await settle();
    expect(mocks.overlapCandidates).toHaveBeenCalledTimes(2);
  });

  it('refetches after a save, one query per spacing window', async () => {
    vi.useFakeTimers();
    render(<OverlapBanner noteId="n1" savedBody={BODY} />);
    await settle();
    act(() => useStore.getState().bumpNoteSaved('n1'));
    act(() => useStore.getState().bumpNoteSaved('n1'));
    await settle();
    expect(mocks.overlapCandidates).toHaveBeenCalledTimes(1);
    await act(async () => { vi.advanceTimersByTime(SPACING_MS); });
    await settle();
    expect(mocks.overlapCandidates).toHaveBeenCalledTimes(2);
  });

  it('stays dismissed until a different set of notes overlaps', async () => {
    vi.useFakeTimers();
    render(<OverlapBanner noteId="n1" savedBody={BODY} />);
    await settle();
    fireEvent.click(screen.getByText('Dismiss'));
    expect(screen.queryByText('Possibly already in the book')).toBeNull();

    mocks.overlapCandidates.mockResolvedValue([CANDIDATE, { ...CANDIDATE, note_id: 'c2', title: 'Pantry' }]);
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await act(async () => { vi.advanceTimersByTime(SPACING_MS); });
    await settle();
    expect(screen.getByText('Possibly already in the book')).toBeTruthy();
  });
});
