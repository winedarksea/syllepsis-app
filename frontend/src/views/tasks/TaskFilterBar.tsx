// The Tasks view's filters: scope ("Tasks" or "All notes"), categories and importance. Choices
// persist per book through the store's task preferences. On the single-column (phone) layout each
// menu opens as a bottom sheet: a dropdown panel there overflowed the viewport.

import { useState, type ReactNode } from 'react';
import { Dialog } from '../../components/Dialog';
import { Icon } from '../../components/Icon';
import { useMediaQuery } from '../../lib/useMediaQuery';
import type { Priority, TaskListScope } from '../../types';
import { TASK_BOARD_SINGLE_COLUMN_QUERY, TASK_PRIORITIES, TASK_PRIORITY_LABELS } from './taskModel';
import type { TaskPreferences } from './taskPreferences';

const FILTER_ICON_SIZE = 16;

const SCOPE_CHOICES: { scope: TaskListScope; label: string; title: string }[] = [
  { scope: 'tasks', label: 'Tasks', title: 'To-dos and notes with a status' },
  { scope: 'all_notes', label: 'All notes', title: 'Every note, including ones without a status' },
];

interface TaskFilterBarProps {
  preferences: TaskPreferences;
  /** Categories on the listed tasks, hidden ones already left out. */
  categories: string[];
  /** The stored category selection limited to `categories` (empty: all). */
  effectiveSelectedCategories: string[];
  onChange: (changes: Partial<TaskPreferences>) => void;
}

export function TaskFilterBar({ preferences, categories, effectiveSelectedCategories, onChange }: TaskFilterBarProps) {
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

  const categoryLabel = allCategoriesSelected ? 'All categories' : `${effectiveSelectedCategories.length} categories`;
  const priorityLabel = preferences.selectedPriorities.length === TASK_PRIORITIES.length
    ? 'All importance'
    : preferences.selectedPriorities.map((priority) => TASK_PRIORITY_LABELS[priority]).join(', ');

  return (
    <div className="task-filter-bar">
      <div className="segmented" role="group" aria-label="Show">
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
        <FilterMenu label={categoryLabel} icon="sell" sheetTitle="Categories">
          <button type="button" className="task-filter-menu__action" onClick={() => onChange({ selectedCategories: [] })}>
            All categories
          </button>
          {categories.map((category) => (
            <label key={category} className="task-filter-menu__check">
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
        </FilterMenu>
      )}
      <FilterMenu label={priorityLabel} icon="priority_high" sheetTitle="Importance">
        {TASK_PRIORITIES.map((priority) => (
          <label key={priority} className="task-filter-menu__check">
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
      </FilterMenu>
    </div>
  );
}

interface FilterMenuProps {
  label: string;
  icon: string;
  /** Heading of the phone sheet. */
  sheetTitle: string;
  children: ReactNode;
}

function FilterMenu({ label, icon, sheetTitle, children }: FilterMenuProps) {
  const asSheet = useMediaQuery(TASK_BOARD_SINGLE_COLUMN_QUERY);
  const [sheetOpen, setSheetOpen] = useState(false);
  const triggerContent = (
    <>
      <Icon name={icon} size={FILTER_ICON_SIZE} />
      {label}
    </>
  );
  if (asSheet) {
    const closeSheet = () => setSheetOpen(false);
    return (
      <>
        <button type="button" className="btn btn--sm" aria-haspopup="dialog" onClick={() => setSheetOpen(true)}>
          {triggerContent}
        </button>
        <Dialog
          open={sheetOpen}
          onClose={closeSheet}
          sheet
          size="sm"
          title={sheetTitle}
          actions={<button type="button" className="btn btn--primary" onClick={closeSheet}>Done</button>}
        >
          <div className="task-filter-menu__sheet-choices">{children}</div>
        </Dialog>
      </>
    );
  }
  return (
    <details className="task-filter-menu">
      <summary className="btn btn--sm">{triggerContent}</summary>
      <div className="task-filter-menu__panel">{children}</div>
    </details>
  );
}
