import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Category, FlexDate, NoteDto, NoteStatus, NoteTitleEntry } from '../types';
import { MetaPanel } from './MetaPanel';
import { placementApi } from '../lib/placementApi';
import { requestPlaceInBook, type PlacementEditorSession } from '../placement';

vi.mock('../lib/api', () => ({
  api: {
    setNoteLock: vi.fn(async () => undefined),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24, confirmation_delay_hours: 24 })),
  },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(),
  },
}));

vi.mock('../placement', () => ({ requestPlaceInBook: vi.fn() }));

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

  // Mirrors the board's status command, so an editor-cancelled task is dated and can age out.
  it('stamps the completed date when status is marked cancelled', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^cancelled$/i }));

    const updated = onChange.mock.calls[0][0] as NoteDto;
    expect(updated.metadata.status).toBe('cancelled');
    expect(updated.metadata.dates.completed).toEqual({ date: '2026-06-30' });
  });

  it('keeps the first completed date when moving from done to cancelled', () => {
    const onChange = vi.fn();
    renderMetaPanel({
      note: noteDto({ status: 'done', completed: { date: '2026-05-01' } }),
      onChange,
    });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^cancelled$/i }));

    const updated = onChange.mock.calls[0][0] as NoteDto;
    expect(updated.metadata.status).toBe('cancelled');
    expect(updated.metadata.dates.completed).toEqual({ date: '2026-05-01' });
  });

  // update_note clears it on disk; the editor's copy must drop it too or the next save restores it.
  it('clears the completed date when a finished task is reopened', () => {
    const onChange = vi.fn();
    renderMetaPanel({
      note: noteDto({ status: 'cancelled', completed: { date: '2026-05-01' } }),
      onChange,
    });

    openWorkflowSection();
    fireEvent.click(screen.getByRole('button', { name: /^open$/i }));

    const updated = onChange.mock.calls[0][0] as NoteDto;
    expect(updated.metadata.status).toBe('open');
    expect(updated.metadata.dates.completed).toBeUndefined();
  });
});

describe('MetaPanel Place in book section', () => {
  beforeEach(() => {
    vi.useRealTimers();
    vi.mocked(placementApi.placementSuggestions).mockReset();
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
    vi.mocked(requestPlaceInBook).mockReset();
    vi.mocked(requestPlaceInBook).mockResolvedValue({ kind: 'cancelled' });
  });

  it('reads the note title list only when the section opens', () => {
    const requestNoteTitles = vi.fn();
    renderMetaPanel({ requestNoteTitles });
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    expect(requestNoteTitles).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: /place in book/i }));
    expect(requestNoteTitles).toHaveBeenCalled();
  });

  it('shows a note outside the book with one Place in book button and no position selects', async () => {
    renderMetaPanel();
    openPositionSection();
    await act(async () => {});

    expect(screen.getByTestId('note-position-summary').textContent).toBe('Not in book');
    expect(screen.getByRole('button', { name: 'Place in book…' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove from book…' })).toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Position' })).toBeNull();
    expect(screen.queryByText('Unsorted')).toBeNull();
  });

  it('describes an in-book note by its anchor and opens the dialog for move and remove', async () => {
    const note = { ...noteDto(), sorted: true, prior: { target: { note: 'anchor' }, kind: 'new_paragraph' as const } };
    const anchor = { ...noteDto(), id: 'anchor', title: 'Kitchen' };
    const suggestion = { note_id: 'note-1', anchors: [], category: null };
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([suggestion]);
    const placementEditorSession = editorSessionStub();
    const onChange = vi.fn();
    renderMetaPanel({ note, allNotes: [note, anchor], placementEditorSession, onChange, liveTitle: 'Typed, not yet saved' });
    openPositionSection();
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledWith(['note-1']));
    await act(async () => {});

    expect(screen.getByTestId('note-position-summary').textContent).toBe('In book · after Kitchen');
    fireEvent.click(screen.getByRole('button', { name: 'Move in book…' }));
    expect(requestPlaceInBook).toHaveBeenLastCalledWith(expect.objectContaining({
      noteId: 'note-1', initialMode: 'place', suggestion, editorSession: placementEditorSession,
      // The editor's live title, not the saved one.
      noteTitle: 'Typed, not yet saved',
    }));
    await act(async () => {});

    fireEvent.click(screen.getByRole('button', { name: 'Remove from book…' }));
    expect(requestPlaceInBook).toHaveBeenLastCalledWith(expect.objectContaining({
      noteId: 'note-1', initialMode: 'remove', editorSession: placementEditorSession,
    }));
    await act(async () => {});
    // Opening the dialog is not a field edit: nothing reaches the editor's draft.
    expect(onChange).not.toHaveBeenCalled();
  });

  it('names the heading a note opens', async () => {
    const note = { ...noteDto(), sorted: true, prior: { target: { category: 'garden' }, kind: 'new_paragraph' as const } };
    renderMetaPanel({ note, categories: [{ name: 'garden', long_name: 'The Garden' } as Category] });
    openPositionSection();
    await act(async () => {});
    expect(screen.getByTestId('note-position-summary').textContent).toBe('In book · opens The Garden');
  });
});

describe('MetaPanel category combobox', () => {
  beforeEach(() => {
    vi.useRealTimers();
  });

  function openCategories() {
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    fireEvent.click(screen.getByRole('button', { name: /categories/i }));
    return screen.getByRole('combobox', { name: 'Add category' });
  }

  it('adds nothing when a typed name is left by blur or Tab', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange, categories: [{ name: 'garden', long_name: 'Garden' } as Category] });
    const input = openCategories();
    fireEvent.change(input, { target: { value: 'kitchen' } });
    fireEvent.keyDown(input, { key: 'Tab' });
    fireEvent.blur(input);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('creates a category only from the explicit Create option, and picks existing ones', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange, categories: [{ name: 'garden', long_name: 'Garden' } as Category] });
    const input = openCategories();

    fireEvent.change(input, { target: { value: 'kitchen' } });
    fireEvent.click(screen.getByRole('option', { name: 'Create "kitchen"' }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ categories: ['kitchen'] }));

    fireEvent.change(input, { target: { value: 'gar' } });
    fireEvent.click(screen.getByRole('option', { name: 'garden' }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ categories: ['garden'] }));
    expect(onChange).toHaveBeenCalledTimes(2);
  });
});

function editorSessionStub(): PlacementEditorSession {
  return {
    saveDraftFirst: vi.fn(async () => true),
    runExclusive: vi.fn((work) => work()),
    applyPlacedNote: vi.fn(),
  };
}

function openPositionSection() {
  fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
  fireEvent.click(screen.getByRole('button', { name: /place in book/i }));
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
  placementEditorSession = editorSessionStub(),
  saveBeforeLockChange = async () => true,
  allNotes = [],
  requestNoteTitles = vi.fn(),
  categories = [],
  liveTitle = note.title,
}: {
  note?: NoteDto;
  onChange?: (next: NoteDto) => void;
  onPersistedChange?: (next: NoteDto) => void;
  placementEditorSession?: PlacementEditorSession;
  saveBeforeLockChange?: () => Promise<boolean>;
  allNotes?: NoteDto[];
  requestNoteTitles?: () => void;
  categories?: Category[];
  liveTitle?: string;
} = {}) {
  return render(
    <MetaPanel
      note={note}
      categories={categories}
      noteTitles={titleEntries(allNotes)}
      requestNoteTitles={requestNoteTitles}
      onChange={onChange}
      onPersistedChange={onPersistedChange}
      placementEditorSession={placementEditorSession}
      liveTitle={liveTitle}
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
