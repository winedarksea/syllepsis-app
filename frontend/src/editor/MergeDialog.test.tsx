import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MergeDialog } from './MergeDialog';
import { SplitDialog } from './SplitDialog';
import { lockedNote, unlockedNote } from './editorTestFixtures';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import type { OverlapCandidate, RelatedNote } from '../types';

const mocks = vi.hoisted(() => ({
  overlapCandidates: vi.fn<(id: string) => Promise<OverlapCandidate[]>>(async () => []),
  relatedNotes: vi.fn<(id: string) => Promise<RelatedNote[]>>(async () => []),
}));

vi.mock('../lib/api', () => ({
  api: { overlapCandidates: mocks.overlapCandidates, relatedNotes: mocks.relatedNotes },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

afterEach(() => {
  cleanup();
  mocks.overlapCandidates.mockReset().mockResolvedValue([]);
  mocks.relatedNotes.mockReset().mockResolvedValue([]);
});

function overlapCandidate(noteId: string, score: number): OverlapCandidate {
  return {
    note_id: noteId, title: noteId, score, direction: 'mutual', semantic_containment: score,
    lexical_containment: score, centroid_similarity: score, matches: [],
    query_position: null, candidate_position: null,
  };
}

function relatedNote(noteId: string, similarity: number): RelatedNote {
  return {
    note_id: noteId, title: noteId, summary: '', categories: [], similarity,
    raw_similarity: similarity, shares_category: false,
  };
}

function rowLabels(): string[] {
  return [...document.querySelectorAll('.editor-merge-row strong')].map((row) => row.textContent ?? '');
}

const TARGET = unlockedNote({ id: 'target', title: 'Target' });

describe('MergeDialog', () => {
  it('hides lifecycle-locked and PIN-locked notes', () => {
    const plain = unlockedNote({ id: 'plain', title: 'Plain source' });
    const gated = { ...lockedNote(), id: 'gated', title: 'Gated source' };
    gated.metadata = { ...gated.metadata, lifecycle: { lock: 'fact_check_gate' } };
    const pinLocked = unlockedNote({ id: 'pin', title: 'PIN source', pin_locked: true });
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[plain, { ...lockedNote(), title: 'Delayed source' }, gated, pinLocked]}
        onClose={vi.fn()}
        onContinue={vi.fn()}
      />,
    );

    expect(screen.getByText('Plain source')).toBeTruthy();
    expect(screen.queryByText('Delayed source')).toBeNull();
    expect(screen.queryByText('Gated source')).toBeNull();
    expect(screen.queryByText('PIN source')).toBeNull();
  });

  it('stays open and shows the error when core refuses the merge', async () => {
    const onClose = vi.fn();
    const onContinue = vi.fn(async () => "Locked: 'Plain source' has a lifecycle lock");
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'plain', title: 'Plain source' })]}
        onClose={onClose}
        onContinue={onContinue}
      />,
    );

    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Preview merge of 1/ }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/Locked: 'Plain source'/);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('keeps notes selected under an earlier query visible as removable chips', async () => {
    const onContinue = vi.fn(async () => null);
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[
          unlockedNote({ id: 'apple', title: 'Apple notes' }),
          unlockedNote({ id: 'pear', title: 'Pear notes' }),
          unlockedNote({ id: 'untitled', title: '', body: '\nFirst line of body\nmore' }),
        ]}
        onClose={vi.fn()}
        onContinue={onContinue}
      />,
    );

    const search = screen.getByPlaceholderText('Search notes to merge...');
    fireEvent.change(search, { target: { value: 'apple' } });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.change(search, { target: { value: 'untitled' } });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.change(search, { target: { value: 'pear' } });

    const chips = screen.getByLabelText('Notes selected to merge');
    expect(chips.textContent).toContain('Apple notes');
    expect(chips.textContent).toContain('First line of body');

    fireEvent.click(screen.getByRole('button', { name: 'Remove Apple notes from merge' }));
    expect(screen.getByLabelText('Notes selected to merge').textContent).not.toContain('Apple notes');
    fireEvent.click(screen.getByRole('button', { name: /Preview merge of 1/ }));
    await waitFor(() => expect(onContinue).toHaveBeenCalledWith(['untitled']));
  });

  it('closes after a successful merge', async () => {
    const onClose = vi.fn();
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'plain', title: 'Plain source' })]}
        onClose={onClose}
        onContinue={async () => null}
      />,
    );
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Preview merge of 1/ }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  });
});

describe('MergeDialog candidate ranking and search', () => {
  it('ranks overlap first, then similarity, then label, and shows why', async () => {
    mocks.overlapCandidates.mockResolvedValue([overlapCandidate('weak-overlap', 0.4), overlapCandidate('strong-overlap', 0.9)]);
    mocks.relatedNotes.mockResolvedValue([relatedNote('similar', 0.7), relatedNote('strong-overlap', 0.95)]);
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[
          unlockedNote({ id: 'zebra', title: 'Zebra' }),
          unlockedNote({ id: 'similar', title: 'Similar' }),
          unlockedNote({ id: 'apple', title: 'Apple' }),
          unlockedNote({ id: 'weak-overlap', title: 'Weak overlap' }),
          unlockedNote({ id: 'strong-overlap', title: 'Strong overlap' }),
        ]}
        onClose={vi.fn()}
        onContinue={vi.fn()}
      />,
    );

    await waitFor(() => expect(rowLabels()).toEqual(['Strong overlap', 'Weak overlap', 'Similar', 'Apple', 'Zebra']));
    expect(mocks.overlapCandidates).toHaveBeenCalledWith('target');
    expect(screen.getByText('90% overlap')).toBeTruthy();
    expect(screen.getByText('70% similar')).toBeTruthy();
  });

  it('still lists every note by label when ranking signals are unavailable', async () => {
    mocks.overlapCandidates.mockRejectedValue(new Error('index busy'));
    mocks.relatedNotes.mockRejectedValue(new Error('no embeddings'));
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'b', title: 'Beta' }), unlockedNote({ id: 'a', title: 'Alpha' })]}
        onClose={vi.fn()}
        onContinue={vi.fn()}
      />,
    );
    await waitFor(() => expect(mocks.relatedNotes).toHaveBeenCalled());
    expect(rowLabels()).toEqual(['Alpha', 'Beta']);
  });

  it('searches body text and labels untitled notes with their first line', () => {
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[
          unlockedNote({ id: 'titled', title: 'Garden', body: 'tomatoes and basil' }),
          unlockedNote({ id: 'untitled-note', title: '', body: '\nOnly a body line\nwith basil inside' }),
          unlockedNote({ id: 'other', title: 'Kitchen', body: 'knives' }),
        ]}
        onClose={vi.fn()}
        onContinue={vi.fn()}
      />,
    );

    fireEvent.change(screen.getByPlaceholderText('Search notes to merge...'), { target: { value: 'basil' } });
    expect(rowLabels().sort()).toEqual(['Garden', 'Only a body line']);
  });
});

describe('SplitDialog', () => {
  it('sends core a UTF-8 byte offset for the cut the preview shows', async () => {
    const onSplit = vi.fn(async () => null);
    const body = 'café ☕ naïve tail';
    render(<SplitDialog body={body} defaultOffset={'café ☕'.length} onClose={vi.fn()} onSplit={onSplit} />);

    expect(screen.getByText('café ☕')).toBeTruthy();
    expect(screen.getByText('naïve tail')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    await waitFor(() => expect(onSplit).toHaveBeenCalledWith(new TextEncoder().encode('café ☕').length, undefined));
  });

  it('stays open and shows the error when core refuses the split', async () => {
    const onClose = vi.fn();
    render(
      <SplitDialog
        body="alpha beta"
        defaultOffset={5}
        onClose={onClose}
        onSplit={async () => 'Locked: note is PIN-locked'}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/PIN-locked/);
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe('Merge and Split dialogs never drop input on Escape', () => {
  function renderMergeDialog(onClose: () => void) {
    renderConfirmDialogHost();
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'plain', title: 'Plain source' })]}
        onClose={onClose}
        onContinue={vi.fn()}
      />,
    );
    return screen.getByRole('dialog', { name: 'Merge into current note' });
  }

  it('closes a merge picker with nothing picked at once', () => {
    const onClose = vi.fn();
    fireEvent.keyDown(renderMergeDialog(onClose), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(queryConfirmDialog()).toBeNull();
  });

  it('asks before Escape or a backdrop click drops the picked notes, and closes only on Discard', async () => {
    const onClose = vi.fn();
    const dialog = renderMergeDialog(onClose);
    fireEvent.click(screen.getByRole('checkbox'));

    fireEvent.keyDown(dialog, { key: 'Escape' });
    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(await answerConfirmDialog(false)).toBe('Discard the notes you picked to merge?');
    // One question per close attempt, not one per key press.
    expect(queryConfirmDialog()).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    expect((screen.getByRole('checkbox') as HTMLInputElement).checked).toBe(true);

    fireEvent.click(dialog.parentElement!);
    await answerConfirmDialog(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('asks before Escape drops a typed split title', async () => {
    renderConfirmDialogHost();
    const onClose = vi.fn();
    render(<SplitDialog body="alpha beta" defaultOffset={5} onClose={onClose} onSplit={vi.fn()} />);
    const dialog = screen.getByRole('dialog', { name: 'Split note' });

    fireEvent.change(screen.getByPlaceholderText('Optional'), { target: { value: 'Beta' } });
    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(await answerConfirmDialog(false)).toBe('Discard the split offset and title you entered?');
    expect(onClose).not.toHaveBeenCalled();
    expect((screen.getByPlaceholderText('Optional') as HTMLInputElement).value).toBe('Beta');
  });

  it('closes an untouched split dialog on Escape at once', () => {
    const onClose = vi.fn();
    render(<SplitDialog body="alpha beta" defaultOffset={5} onClose={onClose} onSplit={vi.fn()} />);
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Split note' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
