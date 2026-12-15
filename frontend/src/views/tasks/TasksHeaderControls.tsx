// Header pieces of the Tasks view: the view menu beside the title ("Board ▾" switches to List or
// the Completion log) and
// the board's column tabs on the action row of the single-column (phone) layout. The tabs show
// each column's total; narrow screens drop the totals visually, never from the accessible names.

import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuRadioItem } from '../../components/OverflowMenu';
import { boardColumnTaskCount, TASK_BOARD_COLUMNS, type TaskBoardColumnId, type TaskBoardGroups } from './taskModel';
import type { TasksLayout } from './taskPreferences';

const VIEW_MENU_ICON_SIZE = 20;
const VIEW_MENU_CARET_SIZE = 18;

/** What the view menu offers: the two layouts of open work, and the log of finished work. */
export type TasksViewChoice = TasksLayout | 'completion_log';

const LAYOUT_CHOICES: { layout: TasksViewChoice; label: string; icon: string }[] = [
  { layout: 'board', label: 'Board', icon: 'view_kanban' },
  { layout: 'list', label: 'List', icon: 'view_list' },
  { layout: 'completion_log', label: 'Completion log', icon: 'task_alt' },
];

export function TasksLayoutMenu({ layout, onLayoutChange }: {
  layout: TasksViewChoice;
  onLayoutChange: (layout: TasksViewChoice) => void;
}) {
  const current = LAYOUT_CHOICES.find((choice) => choice.layout === layout) ?? LAYOUT_CHOICES[0];
  const items: OverflowMenuRadioItem[] = LAYOUT_CHOICES.map((choice) => ({
    type: 'radio',
    key: choice.layout,
    label: choice.label,
    checked: choice.layout === layout,
    onSelect: () => { if (choice.layout !== layout) onLayoutChange(choice.layout); },
  }));
  return (
    <OverflowMenu
      items={items}
      className="tasks-layout-menu"
      triggerClassName="btn btn--sm tasks-layout-menu__trigger"
      triggerAriaLabel={`View as ${current.label}`}
      triggerTitle={`View as ${current.label}`}
      triggerContent={(
        <>
          <Icon name={current.icon} size={VIEW_MENU_ICON_SIZE} className="tasks-layout-menu__icon" />
          <span className="tasks-layout-menu__label">{current.label}</span>
          <Icon name="expand_more" size={VIEW_MENU_CARET_SIZE} />
        </>
      )}
      menuAriaLabel="View as"
      align="start"
    />
  );
}

export function TaskBoardTabs({ groups, column, onColumnChange }: {
  groups: TaskBoardGroups;
  column: TaskBoardColumnId;
  onColumnChange: (column: TaskBoardColumnId) => void;
}) {
  return (
    <div className="task-board-tabs" role="group" aria-label="Board column">
      {TASK_BOARD_COLUMNS.map((entry) => {
        const count = boardColumnTaskCount(groups, entry.id);
        return (
          <button
            key={entry.id}
            type="button"
            className="task-board-tabs__tab"
            aria-pressed={column === entry.id}
            aria-label={`${entry.label}, ${count}`}
            onClick={() => onColumnChange(entry.id)}
          >
            <span className="task-board-tabs__label">{entry.label}</span>
            <span className="task-board-tabs__count" aria-hidden="true">{count}</span>
          </button>
        );
      })}
    </div>
  );
}
