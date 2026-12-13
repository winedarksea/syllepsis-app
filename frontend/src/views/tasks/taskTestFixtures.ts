// TaskEntry builder shared by the Tasks view tests.
import type { TaskEntry } from '../../types';

export const TASK_FIXTURE_UPDATED = '2026-07-01T09:00:00Z';

export function taskEntry(id: string, overrides: Partial<TaskEntry> = {}): TaskEntry {
  return {
    id,
    title: `Task ${id}`,
    status: null,
    kind: 'todo',
    priority: 'standard',
    starred: false,
    categories: [],
    scheduled: null,
    started: null,
    due: null,
    completed: null,
    updated: TASK_FIXTURE_UPDATED,
    progress: null,
    aged_out: false,
    ...overrides,
  };
}
