// The Tasks view's one filter sheet, opened from the sliders icon in the header: scope ("Tasks" or
// "All notes"), then categories and importance as rows that open their checklists in place. The
// header badge counts the groups changed from their defaults; Reset all restores every default.
// Each group keeps at least one valid choice. Choices persist per book through the store's task
// preferences.

import { useId, useState, type ReactNode } from 'react';
import { Dialog } from '../../components/Dialog';
import { Icon } from '../../components/Icon';
import type { Priority, TaskListScope } from '../../types';
import { TASK_PRIORITIES, TASK_PRIORITY_LABELS } from './taskModel';
import { changedTaskFilterGroupCount, DEFAULT_TASK_PREFERENCES, type TaskPreferences } from './taskPreferences';

const FILTER_GROUP_ICON_SIZE = 20;

const SCOPE_CHOICES: { scope: TaskListScope; label: string; title: string }[] = [
  { scope: 'tasks', label: 'Tasks', title: 'To-dos and notes with a status' },
  { scope: 'all_notes', label: 'All notes', title: 'Every note, including ones without a status' },
];

type TaskFilterGroupId = 'categories' | 'importance';

interface TaskFiltersSheetProps {
  id: string;
  onClose: () => void;
  preferences: TaskPreferences;
  /** Categories on the listed tasks, hidden ones already left out. */
  categories: string[];
  /** The stored category selection limited to `categories` (empty: all). */
  effectiveSelectedCategories: string[];
  onChange: (changes: Partial<TaskPreferences>) => void;
}

export function TaskFiltersSheet({
  id, onClose, preferences, categories, effectiveSelectedCategories, onChange,
}: TaskFiltersSheetProps) {
  const [expandedGroup, setExpandedGroup] = useState<TaskFilterGroupId | null>(null);
  const toggleGroup = (group: TaskFilterGroupId) => setExpandedGroup((current) => (current === group ? null : group));
  const allCategoriesSelected = effectiveSelectedCategories.length === 0;
  const checkedCategoryCount = allCategoriesSelected ? categories.length : effectiveSelectedCategories.length;
  const isCategoryChecked = (category: string) => allCategoriesSelected || effectiveSelectedCategories.includes(category);

  const setCategoryEnabled = (category: string, enabled: boolean) => {
    const current = new Set(allCategoriesSelected ? categories : effectiveSelectedCategories);
    if (enabled) current.add(category);
    else current.delete(category);
    const selected = categories.filter((name) => current.has(name));
    onChange({ selectedCategories: selected.length === categories.length ? [] : selected });
  };

  const setPriorityEnabled = (priority: Priority, enabled: boolean) => {
    const current = new Set(preferences.selectedPriorities);
    if (enabled) current.add(priority);
    else current.delete(priority);
    onChange({ selectedPriorities: TASK_PRIORITIES.filter((option) => current.has(option)) });
  };

  const resetAll = () => onChange({
    scope: DEFAULT_TASK_PREFERENCES.scope,
    selectedCategories: [],
    selectedPriorities: DEFAULT_TASK_PREFERENCES.selectedPriorities,
  });

  const categorySummary = allCategoriesSelected
    ? 'All'
    : effectiveSelectedCategories.length === 1 ? effectiveSelectedCategories[0] : `${effectiveSelectedCategories.length} categories`;
  const prioritySummary = preferences.selectedPriorities.length === TASK_PRIORITIES.length
    ? 'All'
    : preferences.selectedPriorities.map((priority) => TASK_PRIORITY_LABELS[priority]).join(', ');
  const changedGroupCount = changedTaskFilterGroupCount(preferences, effectiveSelectedCategories);

  return (
    <Dialog
      open
      onClose={onClose}
      id={id}
      title="Task filters"
      size="sm"
      sheet
      className="task-filters"
      actions={(
        <>
          <button type="button" className="btn btn--ghost task-filters__reset" onClick={resetAll} disabled={changedGroupCount === 0}>
            Reset all
          </button>
          <button type="button" className="btn btn--primary task-filters__done" onClick={onClose}>Done</button>
        </>
      )}
    >
      <div className="segmented task-filters__scope" role="group" aria-label="Show">
        {SCOPE_CHOICES.map((choice) => (
          <button
            key={choice.scope}
            type="button"
            className="segmented__item"
            aria-pressed={preferences.scope === choice.scope}
            title={choice.title}
            onClick={() => onChange({ scope: choice.scope })}
          >
            {choice.label}
          </button>
        ))}
      </div>
      {categories.length > 0 && (
        <TaskFilterGroup
          label="Categories"
          icon="sell"
          summary={categorySummary}
          expanded={expandedGroup === 'categories'}
          onToggle={() => toggleGroup('categories')}
        >
          {categories.map((category) => (
            <label key={category} className="task-filters__check">
              <input
                type="checkbox"
                checked={isCategoryChecked(category)}
                // The last one stays on: an empty selection means "all", so clearing it would
                // check every box again instead of narrowing the list.
                disabled={checkedCategoryCount === 1 && isCategoryChecked(category)}
                onChange={(event) => setCategoryEnabled(category, event.target.checked)}
              />
              <span>{category}</span>
            </label>
          ))}
        </TaskFilterGroup>
      )}
      <TaskFilterGroup
        label="Importance"
        icon="low_priority"
        summary={prioritySummary}
        expanded={expandedGroup === 'importance'}
        onToggle={() => toggleGroup('importance')}
      >
        {TASK_PRIORITIES.map((priority) => (
          <label key={priority} className="task-filters__check">
            <input
              type="checkbox"
              checked={preferences.selectedPriorities.includes(priority)}
              // The last one stays on: no importance selected would hide every task.
              disabled={preferences.selectedPriorities.length === 1 && preferences.selectedPriorities.includes(priority)}
              onChange={(event) => setPriorityEnabled(priority, event.target.checked)}
            />
            <span>{TASK_PRIORITY_LABELS[priority]}</span>
          </label>
        ))}
      </TaskFilterGroup>
    </Dialog>
  );
}

interface TaskFilterGroupProps {
  label: string;
  icon: string;
  /** The current choice, shown at the row's end ("All", "Poetry", "Core"). */
  summary: string;
  expanded: boolean;
  onToggle: () => void;
  children: ReactNode;
}

function TaskFilterGroup({ label, icon, summary, expanded, onToggle, children }: TaskFilterGroupProps) {
  const choicesId = useId();
  return (
    <section className="task-filters__group">
      <button
        type="button"
        className="task-filters__row"
        aria-label={`${label}: ${summary}`}
        aria-expanded={expanded}
        aria-controls={expanded ? choicesId : undefined}
        onClick={onToggle}
      >
        <Icon name={icon} size={FILTER_GROUP_ICON_SIZE} />
        <span className="task-filters__row-label">{label}</span>
        <span className="task-filters__row-value">{summary}</span>
        <Icon name={expanded ? 'expand_less' : 'chevron_right'} size={FILTER_GROUP_ICON_SIZE} />
      </button>
      {expanded && (
        <div id={choicesId} className="task-filters__choices" role="group" aria-label={label}>
          {children}
        </div>
      )}
    </section>
  );
}
