import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { useToastStore, type Toast } from '../../lib/toastStore';
import type { NoteChecklist, NoteDto, NoteStatus, TaskEntry, WorkflowStatusChangeOutcome } from '../../types';
import { TasksView } from './TasksView';
import { taskEntry } from './taskTestFixtures';
import { forgetCachedTaskListForTests } from './useTaskList';
import { INITIAL_TASKS_VIEW_POSITION } from './tasksStoreSlice';
import { DEFAULT_TASK_PREFERENCES } from './taskPreferences';
import { TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX } from './taskModel';
import { fakeViewportWidth } from '../../test/fakeViewportWidth';

vi.mock('../../lib/api', () => ({
  api: {
    taskList: vi.fn(),
    setNoteWorkflowStatus: vi.fn(),
    getNote: vi.fn(),
    finishTaskWithFollowUp: vi.fn(),
    noteChecklist: vi.fn(),
    setChecklistItemChecked: vi.fn(),
    completionLog: vi.fn(),
    undoTaskReopening: vi.fn(),
  },
}));

const createNoteAndOpenEditor = vi.hoisted(() => vi.fn());
vi.mock('../../lib/createNoteAndOpenEditor', () => ({ createNoteAndOpenEditor }));

const LOCAL_DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;

function savedNote(id: string, status: NoteStatus | null): NoteDto {
  return {
    id,
    metadata: { status: status ?? undefined, dates: { updated: '2026-07-05T00:00:00Z', completed: status === 'done' ? { date: '2026-07-05' } : undefined } },
  } as unknown as NoteDto;
}

const tasks: TaskEntry[] = [
  taskEntry('fresh', { title: 'Buy rope' }),
  taskEntry('meter', { title: 'Calibrate meter', status: 'active', progress: { done: 1, total: 3 } }),
  taskEntry('later', { title: 'Paint shed', status: 'deferred', categories: ['garden', 'diary'] }),
  taskEntry('archived', { title: 'Old chore', status: 'done', completed: '2026-01-01', aged_out: true }),
  taskEntry('dropped', { title: 'Dropped idea', status: 'cancelled', completed: '2026-07-01' }),
];

const column = (label: string) => screen.getByRole('region', { name: label });
const openFilters = () => fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));

beforeEach(() => {
  forgetCachedTaskListForTests();
  useStore.setState({
    book: { name: 'Test', path: '/tmp/test-book', book_id: 'book-1', open_warning: null },
    view: 'tasks',
    taskPreferences: DEFAULT_TASK_PREFERENCES,
    tasksViewPosition: INITIAL_TASKS_VIEW_POSITION,
    categories: [
      { name: 'garden', long_name: 'Garden', heading_level: 1, hidden_in_lists: false },
      { name: 'diary', long_name: 'Diary', heading_level: 1, hidden_in_lists: true },
    ],
  });
  vi.mocked(api.taskList).mockReset().mockResolvedValue(tasks);
  vi.mocked(api.setNoteWorkflowStatus).mockReset().mockImplementation(async (id, status) => ({ note: savedNote(id, status) }));
  vi.mocked(api.undoTaskReopening).mockReset();
  createNoteAndOpenEditor.mockReset().mockResolvedValue({ id: 'new' });
});

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  useToastStore.getState().dismissAllToasts();
  window.matchMedia = originalMatchMedia;
});

/** Presses the Undo of the one toast titled `message`. */
function pressToastUndo(message: string) {
  const toast = useToastStore.getState().queuedToasts.find((candidate) => candidate.message === message);
  expect(toast?.action?.label).toBe('Undo');
  toast?.action?.onAction();
}

describe('TasksView', () => {
  it('lists tasks (scope "Tasks") in their board columns with the meta that sets them apart', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    expect(within(column('To-Do')).getByText('Buy rope')).toBeTruthy();
    expect(api.taskList).toHaveBeenCalledWith(expect.stringMatching(LOCAL_DATE_PATTERN), 'tasks');
    expect(within(column('In progress')).getByText('Calibrate meter')).toBeTruthy();
    expect(within(column('In progress')).getByText('1/3')).toBeTruthy();
    const done = column('Done');
    expect(within(done).getByRole('region', { name: 'Cancelled' })).toBeTruthy();
    expect(within(done).queryByText('Old chore')).toBeNull();
    fireEvent.click(within(done).getByRole('button', { name: /Archived \(1\)/ }));
    expect(within(done).getByText('Old chore')).toBeTruthy();
    // The hidden category is neither a card tag nor a filter chip.
    expect(screen.getByText('#garden')).toBeTruthy();
    expect(screen.queryByText(/diary/)).toBeNull();
  });

  it('changes a status from the card control with the local day, then rereads the list', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /Status: No status\. Change status of Buy rope/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'In progress' }));
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('fresh', 'active', expect.stringMatching(LOCAL_DATE_PATTERN)));
    await waitFor(() => expect(api.taskList).toHaveBeenCalledTimes(2));
  });

  it('moves a card dropped on another column, but not a deferred one dropped back into To-Do', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    const dropTask = (taskId: string, label: string) => {
      const dataTransfer = { effectAllowed: '', setData: vi.fn(), getData: vi.fn(() => taskId) };
      fireEvent.drop(column(label), { dataTransfer });
    };
    dropTask('later', 'To-Do');
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();
    dropTask('fresh', 'Done');
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('fresh', 'done', expect.any(String)));
  });

  it('dropping a task with unchecked items on Done asks first, and finishing it rereads the list', async () => {
    vi.mocked(api.getNote).mockResolvedValue({ id: 'meter', body: '- [x] zero\n- [ ] warm up\n- [ ] log offset\n' } as NoteDto);
    vi.mocked(api.finishTaskWithFollowUp).mockResolvedValue({
      original: savedNote('meter', 'done'), follow_up: { id: 'follow', title: 'Follow-up: Calibrate meter' } as NoteDto,
      reused_existing_follow_up: false,
    });
    render(<TasksView />);
    await screen.findByText('Calibrate meter');
    const dataTransfer = { effectAllowed: '', setData: vi.fn(), getData: vi.fn(() => 'meter') };
    fireEvent.drop(column('Done'), { dataTransfer });

    const dialog = await screen.findByRole('dialog', { name: 'Finish “Calibrate meter”?' });
    expect(within(dialog).getAllByRole('checkbox')).toHaveLength(2);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();
    expect(api.finishTaskWithFollowUp).toHaveBeenCalledWith(expect.objectContaining({
      original_id: 'meter', carried_items: ['warm up', 'log offset'],
    }));
    await waitFor(() => expect(api.taskList).toHaveBeenCalledTimes(2));
  });

  it('reopening from the status menu offers Undo with core\'s token, and Undo shows the restored task', async () => {
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValueOnce({ note: savedNote('dropped', 'open'), reopening_undo_token: 'token-1' });
    vi.mocked(api.undoTaskReopening).mockResolvedValue(savedNote('dropped', 'cancelled'));
    render(<TasksView />);
    await screen.findByText('Dropped idea');
    fireEvent.click(screen.getByRole('button', { name: /Change status of Dropped idea/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Open' }));
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('dropped', 'open', expect.any(String)));
    await waitFor(() => pressToastUndo('Reopened “Dropped idea”'));
    expect(api.undoTaskReopening).toHaveBeenCalledWith('dropped', 'token-1');
    await waitFor(() => expect(api.taskList).toHaveBeenCalledTimes(3));
  });

  it('dragging a done card back to In progress offers Undo; a change core reports as no reopening offers none', async () => {
    vi.mocked(api.undoTaskReopening).mockResolvedValue(savedNote('archived', 'done'));
    render(<TasksView />);
    await screen.findByText('Buy rope');
    const dropTask = (taskId: string, label: string) => {
      const dataTransfer = { effectAllowed: '', setData: vi.fn(), getData: vi.fn(() => taskId) };
      fireEvent.drop(column(label), { dataTransfer });
    };
    // The list shows Old chore as Done, but the stored note was already reopened elsewhere: core
    // answers without a token, so no toast offers to "restore" a finish that is no longer there.
    dropTask('archived', 'In progress');
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('archived', 'active', expect.any(String)));
    expect(useToastStore.getState().queuedToasts).toHaveLength(0);
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValueOnce({ note: savedNote('archived', 'active'), reopening_undo_token: 'token-2' });
    dropTask('archived', 'In progress');
    await waitFor(() => pressToastUndo('Reopened “Old chore”'));
    expect(api.undoTaskReopening).toHaveBeenCalledWith('archived', 'token-2');
  });

  it.each([
    ["conflict: reopened task changed: 'Dropped idea' changed after it was reopened, so it was left as it is",
      '“Dropped idea” changed after it was reopened, so it was left as it is.'],
    ['conflict: reopening undo unavailable: this reopening can no longer be undone, so the task was left as it is',
      'This reopening can no longer be undone. “Dropped idea” was left as it is.'],
  ])('a refused Undo says why (%s) and leaves the list alone', async (refusal, shownMessage) => {
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValueOnce({ note: savedNote('dropped', 'open'), reopening_undo_token: 'token-3' });
    vi.mocked(api.undoTaskReopening).mockRejectedValue(refusal);
    render(<TasksView />);
    await screen.findByText('Dropped idea');
    fireEvent.click(screen.getByRole('button', { name: /Change status of Dropped idea/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Open' }));
    await waitFor(() => pressToastUndo('Reopened “Dropped idea”'));
    await waitFor(() => expect(useToastStore.getState().queuedToasts.map((toast) => toast.message)).toContain(shownMessage));
    expect(api.taskList).toHaveBeenCalledTimes(2);
  });

  it('an Undo that failed to save offers to try again, which can then succeed', async () => {
    vi.mocked(api.setNoteWorkflowStatus).mockResolvedValueOnce({ note: savedNote('dropped', 'open'), reopening_undo_token: 'token-4' });
    vi.mocked(api.undoTaskReopening).mockRejectedValueOnce('io error: disk full').mockResolvedValueOnce(savedNote('dropped', 'cancelled'));
    render(<TasksView />);
    await screen.findByText('Dropped idea');
    fireEvent.click(screen.getByRole('button', { name: /Change status of Dropped idea/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Open' }));
    await waitFor(() => pressToastUndo('Reopened “Dropped idea”'));
    let retry: Toast | undefined;
    await waitFor(() => {
      retry = useToastStore.getState().queuedToasts.find((toast) => toast.message.startsWith('Could not undo reopening “Dropped idea”'));
      expect(retry?.action?.label).toBe('Try again');
    });
    retry?.action?.onAction();
    await waitFor(() => expect(api.undoTaskReopening).toHaveBeenCalledTimes(2));
    expect(vi.mocked(api.undoTaskReopening).mock.calls[1]).toEqual(['dropped', 'token-4']);
  });

  it('a status change that lands after a scope switch leaves the new scope\'s list alone', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    let finishStatusChange: (outcome: WorkflowStatusChangeOutcome) => void = () => {};
    vi.mocked(api.setNoteWorkflowStatus).mockReturnValueOnce(new Promise((resolve) => { finishStatusChange = resolve; }));
    fireEvent.click(screen.getByRole('button', { name: /Status: No status\. Change status of Buy rope/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'In progress' }));

    const allNotes = [...tasks, taskEntry('plain', { title: 'Plain musing', kind: 'note' })];
    vi.mocked(api.taskList).mockResolvedValue(allNotes);
    openFilters();
    fireEvent.click(screen.getByRole('button', { name: 'All notes' }));
    await screen.findByText('Plain musing');
    await act(async () => finishStatusChange({ note: savedNote('fresh', 'active') }));

    // No reread under the old "Tasks" scope, and the All-notes list stays on screen.
    expect(vi.mocked(api.taskList).mock.calls.map((call) => call[1])).toEqual(['tasks', 'all_notes']);
    expect(screen.getByText('Plain musing')).toBeTruthy();
  });

  it('"All notes" asks for every note and the choice persists in the store', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    openFilters();
    fireEvent.click(screen.getByRole('button', { name: 'All notes' }));
    await waitFor(() => expect(api.taskList).toHaveBeenLastCalledWith(expect.any(String), 'all_notes'));
    expect(useStore.getState().taskPreferences.scope).toBe('all_notes');
    // The changed scope shows on the header's Filters badge.
    expect(screen.getByRole('button', { name: 'Filters (1)' })).toBeTruthy();
  });

  it('creates a to-do from the header\'s New task', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: 'New task' }));
    expect(createNoteAndOpenEditor).toHaveBeenCalledWith('note', { classification: 'todo' });
  });

  it('returns from an opened card to the same column, showing the kept list at once with focus on the card', async () => {
    fakeViewportWidth(TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX);
    const first = render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /In progress/, pressed: false }));
    expect(useStore.getState().tasksViewPosition.boardColumn).toBe('active');
    fireEvent.click(screen.getByText('Calibrate meter'));
    expect(useStore.getState().view).toBe('editor');
    expect(useStore.getState().tasksViewPosition.focusedTaskId).toBe('meter');
    first.unmount();

    let resolveReread: (value: TaskEntry[]) => void = () => {};
    vi.mocked(api.taskList).mockReturnValueOnce(new Promise((resolve) => { resolveReread = resolve; }));
    render(<TasksView />);
    // Shown from the kept copy before the reread lands.
    expect(screen.getByText('Calibrate meter')).toBeTruthy();
    expect(screen.getByRole('button', { name: /In progress/, pressed: true })).toBeTruthy();
    expect(document.activeElement?.closest('[data-task-id]')?.getAttribute('data-task-id')).toBe('meter');
    await act(async () => resolveReread(tasks));
  });
});

/** The meter's checklist with its first `doneCount` items checked. */
function meterChecklist(doneCount: number): NoteChecklist {
  const texts = ['zero', 'warm up', 'log offset'];
  return {
    note_id: 'meter', revision: `r${doneCount}`,
    items: texts.map((text, index) => ({ index, text, status: index < doneCount ? 'done' : 'open' })),
    progress: { done: doneCount, total: texts.length },
  };
}

const HANDOFF = {
  follow_up_id: 'follow', handed_off_on: '2026-07-04', completed_count: 1, carried_count: 1, new_count: 1, left_behind_count: 1,
};

// Both layouts, wide and phone: the count, the follow-up choice and the handoff lines are the same.
describe.each([
  ['board', TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX + 1], ['list', TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX + 1],
  ['board', TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX], ['list', TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX],
] as const)('TasksView checklist and handoff (%s, %i px)', (layout, viewportWidth) => {
  beforeEach(() => {
    fakeViewportWidth(viewportWidth);
    useStore.setState({ taskPreferences: { ...DEFAULT_TASK_PREFERENCES, layout } });
    vi.mocked(api.noteChecklist).mockReset().mockResolvedValue(meterChecklist(1));
    vi.mocked(api.setChecklistItemChecked).mockReset()
      .mockResolvedValueOnce({ note: {} as NoteDto, checklist: meterChecklist(2) })
      .mockResolvedValueOnce({ note: {} as NoteDto, checklist: meterChecklist(3) });
  });

  const openMeterChecklist = async () => {
    render(<TasksView />);
    fireEvent.click(await screen.findByRole('button', { name: 'Checklist of Calibrate meter: 1/3 done' }));
    const sheet = screen.getByRole('dialog', { name: 'Checklist: Calibrate meter' });
    await within(sheet).findByRole('checkbox', { name: 'warm up' });
    return sheet;
  };

  it('ticks items in place, leaves the task open, then offers to finish it', async () => {
    const sheet = await openMeterChecklist();
    expect((within(sheet).getByRole('checkbox', { name: 'zero' }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(within(sheet).getByRole('checkbox', { name: 'warm up' }));
    fireEvent.click(within(sheet).getByRole('checkbox', { name: 'log offset' }));
    // Shown at once, before either save lands.
    expect(within(sheet).getByText('3 of 3 done')).toBeTruthy();

    const markDone = await within(sheet).findByRole('button', { name: 'Mark done' });
    expect(vi.mocked(api.setChecklistItemChecked).mock.calls).toEqual([['meter', 1, true, 'r1'], ['meter', 2, true, 'r2']]);
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();

    fireEvent.click(markDone);
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('meter', 'done', expect.any(String)));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('says a locked task is locked and shows none of its items', async () => {
    vi.mocked(api.noteChecklist).mockRejectedValue('pin-lock error: the checklist of a PIN-locked note cannot be read or ticked');
    render(<TasksView />);
    fireEvent.click(await screen.findByRole('button', { name: /^Checklist of Calibrate meter/ }));
    expect(await screen.findByText(/This task is locked/)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('shows what was handed on and what was copied, and nothing for a task without a record', async () => {
    vi.mocked(api.taskList).mockResolvedValue([
      taskEntry('original', { title: 'Write report', status: 'done', completed: '2026-07-04', handoff: HANDOFF }),
      taskEntry('follow', { title: 'Report, part two', continues: { original_id: 'original', created_on: '2026-07-04', copied_count: 1, new_count: 1 } }),
      taskEntry('plain', { title: 'Plain chore', status: 'done', completed: '2026-07-04' }),
    ]);
    render(<TasksView />);
    expect(await screen.findByText('Done · 1 completed · 1 copied · 1 left behind · 1 new')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open follow-up of Write report' })).toBeTruthy();
    expect(screen.getByText('Follow-up: 1 copied + 1 new')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open original of Report, part two' })).toBeTruthy();
    expect(document.querySelectorAll('.task-handoff-lines')).toHaveLength(2);
  });
});

describe('TasksView Completion log', () => {
  it('opens from the view menu, says it lists current completions, and leaves the saved layout alone', async () => {
    vi.mocked(api.completionLog).mockResolvedValue({
      days: [{ date: '2026-07-04', tasks: [taskEntry('original', { title: 'Write report', status: 'done', handoff: HANDOFF })] }],
      done_without_date: [], cancelled: [],
      history: [{
        date: '2026-07-04',
        events: [
          { note_id: 'original', title: 'Write report', event: 'done' },
          { note_id: 'original', title: 'Write report', event: 'handed_off', follow_up_id: 'part-two' },
          { note_id: 'original', title: 'Write report', event: 'reopened' },
        ],
      }],
    });
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: 'View as Board' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Completion log' }));
    expect(await screen.findByText('Write report')).toBeTruthy();
    expect(screen.getByText(/^Currently completed tasks/)).toBeTruthy();
    expect(screen.getByText(/1 copied/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByText('Done · Handed off · Reopened')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open follow-up of Write report' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Filters/ })).toBeNull();
    expect(useStore.getState().taskPreferences.layout).toBe('board');

    fireEvent.click(screen.getByRole('button', { name: 'View as Completion log' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Board' }));
    expect(screen.getByText('Buy rope')).toBeTruthy();
  });

  it('"Include archived" (off at first) rereads the log with archived tasks, which are tagged', async () => {
    const shelved = taskEntry('shelved', { title: 'Shelved chore', status: 'done', completed: '2026-07-02', archived: true });
    vi.mocked(api.completionLog).mockReset()
      .mockResolvedValueOnce({ days: [], done_without_date: [], cancelled: [], history: [] })
      .mockResolvedValueOnce({
        days: [{ date: '2026-07-02', tasks: [shelved] }], done_without_date: [], cancelled: [],
        history: [{ date: '2026-07-02', events: [{ note_id: 'shelved', title: 'Shelved chore', event: 'done', archived: true }] }],
      });
    useStore.setState({ tasksViewPosition: { ...INITIAL_TASKS_VIEW_POSITION, completionLogShown: true } });
    render(<TasksView />);
    const toggle = await screen.findByRole('checkbox', { name: 'Include archived' });
    expect((toggle as HTMLInputElement).checked).toBe(false);
    expect(api.completionLog).toHaveBeenLastCalledWith(undefined, false);
    fireEvent.click(toggle);
    expect(await screen.findByText('Shelved chore')).toBeTruthy();
    expect(api.completionLog).toHaveBeenLastCalledWith(undefined, true);
    expect(screen.getByText('Archived')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByText('Archived')).toBeTruthy();
  });
});

// Galaxy A03s WebView width, the phone the board review was done on.
const PHONE_VIEWPORT_WIDTH_PX = 384;

describe('TasksView single-column board (phone)', () => {
  beforeEach(() => {
    fakeViewportWidth(PHONE_VIEWPORT_WIDTH_PX);
  });

  it('drops the drag handle and the status menu for a Move button on every card', async () => {
    const { container } = render(<TasksView />);
    await screen.findByText('Buy rope');
    expect(container.querySelector('.task-card__drag-handle')).toBeNull();
    expect(screen.queryByRole('button', { name: /Change status of/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Move Buy rope, now No status' })).toBeTruthy();
  });

  it('Move marks the current status and routes a choice through the status write', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /^Move Paint shed/ }));
    const sheet = screen.getByRole('dialog', { name: 'Move “Paint shed”' });
    expect(within(sheet).getByRole('button', { current: true }).textContent).toContain('Deferred');
    fireEvent.click(within(sheet).getByRole('button', { name: /In progress/ }));
    expect(screen.queryByRole('dialog')).toBeNull();
    await waitFor(() => expect(api.setNoteWorkflowStatus).toHaveBeenCalledWith('later', 'active', expect.stringMatching(LOCAL_DATE_PATTERN)));
  });

  it('Move to Done on a task with unchecked items opens Finish instead of writing', async () => {
    vi.mocked(api.getNote).mockResolvedValue({ id: 'meter', body: '- [x] zero\n- [ ] warm up\n- [ ] log offset\n' } as NoteDto);
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /^Move Calibrate meter/ }));
    fireEvent.click(within(screen.getByRole('dialog', { name: 'Move “Calibrate meter”' })).getByRole('button', { name: /Done/ }));
    expect(await screen.findByRole('dialog', { name: 'Finish “Calibrate meter”?' })).toBeTruthy();
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();
  });

  it('opens one filter sheet and keeps its choices', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    openFilters();
    const sheet = screen.getByRole('dialog', { name: 'Task filters' });
    fireEvent.click(within(sheet).getByRole('button', { name: /^Importance/ }));
    fireEvent.click(within(sheet).getByRole('checkbox', { name: 'Core' }));
    expect(useStore.getState().taskPreferences.selectedPriorities).toEqual(['standard', 'important']);
    fireEvent.click(within(sheet).getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('button', { name: 'Filters (1)' })).toBeTruthy();
  });

  it('puts the column tabs on the header\'s action row, with totals in their names', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    const tabs = screen.getByRole('group', { name: 'Board column' });
    expect(tabs.closest('.page-header-secondary')).toBeTruthy();
    expect(within(tabs).getByRole('button', { name: /^To-Do, \d+$/, pressed: true })).toBeTruthy();
    fireEvent.click(within(tabs).getByRole('button', { name: /^In progress/ }));
    expect(useStore.getState().tasksViewPosition.boardColumn).toBe('active');
  });

  it('switches to List from the view menu, which drops the column tabs', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: 'View as Board' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'List' }));
    expect(useStore.getState().taskPreferences.layout).toBe('list');
    expect(screen.queryByRole('group', { name: 'Board column' })).toBeNull();
  });

  it('keeps the drag handle on a wide board', async () => {
    fakeViewportWidth(TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX + 1);
    const { container } = render(<TasksView />);
    await screen.findByText('Buy rope');
    expect(container.querySelectorAll('.task-card__drag-handle').length).toBeGreaterThan(0);
    expect(screen.queryByRole('button', { name: /^Move / })).toBeNull();
  });
});
