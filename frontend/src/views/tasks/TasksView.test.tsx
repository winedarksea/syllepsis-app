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

afterEach(cleanup);

describe('TasksView', () => {
  it('lists tasks (scope "Tasks") in their board columns with the meta that sets them apart', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    expect(within(column('To-Do')).getByText('Buy rope')).toBeTruthy();
    expect(api.taskList).toHaveBeenCalledWith(expect.stringMatching(LOCAL_DATE_PATTERN), 'tasks');
    expect(within(column('In-Progress')).getByText('Calibrate meter')).toBeTruthy();
    expect(within(column('In-Progress')).getByText('1/3')).toBeTruthy();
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
    fireEvent.click(screen.getByRole('button', { name: 'All notes' }));
    await waitFor(() => expect(api.taskList).toHaveBeenLastCalledWith(expect.any(String), 'all_notes'));
    expect(useStore.getState().taskPreferences.scope).toBe('all_notes');
  });

  it('creates a to-do from "New task"', async () => {
    render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(within(column('To-Do')).getByRole('button', { name: /New task/ }));
    expect(createNoteAndOpenEditor).toHaveBeenCalledWith('note', { classification: 'todo' });
  });

  it('returns from an opened card to the same column, showing the kept list at once with focus on the card', async () => {
    const first = render(<TasksView />);
    await screen.findByText('Buy rope');
    fireEvent.click(screen.getByRole('button', { name: /In-Progress/, pressed: false }));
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
    expect(screen.getByRole('button', { name: /In-Progress/, pressed: true })).toBeTruthy();
    expect(document.activeElement?.closest('[data-task-id]')?.getAttribute('data-task-id')).toBe('meter');
    await act(async () => resolveReread(tasks));
  });
});
