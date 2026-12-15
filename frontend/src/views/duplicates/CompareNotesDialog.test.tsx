// Compare notes: any two notes, or a repeat with its match; flag a question, or preview a merge
// and come back.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { unlockedNote } from '../../editor/editorTestFixtures';
import type { CreateOpenQuestionRequest, MergeNotesRequest, NoteDto, OverlapCandidate } from '../../types';
import { CompareNotesDialog } from './CompareNotesDialog';
import { NO_MATCHING_NOTE_MESSAGE, type ComparisonTarget } from './comparedNotes';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  overlapCandidates: vi.fn<(id: string) => Promise<OverlapCandidate[]>>(),
  listOpenQuestions: vi.fn(async () => []),
  createOpenQuestion: vi.fn<(request: CreateOpenQuestionRequest) => Promise<unknown>>(),
}));
vi.mock('../../lib/api', () => ({ api: mocks }));
vi.mock('./MergePreviewDialog', () => ({
  MergePreviewDialog: ({ request, onClose }: { request: MergeNotesRequest; onClose: () => void }) => (
    <div role="dialog" aria-label="Merge preview">
      <span>{`target ${request.target_note_id} sources ${request.source_note_ids.join(',')}`}</span>
      <button type="button" onClick={onClose}>Cancel merge</button>
    </div>
  ),
}));
vi.mock('./DraftWithAiButton', () => ({ DraftWithAiButton: () => null }));

const SETUP_BODY = '# Speaker setup\n\nLevel the arc once.\n\n# Cables\n\nCoil them.';
const SHARED_PASSAGE = 'Level the arc once.';
let notesById: Record<string, NoteDto>;

function overlapWith(noteId: string, overrides: Partial<OverlapCandidate> = {}): OverlapCandidate {
  const start = SETUP_BODY.indexOf(SHARED_PASSAGE);
  return {
    note_id: noteId, title: noteId, score: 0.9, direction: 'query_in_candidate',
    semantic_containment: 0, lexical_containment: 0.9, centroid_similarity: 0,
    matches: [{
      ranges: [{ byte_start: start, byte_end: start + SHARED_PASSAGE.length }, { byte_start: 0, byte_end: 9 }],
      query_text: SHARED_PASSAGE, similarity: 1,
    }],
    query_position: null, candidate_position: null, ...overrides,
  };
}

beforeEach(() => {
  notesById = {
    setup: unlockedNote({ id: 'setup', title: 'Setup notes', body: SETUP_BODY }),
    bench: unlockedNote({ id: 'bench', title: 'Bench log', body: 'Check the arc before every session.', sorted: true }),
  };
  mocks.getNote.mockImplementation(async (id) => notesById[id]);
  mocks.overlapCandidates.mockResolvedValue([]);
  mocks.createOpenQuestion.mockResolvedValue({});
});
afterEach(() => { cleanup(); vi.clearAllMocks(); });

const TWO_NOTES: ComparisonTarget = { kind: 'two_notes', firstNoteId: 'setup', secondNoteId: 'bench' };
function renderDialog(target: ComparisonTarget = TWO_NOTES) {
  const onClose = vi.fn();
  render(<CompareNotesDialog target={target} onMerged={vi.fn()} onClose={onClose} />);
  return onClose;
}
const questionField = () => screen.findByRole('textbox', { name: 'Question for review' });

describe('CompareNotesDialog', () => {
  it('flags a question about both notes, pointing to the section of the matched passage', async () => {
    mocks.overlapCandidates.mockResolvedValue([overlapWith('bench')]);
    const onClose = renderDialog();
    fireEvent.change(await questionField(), { target: { value: 'Once, or every session?' } });
    fireEvent.click(screen.getByRole('button', { name: 'Flag for review' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(mocks.createOpenQuestion).toHaveBeenCalledWith({
      first: { note_id: 'setup', heading_slug: 'speaker-setup' },
      second: { note_id: 'bench', heading_slug: null },
      text: 'Once, or every session?',
    });
  });

  it('finds the note a repeat repeats, passing over one that is only contained in it', async () => {
    mocks.overlapCandidates.mockResolvedValue([
      overlapWith('fragment', { direction: 'candidate_in_query', score: 1 }), overlapWith('bench'),
    ]);
    renderDialog({ kind: 'repeat_and_match', repeatNoteId: 'setup' });
    expect(await screen.findByRole('region', { name: 'Bench log' })).toBeTruthy();
    expect(mocks.overlapCandidates).toHaveBeenCalledWith('setup');
  });

  it('says so when the repeated note is no longer found', async () => {
    renderDialog({ kind: 'repeat_and_match', repeatNoteId: 'setup' });
    expect((await screen.findByRole('alert')).textContent).toContain(NO_MATCHING_NOTE_MESSAGE.slice(0, 40));
  });

  it('keeps the typed question through a cancelled merge preview', async () => {
    renderDialog();
    fireEvent.change(await questionField(), { target: { value: 'Which one holds?' } });
    fireEvent.click(screen.getByRole('button', { name: 'Preview a merge…' }));
    expect(screen.getByText('target setup sources bench')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel merge' }));
    expect((await questionField() as HTMLTextAreaElement).value).toBe('Which one holds?');
  });

  it('shows no locked text and takes no question about a locked note', async () => {
    notesById.bench = { ...notesById.bench, pin_locked: true, body: 'ciphertext' };
    renderDialog();
    expect(await screen.findByText(/This note is PIN-locked/)).toBeTruthy();
    expect(screen.queryByText('ciphertext')).toBeNull();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect((screen.getByRole('button', { name: 'Flag for review' }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Preview a merge…' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
