import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Category, NoteDto } from '../types';
import { api } from '../lib/api';
import { placementApi } from '../lib/placementApi';
import { requestPlaceInBook, type PlacementEditorSession } from '../placement';
import { NotePropertyStrip } from './NotePropertyStrip';
import { unlockedNote } from './editorTestFixtures';

vi.mock('../lib/api', () => ({ api: { getNote: vi.fn(), listNoteTitles: vi.fn(), finishTaskWithFollowUp: vi.fn() } }));
vi.mock('../lib/placementApi', () => ({ placementApi: { placementSuggestions: vi.fn() } }));
vi.mock('../placement', () => ({ requestPlaceInBook: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const TODAY = '2026-06-30';
const ANCHOR_NOTE_ID = 'note-anchor-01j00000000000000000000000';

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(`${TODAY}T12:00:00`));
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  vi.mocked(requestPlaceInBook).mockResolvedValue({ kind: 'cancelled' } as never);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.clearAllMocks();
});

function noteWith(metadata: Partial<NoteDto['metadata']> = {}, overrides: Partial<NoteDto> = {}): NoteDto {
  const base = unlockedNote(overrides);
  return { ...base, metadata: { ...base.metadata, ...metadata } };
}

function todoNote(metadata: Partial<NoteDto['metadata']> = {}): NoteDto {
  const base = unlockedNote();
  return noteWith({ classification: { ...base.metadata.classification, kind: 'todo' }, ...metadata });
}

function renderStrip({
  note = noteWith(),
  onChange = vi.fn(),
  bodyMarkdown = note.body,
}: {
  note?: NoteDto;
  onChange?: (next: NoteDto) => void;
  bodyMarkdown?: string | null;
} = {}) {
  return render(
    <NotePropertyStrip
      note={note}
      categories={[]}
      onChange={onChange}
      placementEditorSession={{} as PlacementEditorSession}
      liveTitle="Typed, not yet saved"
      bodyMarkdown={bodyMarkdown}
    />,
  );
}

function chooseStatus(currentLabel: string, nextLabel: string) {
  fireEvent.click(screen.getByRole('button', { name: `Status: ${currentLabel}` }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: nextLabel }));
}

describe('NotePropertyStrip', () => {
  it('keeps a plain note to status, classification and Place…', () => {
    renderStrip();
    expect(screen.getByRole('button', { name: 'Status: No status' })).toBeTruthy();
    expect(screen.queryByLabelText('Due')).toBeNull();
    expect((screen.getByLabelText('Classification') as HTMLSelectElement).value).toBe('note');
    expect(screen.getByRole('button', { name: 'Place in book…' }).textContent).toContain('Place…');
    expect(screen.queryByRole('img', { name: /checklist items done/ })).toBeNull();
  });

  it('as rows (phone Details) names each field and spells out Place in book…', () => {
    const body = '- [x] one\n- [ ] two\n';
    render(
      <NotePropertyStrip
        note={todoNote({ status: 'active' })} categories={[]} onChange={vi.fn()}
        placementEditorSession={{} as PlacementEditorSession} liveTitle="" bodyMarkdown={body} layout="rows"
      />,
    );
    const group = screen.getByRole('group', { name: 'Note properties' });
    expect(group.className).toContain('note-property-strip--rows');
    expect(Array.from(group.querySelectorAll('.note-property-strip__row-label'), (label) => label.textContent))
      .toEqual(['Status', 'Classification', 'Book position', 'Checklist']);
    expect(screen.getByLabelText('Due')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Place in book…' }).textContent).toContain('Place in book…');
  });

  it('marking Done stamps the completed date through the shared status rules', () => {
    const onChange = vi.fn();
    renderStrip({ note: todoNote({ status: 'active' }), onChange });
    chooseStatus('Active', 'Done');
    const saved: NoteDto = onChange.mock.calls[0][0];
    expect(saved.metadata.status).toBe('done');
    expect(saved.metadata.dates.completed).toEqual({ date: TODAY });
  });

  it('reopening a finished task clears its completed date', () => {
    const onChange = vi.fn();
    const note = todoNote({ status: 'done', dates: { created: '', updated: '', completed: { date: '2026-06-01' } } });
    renderStrip({ note, onChange });
    chooseStatus('Done', 'Open');
    const saved: NoteDto = onChange.mock.calls[0][0];
    expect(saved.metadata.status).toBe('open');
    expect(saved.metadata.dates.completed).toBeUndefined();
  });

  it('choosing the current status again changes nothing', () => {
    const onChange = vi.fn();
    renderStrip({ note: todoNote({ status: 'open' }), onChange });
    chooseStatus('Open', 'Open');
    expect(onChange).not.toHaveBeenCalled();
  });

  it('shows Due for a task and writes it', () => {
    const onChange = vi.fn();
    renderStrip({ note: todoNote(), onChange });
    const due = screen.getByLabelText('Due') as HTMLInputElement;
    expect(due.value).toBe('');
    fireEvent.change(due, { target: { value: '2026-07-04' } });
    expect(onChange.mock.calls[0][0].metadata.dates.due).toEqual({ date: '2026-07-04' });
  });

  it('shows a due date already set on a plain note, and clears it', () => {
    const onChange = vi.fn();
    renderStrip({ note: noteWith({ dates: { created: '', updated: '', due: { date: '2026-07-04' } } }), onChange });
    const due = screen.getByLabelText('Due') as HTMLInputElement;
    expect(due.value).toBe('2026-07-04');
    fireEvent.change(due, { target: { value: '' } });
    expect(onChange.mock.calls[0][0].metadata.dates.due).toBeUndefined();
  });

  it('changes the classification', () => {
    const onChange = vi.fn();
    renderStrip({ onChange });
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'idea' } });
    expect(onChange.mock.calls[0][0].metadata.classification.kind).toBe('idea');
  });

  it('counts checklist progress from the live body, and hides it when the body is unreadable', () => {
    const body = '- [x] one\n- [ ] two\n- [ ] three\n';
    const { rerender } = renderStrip({ bodyMarkdown: body });
    const progress = screen.getByRole('img', { name: '1 of 3 checklist items done' });
    expect(progress.textContent).toContain('1/3');
    rerender(
      <NotePropertyStrip
        note={noteWith()} categories={[]} onChange={vi.fn()}
        placementEditorSession={{} as PlacementEditorSession} liveTitle="" bodyMarkdown={null}
      />,
    );
    expect(screen.queryByRole('img', { name: /checklist items done/ })).toBeNull();
  });

  it('names the anchor of a placed note and opens Move and Remove with the live title', async () => {
    vi.mocked(api.getNote).mockResolvedValue(unlockedNote({ id: ANCHOR_NOTE_ID, title: 'Kitchen' }));
    const suggestion = { note_id: 'x', anchors: [], category: null };
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([suggestion]);
    const onChange = vi.fn();
    const note = noteWith({}, { prior: { target: { note: ANCHOR_NOTE_ID }, kind: 'new_paragraph' } });
    renderStrip({ note, onChange });
    await waitFor(() => expect(screen.getByTestId('note-property-strip-position').textContent).toBe('In book · after Kitchen'));
    // Only the anchor is read; the whole-book title list stays off the note-open path.
    expect(api.getNote).toHaveBeenCalledWith(ANCHOR_NOTE_ID);
    expect(api.listNoteTitles).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Place in book: In book · after Kitchen' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Move in book…' }));
    await waitFor(() => expect(requestPlaceInBook).toHaveBeenCalledTimes(1));
    expect(vi.mocked(requestPlaceInBook).mock.calls[0][0]).toMatchObject({
      noteId: note.id, initialMode: 'place', suggestion, noteTitle: 'Typed, not yet saved',
    });
    await waitFor(() => expect(screen.getByRole('button', { name: /^Place in book:/ })).toBeTruthy());

    fireEvent.click(screen.getByRole('button', { name: /^Place in book:/ }));
    await waitFor(() => expect((screen.getByRole('menuitem', { name: 'Remove from book…' }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Remove from book…' }));
    await waitFor(() => expect(requestPlaceInBook).toHaveBeenCalledTimes(2));
    expect(vi.mocked(requestPlaceInBook).mock.calls[1][0]).toMatchObject({ initialMode: 'remove' });
    // Opening the dialog is not a field edit: nothing reaches the editor's draft.
    expect(onChange).not.toHaveBeenCalled();
  });

  it('names the heading a placed note opens', () => {
    const note = noteWith({}, { prior: { target: { category: 'garden' }, kind: 'new_paragraph' } });
    render(
      <NotePropertyStrip
        note={note} categories={[{ name: 'garden', long_name: 'The Garden' } as Category]}
        onChange={vi.fn()} placementEditorSession={{} as PlacementEditorSession}
        liveTitle="" bodyMarkdown=""
      />,
    );
    expect(screen.getByTestId('note-property-strip-position').textContent).toBe('In book · opens The Garden');
  });

  it('opens a PIN-locked note\'s dialog without asking for suggestions', async () => {
    renderStrip({ note: noteWith({}, { pin_locked: true }) });
    fireEvent.click(screen.getByRole('button', { name: 'Place in book…' }));
    await waitFor(() => expect(requestPlaceInBook).toHaveBeenCalled());
    expect(placementApi.placementSuggestions).not.toHaveBeenCalled();
  });

  it('reads nothing for a note outside the book', () => {
    renderStrip();
    expect(api.getNote).not.toHaveBeenCalled();
    expect(api.listNoteTitles).not.toHaveBeenCalled();
  });

  it('shows a PIN-locked anchor by its stored title only', async () => {
    vi.mocked(api.getNote).mockResolvedValue(
      unlockedNote({ id: ANCHOR_NOTE_ID, title: '', body: 'Secret first line', pin_locked: true }),
    );
    const note = noteWith({}, { prior: { target: { note: ANCHOR_NOTE_ID }, kind: 'new_paragraph' } });
    renderStrip({ note });
    await waitFor(() => expect(api.getNote).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByTestId('note-property-strip-position').textContent).not.toBe('In book'));
    expect(screen.getByTestId('note-property-strip-position').textContent).not.toContain('Secret');
  });

  it('does not open the dialog when the editor unmounts while the suggestion is pending', async () => {
    let resolveSuggestions: (value: never[]) => void = () => {};
    vi.mocked(placementApi.placementSuggestions).mockReturnValue(
      new Promise((resolve) => { resolveSuggestions = resolve; }),
    );
    const { unmount } = renderStrip();
    fireEvent.click(screen.getByRole('button', { name: 'Place in book…' }));
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalled());
    unmount();
    resolveSuggestions([]);
    await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(requestPlaceInBook).not.toHaveBeenCalled();
  });

  it('does not open the dialog for a note that is no longer shown', async () => {
    let resolveSuggestions: (value: never[]) => void = () => {};
    vi.mocked(placementApi.placementSuggestions).mockReturnValue(
      new Promise((resolve) => { resolveSuggestions = resolve; }),
    );
    const { rerender } = renderStrip();
    fireEvent.click(screen.getByRole('button', { name: 'Place in book…' }));
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalled());
    rerender(
      <NotePropertyStrip
        note={noteWith({}, { id: 'note-other-01j0000000000000000000000' })} categories={[]} onChange={vi.fn()}
        placementEditorSession={{} as PlacementEditorSession} liveTitle="" bodyMarkdown=""
      />,
    );
    resolveSuggestions([]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(requestPlaceInBook).not.toHaveBeenCalled();
  });

  it('Done with unchecked items saves the draft, finishes with a follow-up, then adopts Done', async () => {
    const note = todoNote();
    const onChange = vi.fn();
    const steps: string[] = [];
    const handoff = { handed_off_to: [{
      follow_up_id: 'follow-up', handed_off_on: TODAY, completed_count: 0, carried_count: 1, new_count: 0, left_behind_count: 0,
    }] };
    const session: PlacementEditorSession = {
      saveDraftFirst: vi.fn(async () => { steps.push('save draft'); return true; }),
      runExclusive: vi.fn(async (work) => { steps.push('hold saves'); return work(); }),
      applyPlacedNote: vi.fn(),
    };
    vi.mocked(api.finishTaskWithFollowUp).mockImplementation(async () => {
      steps.push('finish');
      return { original: { ...note, metadata: { ...note.metadata, handoff } }, follow_up: { ...note, id: 'follow-up', title: 'Follow-up' }, reused_existing_follow_up: false };
    });
    render(
      <NotePropertyStrip
        note={note} categories={[]} onChange={onChange} placementEditorSession={session}
        liveTitle="Hang the swing" bodyMarkdown={'- [ ] buy rope\n'}
      />,
    );

    chooseStatus('No status', 'Done');
    const dialog = await screen.findByRole('dialog', { name: 'Finish “Hang the swing”?' });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));

    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    expect(steps).toEqual(['save draft', 'hold saves', 'finish']);
    const adopted = onChange.mock.calls[0][0] as NoteDto;
    expect(adopted.metadata.status).toBe('done');
    expect(adopted.metadata.dates.completed).toEqual({ date: TODAY });
    // Adopted too, so the strip can say at once where the item went.
    expect(adopted.metadata.handoff).toEqual(handoff);
  });

  it('offers a follow-up on tasks only, not on plain or PIN-locked notes', () => {
    const openStatusMenu = (note: NoteDto) => {
      cleanup();
      renderStrip({ note });
      fireEvent.click(screen.getByRole('button', { name: /^Status:/ }));
      return screen.queryByRole('menuitem', { name: 'Finish with follow-up…' });
    };
    expect(openStatusMenu(todoNote())).toBeTruthy();
    expect(openStatusMenu(noteWith())).toBeNull();
    expect(openStatusMenu({ ...todoNote(), pin_locked: true })).toBeNull();
  });

  it('shows a handoff record under the fields, but none for a PIN-locked note', () => {
    const note = todoNote({ handoff: { continues: { original_id: 'original', created_on: TODAY, copied_count: 2, new_count: 1 } } });
    renderStrip({ note });
    expect(screen.getByText('Follow-up: 2 copied + 1 new')).toBeTruthy();
    cleanup();
    renderStrip({ note: { ...note, pin_locked: true } });
    expect(screen.queryByText(/copied/)).toBeNull();
  });
});
