// Compact sort control for note lists: a button reading e.g. "Updated ↓" that opens a menu with two
// radio groups, the field ("Sort by", task dates below a separator) and the direction ("Order").
// Picking either closes the menu and reports the whole new order; the caller owns persistence.

import type { RefObject } from 'react';
import {
  ALL_LIST_SORT_FIELDS,
  LIST_SORT_DIRECTIONS,
  LIST_SORT_FIELD_LABELS,
  PRIMARY_LIST_SORT_FIELDS,
  TASK_DATE_LIST_SORT_FIELDS,
  describeSortOrder,
  listSortDirectionLabel,
  withListSortField,
  type ListSortField,
  type ListSortOrder,
} from '../lib/listSortOrder';
import { Icon } from './Icon';
import { OverflowMenu, type OverflowMenuAnyEntry, type OverflowMenuGroupMember, type OverflowMenuRadioItem } from './OverflowMenu';
import './ListSortMenu.css';

export interface ListSortMenuProps {
  order: ListSortOrder;
  onChange: (order: ListSortOrder) => void;
  /** Fields to offer, e.g. without task dates where they mean nothing. Defaults to all. The
   * current `order.field` is offered even if missing here, so one field radio is always checked. */
  availableFields?: readonly ListSortField[];
  /** Accessible name of the opened menu. */
  ariaLabel?: string;
  align?: 'start' | 'end';
  className?: string;
  triggerRef?: RefObject<HTMLButtonElement | null>;
  registerDismissal?: (dismiss: () => void) => () => void;
}

const DEFAULT_MENU_ARIA_LABEL = 'Sort order';
const TRIGGER_ICON_SIZE = 18;

export function ListSortMenu({
  order,
  onChange,
  availableFields = ALL_LIST_SORT_FIELDS,
  ariaLabel = DEFAULT_MENU_ARIA_LABEL,
  align = 'end',
  className,
  triggerRef,
  registerDismissal,
}: ListSortMenuProps) {
  const description = describeSortOrder(order);

  function fieldItem(field: ListSortField): OverflowMenuRadioItem {
    return {
      type: 'radio',
      key: `field-${field}`,
      label: LIST_SORT_FIELD_LABELS[field],
      checked: order.field === field,
      onSelect: () => {
        const next = withListSortField(order, field);
        if (next !== order) onChange(next);
      },
    };
  }

  // The current field is always offered, even when the caller left it out of availableFields, so
  // the trigger, the checked radio and the list's real order always agree.
  const isOffered = (field: ListSortField) => field === order.field || availableFields.includes(field);
  const primaryFieldItems = PRIMARY_LIST_SORT_FIELDS.filter(isOffered).map(fieldItem);
  const taskDateFieldItems = TASK_DATE_LIST_SORT_FIELDS.filter(isOffered).map(fieldItem);
  const fieldSeparator: OverflowMenuGroupMember[] = primaryFieldItems.length > 0 && taskDateFieldItems.length > 0
    ? [{ type: 'separator', key: 'task-dates-separator' }]
    : [];

  const directionItems: OverflowMenuRadioItem[] = LIST_SORT_DIRECTIONS.map((direction) => ({
    type: 'radio',
    key: `direction-${direction}`,
    label: listSortDirectionLabel(order.field, direction),
    checked: order.direction === direction,
    onSelect: () => {
      if (direction !== order.direction) onChange({ field: order.field, direction });
    },
  }));

  const items: OverflowMenuAnyEntry[] = [
    {
      type: 'group',
      key: 'field',
      label: 'Sort by',
      items: [...primaryFieldItems, ...fieldSeparator, ...taskDateFieldItems],
    },
    { type: 'separator', key: 'direction-separator' },
    { type: 'group', key: 'direction', label: 'Order', items: directionItems },
  ];

  return (
    <OverflowMenu
      items={items}
      className={['list-sort-menu', className].filter(Boolean).join(' ')}
      triggerClassName="btn btn--ghost btn--sm list-sort-menu-trigger"
      triggerAriaLabel={description.accessibleLabel}
      triggerTitle={description.accessibleLabel}
      triggerContent={(
        <>
          <Icon name="sort" size={TRIGGER_ICON_SIZE} />
          <span className="list-sort-menu-trigger-label">{description.shortLabel}</span>
        </>
      )}
      triggerRef={triggerRef}
      menuAriaLabel={ariaLabel}
      align={align}
      registerDismissal={registerDismissal}
    />
  );
}
