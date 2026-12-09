import { useState } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FlexDate, NoteDto, NoteStatus, NoteTitleEntry } from '../types';
import { MetaPanel } from './MetaPanel';
import { placementApi } from '../lib/placementApi';
import { applyPersistedPlacement, type PersistedPlacement } from './persistedPlacement';

vi.mock('../lib/api', () => ({
  api: {
    setNoteLock: vi.fn(async () => undefined),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24, confirmation_delay_hours: 24 })),
  },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(),
    insertNoteAfter: vi.fn(),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

vi.mock('../components/WorldLocationHelper', () => ({
  WorldLocationHelper: () => null,
}));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-06-30T12:00:00'));
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('MetaPanel workflow status dates', () => {
  it('keeps all task dates as labeled native inputs, including empty dates', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange });
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    fireEvent.click(screen.getByRole('button', { name: /task dates/i }));

    const scheduled = screen.getByLabelText('Scheduled') as HTMLInputElement;
    expect(scheduled.type).toBe('date');
    expect(scheduled.value).toBe('');
    expect(screen.getByLabelText('Started')).toBeTruthy();
    expect(screen.getByLabelText('Due')).toBeTruthy();
    expect(screen.getByLabelText('Completed')).toBeTruthy();

    fireEvent.change(scheduled, { target: { value: '2026-07-01' } });
    expect(onChange.mock.calls[0][0].metadata.dates.scheduled).toEqual({ date: '2026-07-01' });
  });

  it('stamps the started date when status is marked active', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^active$/i }));

    const updated = onChange.mock.calls[0][0] as NoteDto;
    expect(updated.metadata.status).toBe('active');
    expect(updated.metadata.dates.started).toEqual({ date: '2026-06-30' });
    expect(updated.metadata.dates.completed).toBeUndefined();
  });

  it('stamps the completed date when status is marked done without replacing an existing date', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^done$/i }));

    const updated = onChange.mock.calls[0][0] as NoteDto;
    expect(updated.metadata.status).toBe('done');
    expect(updated.metadata.dates.completed).toEqual({ date: '2026-06-30' });

    onChange.mockClear();
    cleanup();
    renderMetaPanel({
      note: noteDto({
        status: 'open',
        completed: { date: '2026-05-01' },
      }),
      onChange,
    });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^done$/i }));

    const updatedWithExistingDate = onChange.mock.calls[0][0] as NoteDto;
    expect(updatedWithExistingDate.metadata.status).toBe('done');
    expect(updatedWithExistingDate.metadata.dates.completed).toEqual({ date: '2026-05-01' });
  });
});

describe('MetaPanel position placement', () => {
  it('reads the note title list only when the position section opens', () => {
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
    const requestNoteTitles = vi.fn();
    renderMetaPanel({ requestNoteTitles });
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    expect(requestNoteTitles).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: /position/i }));
    expect(requestNoteTitles).toHaveBeenCalled();
  });

  beforeEach(() => {
    vi.useRealTimers();
    vi.mocked(placementApi.placementSuggestions).mockReset();
    vi.mocked(placementApi.insertNoteAfter).mockReset();
  });

  it('defaults "After note" to the best suggestion and places through insert_note_after', async () => {
    const note = noteDto();
    const untitled = { ...noteDto(), id: 'untitled', title: '', summary: '', body: 'First line here\nmore' };
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([{
      note_id: 'note-1',
      anchors: [{
        note_id: 'anchor', title: 'Sink', summary: '', body_first_line: '', chapter_path: ['Plumbing'],
        similarity: 0.8,
      }],
      category: null,
    }]);
    vi.mocked(placementApi.insertNoteAfter).mockResolvedValue({
      note: {
        ...note,
        body: 'server copy',
        sorted: true,
        prior: { target: { note: 'anchor' }, kind: 'new_paragraph' },
      },
      repositioned_note_ids: ['moved'],
      warnings: [],
    });
    const onChange = vi.fn();
    const onPersistedPlacement = vi.fn();
    const saveBeforeLockChange = vi.fn(async () => true);
    renderMetaPanel({ note, onChange, onPersistedPlacement, saveBeforeLockChange, allNotes: [note, untitled] });

    openPositionSection();
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledWith(['note-1']));
    // Let the suggestions land before switching mode.
    await act(async () => {});
    fireEvent.change(screen.getByLabelText('Position'), { target: { value: 'note' } });

    await waitFor(() => expect(onPersistedPlacement).toHaveBeenCalled());
    expect(saveBeforeLockChange).toHaveBeenCalled();
    expect(placementApi.insertNoteAfter).toHaveBeenCalledWith('note-1', 'anchor', 'new_paragraph', true);
    // Only the placement: the server copy's text never reaches the editor.
    expect(onPersistedPlacement).toHaveBeenCalledWith({
      prior: { target: { note: 'anchor' }, kind: 'new_paragraph' },
      updated: '2026-06-01T00:00:00Z',
    });
    expect(onChange).not.toHaveBeenCalled();
  });

  it('leaves the note unplaced without a suggestion and labels untitled notes by their first line', async () => {
    const note = noteDto();
    const untitled = { ...noteDto(), id: 'untitled', title: '', summary: '', body: '# First line here\nmore' };
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([
      { note_id: 'note-1', anchors: [], category: null },
    ]);
    vi.mocked(placementApi.insertNoteAfter).mockResolvedValue({
      note: { ...note, sorted: true, prior: { target: { note: 'untitled' }, kind: 'new_paragraph' } },
      repositioned_note_ids: [],
      warnings: ['one successor could not be moved'],
    });
    const onChange = vi.fn();
    renderMetaPanel({ note, onChange, allNotes: [note, untitled] });

    openPositionSection();
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalled());
    fireEvent.change(screen.getByLabelText('Position'), { target: { value: 'note' } });

    const picker = screen.getByLabelText('After note') as HTMLSelectElement;
    expect(picker.value).toBe('');
    expect(within(picker).getByText('Not placed: choose a note')).toBeTruthy();
    expect(within(picker).getByText('First line here')).toBeTruthy();
    expect(onChange).not.toHaveBeenCalled();
    expect(placementApi.insertNoteAfter).not.toHaveBeenCalled();

    fireEvent.change(picker, { target: { value: 'untitled' } });
    await waitFor(() => expect(placementApi.insertNoteAfter).toHaveBeenCalledWith(
      'note-1', 'untitled', 'new_paragraph', false,
    ));
    expect(await screen.findByText('one successor could not be moved')).toBeTruthy();
  });
});

describe('MetaPanel placement keeps the editor text current', () => {
  beforeEach(() => {
    vi.useRealTimers();
    vi.mocked(placementApi.placementSuggestions).mockReset();
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
    vi.mocked(placementApi.insertNoteAfter).mockReset();
  });

  it('keeps the body the pre-placement save wrote, so the next save baseline is current', async () => {
    const anchorNote = { ...noteDto(), id: 'anchor', title: 'Anchor', sorted: true };
    vi.mocked(placementApi.insertNoteAfter).mockResolvedValue({
      note: {
        ...noteDto(),
        body: 'stale server copy',
        sorted: true,
        prior: { target: { note: 'anchor' }, kind: 'new_paragraph' },
        metadata: { ...noteDto().metadata, dates: { ...noteDto().metadata.dates, updated: '2026-07-01T00:00:00Z' } },
      },
      repositioned_note_ids: [],
      warnings: [],
    });
    let editorNote: NoteDto = noteDto();
    // Stands in for the Editor: its note is the save baseline, replaced by each save.
    function EditorHarness() {
      const [note, setNote] = useState<NoteDto>(noteDto());
      editorNote = note;
      return (
        <MetaPanel
          note={note}
          categories={[]}
          noteTitles={titleEntries([note, anchorNote])}
          requestNoteTitles={vi.fn()}
          onChange={vi.fn()}
          onPersistedChange={setNote}
          onPersistedPlacement={(placement) => setNote((current) => applyPersistedPlacement(current, placement))}
          saveBeforeLockChange={async () => {
            setNote((current) => ({ ...current, body: 'saved body' }));
            return true;
          }}
        />
      );
    }
    render(<EditorHarness />);

    openPositionSection();
    await act(async () => {});
    fireEvent.change(screen.getByLabelText('Position'), { target: { value: 'note' } });
    fireEvent.change(screen.getByLabelText('After note'), { target: { value: 'anchor' } });

    await waitFor(() => expect(editorNote.prior).toEqual({ target: { note: 'anchor' }, kind: 'new_paragraph' }));
    expect(editorNote.body).toBe('saved body');
    expect(editorNote.metadata.dates.updated).toBe('2026-07-01T00:00:00Z');
  });

  it('re-checks the anchor only when it was picked from the Suggested group', async () => {
    const note = { ...noteDto(), sorted: true, prior: { target: { note: 'other' }, kind: 'new_paragraph' as const } };
    const sink = { ...noteDto(), id: 'sink', title: 'Sink' };
    const other = { ...noteDto(), id: 'other', title: 'Other' };
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([{
      note_id: 'note-1',
      anchors: [{ note_id: 'sink', title: 'Sink', summary: '', body_first_line: '', chapter_path: [], similarity: 0.8 }],
      category: null,
    }]);
    vi.mocked(placementApi.insertNoteAfter).mockRejectedValue('refused');
    renderMetaPanel({ note, allNotes: [note, sink, other] });
    openPositionSection();
    await act(async () => {});
    const picker = screen.getByLabelText('After note');

    fireEvent.change(picker, { target: { value: 'suggested:sink' } });
    await waitFor(() => expect(placementApi.insertNoteAfter).toHaveBeenCalledTimes(1));
    expect(placementApi.insertNoteAfter).toHaveBeenLastCalledWith('note-1', 'sink', 'new_paragraph', true);
    await screen.findByText('refused');

    fireEvent.change(picker, { target: { value: 'sink' } });
    await waitFor(() => expect(placementApi.insertNoteAfter).toHaveBeenCalledTimes(2));
    expect(placementApi.insertNoteAfter).toHaveBeenLastCalledWith('note-1', 'sink', 'new_paragraph', false);
  });

  it('does not offer the note\'s own descendants after it', async () => {
    const note = noteDto();
    const child = { ...noteDto(), id: 'child', title: 'Child', prior: { target: { note: 'note-1' }, kind: 'new_paragraph' as const } };
    const grandchild = { ...noteDto(), id: 'grandchild', title: 'Grandchild', prior: { target: { note: 'child' }, kind: 'new_paragraph' as const } };
    const unrelated = { ...noteDto(), id: 'unrelated', title: 'Unrelated' };
    renderMetaPanel({ note, allNotes: [note, child, grandchild, unrelated] });

    openPositionSection();
    await act(async () => {});
    fireEvent.change(screen.getByLabelText('Position'), { target: { value: 'note' } });

    const picker = screen.getByLabelText('After note');
    expect(within(picker).getByText('Unrelated')).toBeTruthy();
    expect(within(picker).queryByText('Child')).toBeNull();
    expect(within(picker).queryByText('Grandchild')).toBeNull();
  });
});

function openPositionSection() {
  fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
  fireEvent.click(screen.getByRole('button', { name: /position/i }));
}

/** The bodyless entries `list_note_titles` would return for these notes. */
function titleEntries(notes: NoteDto[]): NoteTitleEntry[] {
  return notes.map((n) => ({
    id: n.id,
    title: n.title,
    summary: n.summary,
    body_first_line: n.body.split('\n').map((line) => line.trim()).find((line) => line) ?? '',
    prior: n.prior,
    classification_kind: n.metadata.classification.kind,
  }));
}

function renderMetaPanel({
  note = noteDto(),
  onChange = vi.fn(),
  onPersistedChange = vi.fn(),
  onPersistedPlacement = vi.fn(),
  saveBeforeLockChange = async () => true,
  allNotes = [],
  requestNoteTitles = vi.fn(),
}: {
  note?: NoteDto;
  onChange?: (next: NoteDto) => void;
  onPersistedChange?: (next: NoteDto) => void;
  onPersistedPlacement?: (placement: PersistedPlacement) => void;
  saveBeforeLockChange?: () => Promise<boolean>;
  allNotes?: NoteDto[];
  requestNoteTitles?: () => void;
} = {}) {
  return render(
    <MetaPanel
      note={note}
      categories={[]}
      noteTitles={titleEntries(allNotes)}
      requestNoteTitles={requestNoteTitles}
      onChange={onChange}
      onPersistedChange={onPersistedChange}
      onPersistedPlacement={onPersistedPlacement}
      saveBeforeLockChange={saveBeforeLockChange}
    />,
  );
}

function openWorkflowSection() {
  fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
  fireEvent.click(screen.getByRole('button', { name: /workflow/i }));
}

function noteDto({
  status,
  started,
  completed,
}: {
  status?: NoteStatus;
  started?: FlexDate;
  completed?: FlexDate;
} = {}): NoteDto {
  return {
    id: 'note-1',
    type: 'note',
    title: 'Task One',
    summary: 'Summary',
    body: 'Body',
    categories: [],
    sorted: false,
    metadata: {
      status,
      classification: {
        kind: 'todo',
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2026-06-01T00:00:00Z',
        updated: '2026-06-01T00:00:00Z',
        started,
        completed,
      },
      authorship: {},
      packs: {},
      kanban: {},
    },
  };
}
