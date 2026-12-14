import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import type { NoteDto, NoteStatus, TaskEntry } from '../../types';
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
  vi.mocked(api.setNoteWorkflowStatus).mockReset().mockImplementation(async (id, status) => savedNote(id, status));
  createNoteAndOpenEditor.mockReset().mockResolvedValue({ id: 'new' });
});

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  window.matchMedia = originalMatchMedia;
});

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

  it('a status change that lands after a scope switch leaves the new scope\'s list alone', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    let finishStatusChange: (note: NoteDto) => void = () => {};
    vi.mocked(api.setNoteWorkflowStatus).mockReturnValueOnce(new Promise((resolve) => { finishStatusChange = resolve; }));
    fireEvent.click(screen.getByRole('button', { name: /Status: No status\. Change status of Buy rope/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'In progress' }));

    const allNotes = [...tasks, taskEntry('plain', { title: 'Plain musing', kind: 'note' })];
    vi.mocked(api.taskList).mockResolvedValue(allNotes);
    openFilters();
    fireEvent.click(screen.getByRole('button', { name: 'All notes' }));
    await screen.findByText('Plain musing');
    await act(async () => finishStatusChange(savedNote('fresh', 'active')));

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

  it('the checklist count opens a read-only sheet of the open items', async () => {
    vi.mocked(api.getNote).mockResolvedValue({ id: 'meter', body: '- [x] zero\n- [ ] warm up\n- [ ] log offset\n' } as NoteDto);
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: 'Checklist of Calibrate meter: 1 of 3 done' }));
    const sheet = screen.getByRole('dialog', { name: 'Checklist: Calibrate meter' });
    expect(await within(sheet).findByText('warm up')).toBeTruthy();
    expect(within(sheet).getByText('log offset')).toBeTruthy();
    expect(within(sheet).queryByText('zero')).toBeNull();
    expect(within(sheet).queryByRole('checkbox')).toBeNull();
    expect(api.getNote).toHaveBeenCalledWith('meter');
  });

  it('a locked task\'s checklist sheet says so instead of listing ciphertext', async () => {
    vi.mocked(api.getNote).mockResolvedValue({ id: 'meter', body: 'ciphertext', pin_locked: true } as NoteDto);
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /^Checklist of Calibrate meter/ }));
    expect(await screen.findByText(/This task is locked/)).toBeTruthy();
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
