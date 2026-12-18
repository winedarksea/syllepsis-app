// Notebox rows and multi-select: a task row shows its status as a sibling control and its due
// date; the row menu keeps a note as reference (with Undo); bulk actions report every note, keep
// the failed ones selected, and place notes under a heading in list order.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { placementApi } from '../../lib/placementApi';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import type { BookConfig, BookInfo, CategoryListing, NoteDto } from '../../types';
import { memoryLocalStorage, noteboxNoteFixture } from '../noteboxTestFixtures';
import { UnsortedQueue } from '../UnsortedQueue';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    importBatches: vi.fn(async () => []),
    sidebarSummary: vi.fn(async () => ({ categories: [], unsorted_note_count: 0, category_note_counts: {} })),
    getBookConfig: vi.fn(),
    setNoteWorkflowStatus: vi.fn(),
    getNote: vi.fn(),
    finishTaskWithFollowUp: vi.fn(),
    setNoteReferenceOnly: vi.fn(),
    requestDeletion: vi.fn(),
    restoreNote: vi.fn(),
  },
}));
vi.mock('../../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(), bulkAddNoteCategory: vi.fn(), placeNote: vi.fn() },
}));
vi.mock('../../lib/confirmDialogStore', () => ({ requestConfirmation: vi.fn() }));

const GARDEN: CategoryListing = { name: 'garden', long_name: 'Garden', heading_level: 2, hidden_in_lists: false };

function taskNote(): NoteDto {
  const task = noteboxNoteFixture({ id: 'task', title: 'Order compost', classification: 'todo' });
  task.metadata.status = 'open';
  task.metadata.dates.due = { date: '2026-12-18' };
  return task;
}

let activeNotes: NoteDto[] = [];

beforeEach(() => {
  dropHeldListView();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.mocked(api.listNotePreviews).mockReset();
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? activeNotes : []));
  vi.mocked(api.getBookConfig).mockResolvedValue({ placement: { suggestion_batch_note_limit: 100 } } as BookConfig);
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo, editingNoteId: null, categories: [GARDEN] });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  useToastStore.getState().dismissAllToasts();
});

const row = (title: string) => screen.getByText(title, { selector: '.list-row__title' }).closest('li')!;

describe('Notebox task rows', () => {
  it('shows status and due date, and changes the status from a sibling control', async () => {
    const task = taskNote();
    activeNotes = [task];
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValue({ note: { ...task, metadata: { ...task.metadata, status: 'done' } } });
    render(<UnsortedQueue />);

    await screen.findByText('Order compost');
    const taskRow = row('Order compost');
    expect(within(taskRow).getByText(/^Due /)).toBeTruthy();
    // The status control replaces the "Todo" kind label and sits beside, not inside, the open button.
    expect(within(taskRow).queryByText('Todo')).toBeNull();
    const statusTrigger = within(taskRow).getByRole('button', { name: 'Status of Order compost: Open' });
    expect(statusTrigger.closest('.list-row__body')).toBeNull();

    fireEvent.click(statusTrigger);
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Done' }));
    await waitFor(() => expect(within(row('Order compost')).getByRole('button', { name: 'Status of Order compost: Done' })).toBeTruthy());
    expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('task', 'done', expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/));
    // Finished work no longer shows its due date.
    expect(within(row('Order compost')).queryByText(/^Due /)).toBeNull();
  });

  it('Done on a task with unchecked items offers a follow-up and shows the new note', async () => {
    const task = { ...taskNote(), body: '- [x] buy bags\n- [ ] book the van\n', categories: ['garden'] };
    const follow_up = noteboxNoteFixture({ id: 'follow-up', title: 'Follow-up: Order compost', classification: 'todo' });
    activeNotes = [task];
    vi.mocked(api.finishTaskWithFollowUp).mockImplementation(async () => {
      activeNotes = [{ ...task, metadata: { ...task.metadata, status: 'done' } }, follow_up];
      return { original: activeNotes[0], follow_up, reused_existing_follow_up: false };
    });
    render(<UnsortedQueue />);
    await screen.findByText('Order compost');

    fireEvent.click(within(row('Order compost')).getByRole('button', { name: 'Status of Order compost: Open' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Done' }));
    const dialog = await screen.findByRole('dialog', { name: 'Finish “Order compost”?' });
    expect(within(dialog).getByRole('checkbox', { name: 'book the van' })).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));

    await screen.findByText('Follow-up: Order compost');
    expect(api.finishTaskWithFollowUp).toHaveBeenCalledWith(expect.objectContaining({
      original_id: 'task', carried_items: ['book the van'], categories: ['garden'],
    }));
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();
    expect(within(row('Order compost')).getByRole('button', { name: 'Status of Order compost: Done' })).toBeTruthy();
  });

  it('Done on an unlocked PIN-locked task stays a plain change: core refuses its follow-up', async () => {
    const task = { ...taskNote(), body: '- [ ] book the van\n', pin_locked: true, unlocked: true };
    activeNotes = [task];
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValue({ note: { ...task, metadata: { ...task.metadata, status: 'done' } } });
    render(<UnsortedQueue />);
    await screen.findByText('Order compost');

    fireEvent.click(within(row('Order compost')).getByRole('button', { name: 'Status of Order compost: Open' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Done' }));

    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('task', 'done', expect.any(String)));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('a plain note in Recent has no footer line, only the row menu', async () => {
    activeNotes = [noteboxNoteFixture({ id: 'plain', title: 'Plain thought', sorted: true })];
    render(<UnsortedQueue />);
    await screen.findByText('Plain thought');
    expect(row('Plain thought').querySelector('.notebox-row__footer')).toBeNull();
    expect(within(row('Plain thought')).getByRole('button', { name: 'More actions for Plain thought' })).toBeTruthy();
  });
});

describe('Notebox Keep as reference', () => {
  it('moves a note out of To place with Undo, and the row then reads Outside manuscript', async () => {
    const capture = noteboxNoteFixture({ id: 'capture', title: 'Datasheet' });
    const kept = { ...capture, metadata: { ...capture.metadata, lifecycle: { reference_only: true } } };
    activeNotes = [capture];
    vi.mocked(api.setNoteReferenceOnly).mockImplementation(async (_id, referenceOnly) => (referenceOnly ? kept : capture));
    render(<UnsortedQueue />);
    await screen.findByText('Datasheet');

    fireEvent.click(within(row('Datasheet')).getByRole('button', { name: 'More actions for Datasheet' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Keep as reference' }));
    await waitFor(() => expect(within(row('Datasheet')).getByText('Outside manuscript')).toBeTruthy());
    expect(api.setNoteReferenceOnly).toHaveBeenCalledWith('capture', true);
    // The badge is read again from the backend after the write.
    expect(api.sidebarSummary).toHaveBeenCalled();

    const toast = useToastStore.getState().queuedToasts.at(-1)!;
    expect(toast.message).toBe('Kept "Datasheet" as reference');
    await act(async () => { toast.action!.onAction(); });
    await waitFor(() => expect(api.setNoteReferenceOnly).toHaveBeenCalledWith('capture', false));
  });
});

describe('Notebox row text', () => {
  const checklistTask = (): NoteDto => ({
    ...taskNote(),
    title: 'Write up the bias',
    body: '- [x] Collect errors\n- [ ] Plot er',
    body_is_preview: true,
    checklist: { done: 1, total: 3, next_open_item: 'Plot error by `elevation`' },
  });

  it('names the next unchecked item and the counted progress instead of a run-on preview', async () => {
    activeNotes = [checklistTask()];
    render(<UnsortedQueue />);
    await screen.findByText('Write up the bias');
    const taskRow = row('Write up the bias');
    expect(within(taskRow).getByText('Next · Plot error by elevation')).toBeTruthy();
    expect(within(taskRow).getByText('1 of 3 done')).toBeTruthy();
    expect(taskRow.textContent).not.toContain('Collect errors');
  });

  it('a finished checklist task shows Done, with no next item, progress or due date', async () => {
    const task = checklistTask();
    task.metadata.status = 'done';
    activeNotes = [task];
    render(<UnsortedQueue />);
    await screen.findByText('Write up the bias');
    const taskRow = row('Write up the bias');
    expect(within(taskRow).getByRole('button', { name: 'Status of Write up the bias: Done' })).toBeTruthy();
    expect(taskRow.textContent).not.toMatch(/Next ·|of 3 done|Due |Plot/);
  });

  it('a PIN-locked checklist note shows nothing from its body, even when a body arrives', async () => {
    activeNotes = [{ ...checklistTask(), title: '', pin_locked: true, unlocked: true }];
    render(<UnsortedQueue />);
    await screen.findByText('Locked · enter PIN to view');
    expect(document.querySelector('.notebox-row')!.textContent).not.toMatch(/Plot|Collect|of 3 done/);
  });

  it('shows the state facts of a private, hidden-by-category task with the due date', async () => {
    const task = taskNote();
    task.metadata.lifecycle = { hidden: true };
    activeNotes = [{ ...task, hidden_by_categories: ['garden'] }];
    render(<UnsortedQueue />);
    await screen.findByText('Order compost');
    const facts = row('Order compost').querySelector('.list-row__facts')!;
    expect(facts.textContent).toMatch(/Due .*Private.*Hidden by category/);
  });
});

describe('Notebox direct Keep as reference', () => {
  it('is on the row in To place only, through the same undoable write, also for a locked note', async () => {
    const capture = noteboxNoteFixture({ id: 'capture', title: 'Datasheet' });
    const locked: NoteDto = { ...noteboxNoteFixture({ id: 'locked', title: 'Diary' }), pin_locked: true };
    activeNotes = [capture, locked];
    vi.mocked(api.setNoteReferenceOnly).mockResolvedValue({
      ...capture, metadata: { ...capture.metadata, lifecycle: { reference_only: true } },
    });
    render(<UnsortedQueue />);
    await screen.findByText('Datasheet');
    expect(screen.queryByRole('button', { name: /^Keep as reference/ })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: /^Showing:/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'To place' }));
    expect(screen.getByRole('button', { name: 'Keep as reference: Diary' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Place Diary in book…' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Keep as reference: Datasheet' }));
    await waitFor(() => expect(screen.queryByText('Datasheet', { selector: '.list-row__title' })).toBeNull());
    expect(api.setNoteReferenceOnly).toHaveBeenCalledWith('capture', true);
    expect(useToastStore.getState().queuedToasts.at(-1)!.action).toBeTruthy();
  });
});

describe('Notebox placed reference note', () => {
  it('reads In book and offers no Back to To place', async () => {
    const placed = noteboxNoteFixture({ id: 'placed', title: 'Placed datasheet', sorted: true });
    placed.metadata.lifecycle = { reference_only: true };
    activeNotes = [placed];
    render(<UnsortedQueue />);
    await screen.findByText('Placed datasheet');

    expect(within(row('Placed datasheet')).getByText('In book')).toBeTruthy();
    expect(within(row('Placed datasheet')).queryByText('Outside manuscript')).toBeNull();
    fireEvent.click(within(row('Placed datasheet')).getByRole('button', { name: 'More actions for Placed datasheet' }));
    expect(screen.queryByRole('menuitem', { name: 'Back to To place' })).toBeNull();
    expect(screen.queryByRole('menuitem', { name: 'Keep as reference' })).toBeNull();
  });
});

describe('Notebox multi-select', () => {
  async function selectBoth(titles: [string, string]) {
    render(<UnsortedQueue />);
    await screen.findByText(titles[0]);
    fireEvent.click(screen.getByRole('button', { name: 'Select' }));
    titles.forEach((title) => fireEvent.click(within(row(title)).getByRole('button', { name: title })));
    expect(screen.getByText('2 selected')).toBeTruthy();
  }

  it('Add category reports the note that failed and keeps only it selected', async () => {
    const first = noteboxNoteFixture({ id: 'first', title: 'First capture' });
    const second = noteboxNoteFixture({ id: 'second', title: 'Second capture' });
    activeNotes = [first, second];
    vi.mocked(placementApi.bulkAddNoteCategory).mockResolvedValue({
      category: 'garden',
      warnings: [],
      notes: [
        { note_id: 'first', outcome: { kind: 'added' }, note: { ...first, categories: ['garden'] } },
        { note_id: 'second', outcome: { kind: 'failed', reason: 'note file is unreadable' } },
      ],
    });
    await selectBoth(['First capture', 'Second capture']);

    fireEvent.click(screen.getByRole('button', { name: 'Add category…' }));
    const picker = screen.getByRole('dialog', { name: 'Add category · 2 notes' });
    fireEvent.change(within(picker).getByLabelText('Category'), { target: { value: 'garden' } });
    fireEvent.click(within(picker).getByRole('button', { name: 'Add category' }));

    const report = await screen.findByRole('dialog', { name: 'Add category #garden: 1 of 2 done' });
    expect(within(report).getByText('Second capture')).toBeTruthy();
    expect(within(report).getByText('Failed: note file is unreadable')).toBeTruthy();
    expect(placementApi.bulkAddNoteCategory).toHaveBeenCalledWith(['first', 'second'], 'garden');
    expect(within(row('First capture')).getByText('#garden')).toBeTruthy();
    fireEvent.click(within(report).getByRole('button', { name: 'OK' }));
    expect(screen.getByText('1 selected')).toBeTruthy();
    expect(within(row('Second capture')).getByRole('button', { name: 'Second capture' }).getAttribute('aria-pressed')).toBe('true');
  });

  it('refuses a category name with spaces before calling the backend', async () => {
    activeNotes = [noteboxNoteFixture({ id: 'a', title: 'Alpha' }), noteboxNoteFixture({ id: 'b', title: 'Beta' })];
    await selectBoth(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: 'Add category…' }));
    const picker = screen.getByRole('dialog');
    fireEvent.change(within(picker).getByLabelText('Category'), { target: { value: 'two words' } });
    fireEvent.click(within(picker).getByRole('button', { name: 'Add category' }));
    expect(within(picker).getByRole('alert').textContent).toBe('Category names have no spaces');
    expect(placementApi.bulkAddNoteCategory).not.toHaveBeenCalled();
  });

  it('refuses a category core withholds, with the reason, before calling the backend', async () => {
    useStore.setState({
      categories: [
        GARDEN,
        { name: 'vault', long_name: 'Vault', heading_level: 2, hidden_in_lists: true },
        { name: 'diary', long_name: 'Diary', heading_level: 2, hidden_in_lists: false, hide_tagged_notes: true },
        { name: 'drafts', long_name: 'Drafts', heading_level: 2, hidden_in_lists: false, exclude_from_search: true },
        { name: 'sketches', long_name: 'Sketches', heading_level: 3, hidden_in_lists: false, parent: 'drafts' },
      ],
    });
    activeNotes = [noteboxNoteFixture({ id: 'a', title: 'Alpha' }), noteboxNoteFixture({ id: 'b', title: 'Beta' })];
    await selectBoth(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: 'Add category…' }));
    const picker = screen.getByRole('dialog');
    const expectRefused = (name: string, reason: RegExp) => {
      fireEvent.change(within(picker).getByLabelText('Category'), { target: { value: name } });
      fireEvent.click(within(picker).getByRole('button', { name: 'Add category' }));
      expect(within(picker).getByRole('alert').textContent).toMatch(reason);
    };
    expectRefused('vault', /^#vault is hidden/);
    expectRefused('#diary', /^#diary hides its notes/);
    expectRefused('drafts', /^#drafts is excluded from search/);
    // A child inherits its ancestor's exclusion in core, so it is refused too.
    expectRefused('sketches', /^#sketches is excluded from search/);
    expect(placementApi.bulkAddNoteCategory).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBe(picker);
  });

  it('Keep as reference on notes already kept counts them, not "Kept 0"', async () => {
    const keptNote = (id: string, title: string) => {
      const note = noteboxNoteFixture({ id, title });
      note.metadata.lifecycle = { reference_only: true };
      return note;
    };
    activeNotes = [keptNote('a', 'Alpha'), keptNote('b', 'Beta')];
    await selectBoth(['Alpha', 'Beta']);

    fireEvent.click(screen.getByRole('button', { name: 'Keep as reference' }));
    await waitFor(() => expect(screen.queryByRole('toolbar')).toBeNull());
    const toast = useToastStore.getState().queuedToasts.at(-1)!;
    expect(toast.message).toBe('Kept 2 notes as reference');
    // Nothing changed in this pass, so there is nothing to undo.
    expect(toast.action).toBeUndefined();
    expect(api.setNoteReferenceOnly).not.toHaveBeenCalled();
  });

  it('Place under heading places in list order, chaining each note after the one before', async () => {
    const first = noteboxNoteFixture({ id: 'first', title: 'First capture' });
    const second = noteboxNoteFixture({ id: 'second', title: 'Second capture' });
    activeNotes = [first, second];
    vi.mocked(placementApi.placeNote).mockImplementation(async (id) => ({
      note: { ...activeNotes.find((note) => note.id === id)!, sorted: true }, repositioned_note_ids: [], warnings: [],
    }));
    await selectBoth(['First capture', 'Second capture']);

    fireEvent.click(screen.getByRole('button', { name: 'Place under heading…' }));
    const picker = screen.getByRole('dialog', { name: 'Place under heading · 2 notes' });
    fireEvent.click(within(picker).getByRole('button', { name: 'Place in book' }));

    await waitFor(() => expect(placementApi.placeNote).toHaveBeenCalledTimes(2));
    const orderedIds = activeNotes.map((note) => note.id);
    const [firstCall, secondCall] = vi.mocked(placementApi.placeNote).mock.calls;
    expect(firstCall).toEqual([orderedIds[0], { kind: 'under_category', category: 'garden' }, null]);
    expect(secondCall).toEqual([orderedIds[1], { kind: 'after_note', after_id: orderedIds[0], join: 'new_paragraph' }, null]);
    await waitFor(() => expect(screen.queryByRole('toolbar')).toBeNull());
    expect(useToastStore.getState().queuedToasts.at(-1)?.message).toBe('Placed 2 notes under Garden');
  });

  it('Trash asks first, removes the trashed rows and offers Undo', async () => {
    activeNotes = [noteboxNoteFixture({ id: 'a', title: 'Alpha' }), noteboxNoteFixture({ id: 'b', title: 'Beta' })];
    vi.mocked(requestConfirmation).mockResolvedValue(true);
    vi.mocked(api.requestDeletion).mockImplementation(async (id) => activeNotes.find((note) => note.id === id)!);
    await selectBoth(['Alpha', 'Beta']);

    fireEvent.click(screen.getByRole('button', { name: 'Trash' }));
    await waitFor(() => expect(screen.queryByText('Alpha', { selector: '.list-row__title' })).toBeNull());
    expect(requestConfirmation).toHaveBeenCalledWith(expect.objectContaining({ destructive: true }));
    expect(api.requestDeletion).toHaveBeenCalledTimes(2);
    const toast = useToastStore.getState().queuedToasts.at(-1)!;
    expect(toast.message).toBe('Moved 2 notes to Trash');
    await act(async () => { toast.action!.onAction(); });
    await waitFor(() => expect(api.restoreNote).toHaveBeenCalledTimes(2));
  });
});
