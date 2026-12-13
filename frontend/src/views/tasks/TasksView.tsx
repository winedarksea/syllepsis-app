// The Tasks view: every to-do and every note with a workflow status, as a Board (To-Do,
// In progress, Done) or a List grouped by status. Data comes from `task_list` (no note bodies);
// status changes use the metadata-only status command, so a quick change never rewrites a body.

import { useMemo } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { EmptyState } from '../../components/EmptyState';
import { PageHeader } from '../../components/PageHeader';
import { createNoteAndOpenEditor } from '../../lib/createNoteAndOpenEditor';
import { describeError } from '../../lib/describeError';
import { localDateString } from '../../lib/localDate';
import { useStore } from '../../lib/store';
import { showErrorToast } from '../../lib/toastStore';
import type { NoteStatus } from '../../types';
import { TaskBoard } from './TaskBoard';
import { TaskFilterBar } from './TaskFilterBar';
import { TaskList } from './TaskList';
import { filterTasks, groupTasksForBoard, groupTasksForList, taskFilterCategories, type TaskBoardColumnId } from './taskModel';
import type { TasksLayout } from './taskPreferences';
import { finishTaskSubjectFromTaskEntry, useFinishTaskFlow } from './useFinishTaskFlow';
import { useTaskList } from './useTaskList';
import { useTasksViewPositionMemory } from './useTasksViewPositionMemory';
import './TasksView.css';

const LAYOUT_CHOICES: { layout: TasksLayout; label: string }[] = [
  { layout: 'list', label: 'List' },
  { layout: 'board', label: 'Board' },
];

export function TasksView() {
  const preferences = useStore((state) => state.taskPreferences);
  const setTaskPreferences = useStore((state) => state.setTaskPreferences);
  const phoneColumn = useStore((state) => state.tasksViewPosition.boardColumn);
  const setTasksViewPosition = useStore((state) => state.setTasksViewPosition);
  const openEditor = useStore((state) => state.openEditor);
  const declaredCategories = useStore((state) => state.categories);
  const { tasks, loadError, busyTaskId, changeTaskStatus, reload } = useTaskList(preferences.scope);
  const { requestStatusChange, finishTaskDialog } = useFinishTaskFlow({
    applyStatus: changeTaskStatus,
    onFinishedWithFollowUp: reload,
  });
  const { rootRef, attachPane } = useTasksViewPositionMemory(tasks !== null, `${preferences.layout}:${phoneColumn}`);
  const today = localDateString();

  const hiddenCategoryNames = useMemo(
    () => new Set(declaredCategories.filter((category) => category.hidden_in_lists).map((category) => category.name)),
    [declaredCategories],
  );
  const filterCategories = useMemo(
    () => taskFilterCategories(tasks ?? [], hiddenCategoryNames),
    [tasks, hiddenCategoryNames],
  );
  // A stored choice that is no longer offered (category hidden or emptied) must not keep
  // filtering: its chip is gone, so the user could not turn it off.
  const effectiveSelectedCategories = useMemo(
    () => preferences.selectedCategories.filter((category) => filterCategories.includes(category)),
    [preferences.selectedCategories, filterCategories],
  );
  const visibleTasks = useMemo(
    () => filterTasks(tasks ?? [], {
      selectedCategories: effectiveSelectedCategories,
      selectedPriorities: preferences.selectedPriorities,
      hiddenCategoryNames,
    }),
    [tasks, effectiveSelectedCategories, preferences.selectedPriorities, hiddenCategoryNames],
  );
  const boardGroups = useMemo(() => groupTasksForBoard(visibleTasks), [visibleTasks]);
  const listGroups = useMemo(() => groupTasksForList(visibleTasks), [visibleTasks]);

  const openTask = (taskId: string) => {
    setTasksViewPosition({ focusedTaskId: taskId });
    openEditor(taskId);
  };
  const createTask = () => {
    createNoteAndOpenEditor('note', { classification: 'todo' })
      .catch((error) => showErrorToast(error, 'Could not create a task'));
  };
  const requestTaskStatusChange = (taskId: string, status: NoteStatus | null) => {
    const task = tasks?.find((candidate) => candidate.id === taskId);
    if (task) void requestStatusChange(finishTaskSubjectFromTaskEntry(task), status);
  };
  const showPhoneColumn = (column: TaskBoardColumnId) => setTasksViewPosition({ boardColumn: column });

  const layoutSwitch = (
    <div className="segmented" role="group" aria-label="Layout">
      {LAYOUT_CHOICES.map((choice) => (
        <button
          key={choice.layout}
          type="button"
          className="segmented__item"
          aria-pressed={preferences.layout === choice.layout}
          onClick={() => setTaskPreferences({ layout: choice.layout })}
        >
          {choice.label}
        </button>
      ))}
    </div>
  );

  const renderBody = () => {
    if (tasks === null) {
      return loadError ? null : <p className="tasks-view__loading">Loading tasks…</p>;
    }
    if (tasks.length === 0) {
      return (
        <EmptyState
          title="No tasks yet"
          description="New to-dos, and notes you give a status, show up here."
          action={{ label: 'New task', icon: 'add', onClick: createTask }}
        />
      );
    }
    if (preferences.layout === 'list') {
      return (
        <TaskList
          groups={listGroups}
          today={today}
          hiddenCategoryNames={hiddenCategoryNames}
          busyTaskId={busyTaskId}
          onOpenTask={openTask}
          onStatusChange={requestTaskStatusChange}
          onNewTask={createTask}
          attachPane={attachPane}
        />
      );
    }
    return (
      <TaskBoard
        tasks={visibleTasks}
        groups={boardGroups}
        today={today}
        hiddenCategoryNames={hiddenCategoryNames}
        busyTaskId={busyTaskId}
        phoneColumn={phoneColumn}
        onPhoneColumnChange={showPhoneColumn}
        onOpenTask={openTask}
        onStatusChange={requestTaskStatusChange}
        onNewTask={createTask}
        attachPane={attachPane}
      />
    );
  };

  return (
    <div className="tasks-view" ref={rootRef}>
      <PageHeader
        title="Tasks"
        secondary={(
          <TaskFilterBar
            preferences={preferences}
            categories={filterCategories}
            effectiveSelectedCategories={effectiveSelectedCategories}
            onChange={setTaskPreferences}
          />
        )}
      >
        {layoutSwitch}
      </PageHeader>
      {loadError !== null && (
        <DescribedErrorMessage className="tasks-view__error" prefix="Could not load tasks: " error={describeError(loadError)} />
      )}
      {renderBody()}
      {finishTaskDialog}
    </div>
  );
}
