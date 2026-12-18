import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('./ipcTiming', () => ({ invoke: vi.fn(async () => []) }));

import { invoke } from './ipcTiming';
import { api } from './api';
import { currentPossibleWriteRevision, recordInvokedCommand } from './ipcWriteRevision';
import { localDateString } from './localDate';

describe('task api wrappers', () => {
  beforeEach(() => vi.mocked(invoke).mockClear());

  it('send the given local date, or today by default', async () => {
    await api.taskList('2026-07-04');
    expect(invoke).toHaveBeenLastCalledWith('task_list', { todayDate: '2026-07-04', scope: 'tasks' });
    await api.taskList('2026-07-04', 'all_notes');
    expect(invoke).toHaveBeenLastCalledWith('task_list', { todayDate: '2026-07-04', scope: 'all_notes' });
    await api.completionLog();
    expect(invoke).toHaveBeenLastCalledWith('completion_log', { todayDate: localDateString(), includeArchived: false });
    await api.completionLog('2026-07-04', true);
    expect(invoke).toHaveBeenLastCalledWith('completion_log', { todayDate: '2026-07-04', includeArchived: true });
  });

  it('send an undo of a reopening as one request', async () => {
    const request = {
      note_id: 'task', previous_status: 'done' as const, previous_completed: '2026-07-01',
      previous_started: null, reopened_status: 'open' as const,
    };
    await api.undoTaskReopening(request);
    expect(invoke).toHaveBeenLastCalledWith('undo_task_reopening', { request });
  });

  it('are read-only, so they never mark held list views stale', () => {
    const start = currentPossibleWriteRevision();
    recordInvokedCommand('task_list');
    recordInvokedCommand('completion_log');
    expect(currentPossibleWriteRevision()).toBe(start);
  });
});
