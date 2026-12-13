import { describe, expect, it } from 'vitest';
import {
  filterTasks, groupTasksForBoard, groupTasksForList, taskDropStatusForColumn, taskFilterCategories,
  taskIsOverdue, taskPriorityLabel, taskProgressLabel, TASK_PRIORITIES,
} from './taskModel';
import { taskEntry } from './taskTestFixtures';

const ids = (tasks: { id: string }[]) => tasks.map((task) => task.id);

describe('Tasks board grouping', () => {
  it('puts a fresh to-do with no status in To-Do ahead of plain notes and deferred work', () => {
    const groups = groupTasksForBoard([
      taskEntry('plain', { kind: 'note', updated: '2026-07-09T00:00:00Z' }),
      taskEntry('deferred', { status: 'deferred', updated: '2026-07-08T00:00:00Z' }),
      taskEntry('fresh', { updated: '2026-07-02T00:00:00Z' }),
      taskEntry('unclear', { status: 'needs_clarification', updated: '2026-07-03T00:00:00Z' }),
    ]);
    expect(ids(groups.todo)).toEqual(['unclear', 'fresh', 'deferred', 'plain']);
  });

  it('orders open work by earliest due date, undated last', () => {
    const groups = groupTasksForBoard([
      taskEntry('undated', { status: 'open' }),
      taskEntry('later', { status: 'open', due: '2026-07-20' }),
      taskEntry('sooner', { status: 'open', due: '2026-07-05' }),
    ]);
    expect(ids(groups.todo)).toEqual(['sooner', 'later', 'undated']);
  });

  it('keeps cancelled apart in Done and folds aged-out tasks under Archived', () => {
    const groups = groupTasksForBoard([
      taskEntry('old-done', { status: 'done', completed: '2026-01-01', aged_out: true }),
      taskEntry('done-recent', { status: 'done', completed: '2026-07-01' }),
      taskEntry('done-newest', { status: 'done', completed: '2026-07-04' }),
      taskEntry('done-undated', { status: 'done' }),
      taskEntry('dropped', { status: 'cancelled', completed: '2026-07-02' }),
    ]);
    expect(ids(groups.done.done)).toEqual(['done-newest', 'done-recent', 'done-undated']);
    expect(ids(groups.done.cancelled)).toEqual(['dropped']);
    expect(ids(groups.done.archived)).toEqual(['old-done']);
  });

  it('only rewrites a status when the card moves to another column', () => {
    expect(taskDropStatusForColumn('deferred', 'todo')).toBeNull();
    expect(taskDropStatusForColumn('cancelled', 'done')).toBeNull();
    expect(taskDropStatusForColumn(null, 'active')).toBe('active');
    expect(taskDropStatusForColumn('active', 'done')).toBe('done');
    expect(taskDropStatusForColumn('done', 'todo')).toBe('open');
  });
});

describe('Tasks list grouping', () => {
  it('groups by status in workflow order and folds Archived by default', () => {
    const groups = groupTasksForList([
      taskEntry('archived', { status: 'done', aged_out: true }),
      taskEntry('done', { status: 'done' }),
      taskEntry('fresh'),
      taskEntry('active', { status: 'active' }),
      taskEntry('plain', { kind: 'note' }),
    ]);
    expect(groups.map((group) => group.id)).toEqual(['active', 'open', 'notes', 'done', 'archived']);
    expect(groups.find((group) => group.id === 'archived')?.foldedByDefault).toBe(true);
    expect(groups.find((group) => group.id === 'done')?.foldedByDefault).toBe(false);
  });
});

describe('Tasks filters and meta', () => {
  it('filters by importance and category but never hides an uncategorized task', () => {
    const tasks = [
      taskEntry('garden', { categories: ['garden'] }),
      taskEntry('house', { categories: ['house'] }),
      taskEntry('loose'),
      taskEntry('core', { priority: 'core', categories: ['garden'] }),
    ];
    const noneHidden = new Set<string>();
    expect(ids(filterTasks(tasks, { selectedCategories: ['garden'], selectedPriorities: TASK_PRIORITIES, hiddenCategoryNames: noneHidden })))
      .toEqual(['garden', 'loose', 'core']);
    expect(ids(filterTasks(tasks, { selectedCategories: [], selectedPriorities: ['core'], hiddenCategoryNames: noneHidden })))
      .toEqual(['core']);
  });

  it('treats a task tagged only with hidden categories as uncategorized, as its card shows it', () => {
    const tasks = [
      taskEntry('private', { categories: ['diary'] }),
      taskEntry('mixed', { categories: ['diary', 'house'] }),
      taskEntry('garden', { categories: ['garden'] }),
    ];
    const filters = { selectedCategories: ['garden'], selectedPriorities: TASK_PRIORITIES, hiddenCategoryNames: new Set(['diary']) };
    expect(ids(filterTasks(tasks, filters))).toEqual(['private', 'garden']);
    // A hidden category cannot be selected through a stale preference either.
    expect(ids(filterTasks(tasks, { ...filters, selectedCategories: ['diary'] }))).toEqual(['private']);
  });

  it('offers category chips from the tasks without hidden categories', () => {
    const tasks = [taskEntry('a', { categories: ['zeta', 'diary'] }), taskEntry('b', { categories: ['alpha'] })];
    expect(taskFilterCategories(tasks, new Set(['diary']))).toEqual(['alpha', 'zeta']);
  });

  it('shows only non-default facts: progress, non-standard importance, overdue open work', () => {
    expect(taskProgressLabel(taskEntry('a', { progress: { done: 2, total: 3 } }))).toBe('2/3');
    expect(taskProgressLabel(taskEntry('a'))).toBeNull();
    expect(taskPriorityLabel('standard')).toBeNull();
    expect(taskPriorityLabel('important')).toBe('Important');
    expect(taskIsOverdue(taskEntry('a', { due: '2026-07-01' }), '2026-07-02')).toBe(true);
    expect(taskIsOverdue(taskEntry('a', { due: '2026-07-01', status: 'done' }), '2026-07-02')).toBe(false);
    expect(taskIsOverdue(taskEntry('a', { due: '2026-07-02' }), '2026-07-02')).toBe(false);
  });
});
