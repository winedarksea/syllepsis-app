// The Tasks view: every to-do and every note with a workflow status, as a Board (To-Do,
// In progress, Done) or a List grouped by status, plus the Completion log. Data comes from `task_list` (no note bodies);
// status changes use the metadata-only status command, so a quick change never rewrites a body.

import { useId, useMemo, useState } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { EmptyState } from '../../components/EmptyState';
import { FiltersButton } from '../../components/FiltersButton';
import { Icon } from '../../components/Icon';
import { PageHeader } from '../../components/PageHeader';
import { createNoteAndOpenEditor } from '../../lib/createNoteAndOpenEditor';
import { describeError } from '../../lib/describeError';
import { localDateString } from '../../lib/localDate';
import { useStore } from '../../lib/store';
import { showErrorToast } from '../../lib/toastStore';
import { useMediaQuery } from '../../lib/useMediaQuery';
import type { NoteStatus, TaskEntry } from '../../types';
import { CompletionLog } from '../book/CompletionLog';
import { TaskBoard } from './TaskBoard';
import { TaskChecklistSheet } from './TaskChecklistSheet';
import { TaskFiltersSheet } from './TaskFiltersSheet';
import { changedTaskFilterGroupCount } from './taskPreferences';
import { TaskList } from './TaskList';
import { TaskBoardTabs, TasksLayoutMenu, type TasksViewChoice } from './TasksHeaderControls';
import {
  filterTasks, groupTasksForBoard, groupTasksForList, taskFilterCategories, TASK_BOARD_SINGLE_COLUMN_QUERY,
  type TaskBoardColumnId,
} from './taskModel';
import { finishTaskSubjectFromTaskEntry, useFinishTaskFlow } from './useFinishTaskFlow';
import { useTaskList } from './useTaskList';
import { useTasksViewPositionMemory } from './useTasksViewPositionMemory';
import './TasksView.css';

const NEW_TASK_ICON_SIZE = 22;

export function TasksView() {
  const preferences = useStore((state) => state.taskPreferences);
  const setTaskPreferences = useStore((state) => state.setTaskPreferences);
  const phoneColumn = useStore((state) => state.tasksViewPosition.boardColumn);
  const completionLogShown = useStore((state) => state.tasksViewPosition.completionLogShown);
  const setTasksViewPosition = useStore((state) => state.setTasksViewPosition);
  const openEditor = useStore((state) => state.openEditor);
  const declaredCategories = useStore((state) => state.categories);
  const { tasks, loadError, busyTaskId, changeTaskStatus, showChecklistProgress, reload } = useTaskList(preferences.scope);
  const { requestStatusChange, requestFinishWithFollowUp, finishTaskDialog } = useFinishTaskFlow({
    applyStatus: changeTaskStatus,
    onFinishedWithFollowUp: reload,
  });
  const { rootRef, attachPane } = useTasksViewPositionMemory(tasks !== null, `${preferences.layout}:${phoneColumn}`);
  const today = localDateString();
  const singleColumn = useMediaQuery(TASK_BOARD_SINGLE_COLUMN_QUERY);
  const [filtersOpen, setFiltersOpen] = useState(false);
  // Held as opened: ticking or a reread may drop the task from the filtered list under the sheet.
  const [checklistTask, setChecklistTask] = useState<TaskEntry | null>(null);
  const filtersSheetId = useId();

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
  const requestTaskFollowUp = (taskId: string) => {
    const task = tasks?.find((candidate) => candidate.id === taskId);
    if (task) void requestFinishWithFollowUp(finishTaskSubjectFromTaskEntry(task));
  };
  const openChecklist = (taskId: string) => {
    setChecklistTask(tasks?.find((candidate) => candidate.id === taskId) ?? null);
  };
  /** The other side of a handoff; Back returns focus to the task it was opened from. */
  const openLinkedNote = (taskId: string, linkedNoteId: string) => {
    setTasksViewPosition({ focusedTaskId: taskId });
    openEditor(linkedNoteId);
  };
  const showView = (choice: TasksViewChoice) => {
    setTasksViewPosition({ completionLogShown: choice === 'completion_log' });
    if (choice !== 'completion_log') setTaskPreferences({ layout: choice });
  };
  const showPhoneColumn = (column: TaskBoardColumnId) => setTasksViewPosition({ boardColumn: column });
  const showBoardTabs = !completionLogShown && singleColumn && preferences.layout === 'board' && tasks !== null && tasks.length > 0;

  const renderBody = () => {
    if (completionLogShown) {
      return <div className="tasks-view__completion-log"><CompletionLog onOpenNote={openTask} /></div>;
    }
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
          onFinishWithFollowUp={requestTaskFollowUp}
          onOpenChecklist={openChecklist}
          onOpenLinkedNote={openLinkedNote}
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
        singleColumn={singleColumn}
        onOpenTask={openTask}
        onStatusChange={requestTaskStatusChange}
        onFinishWithFollowUp={requestTaskFollowUp}
        onOpenChecklist={openChecklist}
        onOpenLinkedNote={openLinkedNote}
        attachPane={attachPane}
      />
    );
  };

  return (
    <div className="tasks-view" ref={rootRef}>
      {/* Status leads: on the phone board the column tabs are the action row; List starts with
          its status groups. The plus creates a task from either layout. */}
      <PageHeader
        title="Tasks"
        toolsBesideTitle
        viewMenu={(
          <TasksLayoutMenu
            layout={completionLogShown ? 'completion_log' : preferences.layout}
            onLayoutChange={showView}
          />
        )}
        secondary={showBoardTabs
          ? <TaskBoardTabs groups={boardGroups} column={phoneColumn} onColumnChange={showPhoneColumn} />
          : undefined}
      >
        {/* The log lists every finished task; the filters do not apply to it. */}
        {!completionLogShown && (
          <FiltersButton
            activeCount={changedTaskFilterGroupCount(preferences, effectiveSelectedCategories)}
            expanded={filtersOpen}
            controlsId={filtersSheetId}
            onOpen={() => setFiltersOpen(true)}
          />
        )}
        <button
          type="button"
          className="btn btn--primary btn--icon tasks-view__new-task"
          aria-label="New task"
          title="New task"
          onClick={createTask}
        >
          <Icon name="add" size={NEW_TASK_ICON_SIZE} />
        </button>
      </PageHeader>
      {filtersOpen && (
        <TaskFiltersSheet
          id={filtersSheetId}
          onClose={() => setFiltersOpen(false)}
          preferences={preferences}
          categories={filterCategories}
          effectiveSelectedCategories={effectiveSelectedCategories}
          onChange={setTaskPreferences}
        />
      )}
      {loadError !== null && (
        <DescribedErrorMessage className="tasks-view__error" prefix="Could not load tasks: " error={describeError(loadError)} />
      )}
      {renderBody()}
      {finishTaskDialog}
      {checklistTask && (
        <TaskChecklistSheet
          key={checklistTask.id}
          task={tasks?.find((candidate) => candidate.id === checklistTask.id) ?? checklistTask}
          onClose={() => setChecklistTask(null)}
          onOpenTask={() => openTask(checklistTask.id)}
          onMarkDone={() => requestTaskStatusChange(checklistTask.id, 'done')}
          onFinishWithFollowUp={() => requestTaskFollowUp(checklistTask.id)}
          onChecklistRead={showChecklistProgress}
          onTicksSettledAfterClose={reload}
        />
      )}
    </div>
  );
}
