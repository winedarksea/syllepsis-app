// "More actions" button plus its menu, following the WAI-ARIA menu-button pattern: opening focuses
// the first enabled item, arrows / Home / End move between items, Escape closes and returns focus
// to the trigger, and a click or focus move outside closes it. Used by the editor header and by
// page headers that collapse their actions on narrow screens. Radio items (menuitemradio) and
// labelled groups let a menu hold a single choice, e.g. the list sort control.

import { useEffect, useId, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode, type RefObject } from 'react';
import { Icon } from './Icon';
import { useAnchoredPopoverPosition } from '../lib/useAnchoredPopoverPosition';
import './OverflowMenu.css';

export interface OverflowMenuItem {
  type?: 'item';
  key: string;
  label: string;
  onSelect: () => void;
  disabled?: boolean;
  /** Destructive action (delete): drawn in the error color. */
  danger?: boolean;
  /** Material Symbols ligature. */
  icon?: string;
  /** Tooltip, e.g. why the item is disabled. */
  title?: string;
  /** Shown after the label, e.g. a count badge. */
  trailing?: ReactNode;
  /** For items that toggle a panel: the panel's id and whether it is shown. */
  ariaControls?: string;
  ariaExpanded?: boolean;
}

export interface OverflowMenuSeparator {
  type: 'separator';
  key: string;
}

/** One choice of a set (role="menuitemradio"); the checked one shows a check mark. */
export interface OverflowMenuRadioItem {
  type: 'radio';
  key: string;
  label: string;
  checked: boolean;
  onSelect: () => void;
  disabled?: boolean;
  title?: string;
}

export type OverflowMenuGroupMember = OverflowMenuItem | OverflowMenuRadioItem | OverflowMenuSeparator;

/** Items under a visible heading that also names them for assistive tech (role="group"). Groups do not nest. */
export interface OverflowMenuGroup {
  type: 'group';
  key: string;
  label: string;
  items: OverflowMenuGroupMember[];
}

/** Plain actions: what hosts that may also render the entries as inline buttons (PageHeader) accept. */
export type OverflowMenuEntry = OverflowMenuItem | OverflowMenuSeparator;

/** Everything a menu can hold, including single-choice radio items and groups. */
export type OverflowMenuAnyEntry = OverflowMenuGroupMember | OverflowMenuGroup;

export interface OverflowMenuProps {
  items: OverflowMenuAnyEntry[];
  /** Accessible name of the trigger button. */
  triggerAriaLabel: string;
  triggerTitle?: string;
  /** Trigger contents; defaults to a "more" icon. */
  triggerContent?: ReactNode;
  triggerClassName?: string;
  /** -1 keeps the trigger out of the Tab order, for rows of a roving-focus list. */
  triggerTabIndex?: number;
  /** For callers that move focus to the trigger themselves. */
  triggerRef?: RefObject<HTMLButtonElement | null>;
  menuAriaLabel?: string;
  menuClassName?: string;
  className?: string;
  /** Which trigger edge the menu lines up with. */
  align?: 'start' | 'end';
  /** Lets a host close the open menu from outside, e.g. Android Back. Receives a dismiss that
   * closes and refocuses the trigger; returns its unregister. */
  registerDismissal?: (dismiss: () => void) => () => void;
}

const MENU_ITEM_ICON_SIZE = 18;
const FOCUSABLE_MENU_ITEM_SELECTOR = '[role="menuitem"]:not(:disabled), [role="menuitemradio"]:not(:disabled)';
const DEFAULT_TRIGGER_ICON_SIZE = 20;
/** Long menus scroll past this height (32rem at the default root size) even with room to spare. */
const OVERFLOW_MENU_MAXIMUM_HEIGHT_PIXELS = 512;

export function OverflowMenu({
  items,
  triggerAriaLabel,
  triggerTitle,
  triggerContent,
  triggerClassName,
  triggerTabIndex,
  triggerRef,
  menuAriaLabel,
  menuClassName,
  className,
  align = 'end',
  registerDismissal,
}: OverflowMenuProps) {
  const [open, setOpen] = useState(false);
  const menuId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const localTriggerRef = useRef<HTMLButtonElement>(null);
  const trigger = triggerRef ?? localTriggerRef;
  const popoverRef = useRef<HTMLDivElement>(null);
  // position: fixed at measured coordinates: flips above the trigger near the bottom and cannot be
  // clipped by a scrolling row list or card.
  const popoverPosition = useAnchoredPopoverPosition(open, trigger, popoverRef, {
    align, maximumHeightPixels: OVERFLOW_MENU_MAXIMUM_HEIGHT_PIXELS,
  });

  // Focus moves only when the menu opens. Kept apart from the listener effect below, whose deps
  // (an inline registerDismissal) can change on every render and must not pull focus back.
  useEffect(() => {
    if (!open) return;
    rootRef.current?.querySelector<HTMLButtonElement>(FOCUSABLE_MENU_ITEM_SELECTOR)?.focus({ preventScroll: true });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const root = rootRef.current;

    function closeOnOutsidePointer(event: PointerEvent) {
      if (event.target instanceof Node && !root?.contains(event.target)) setOpen(false);
    }

    function closeAndRefocusTrigger() {
      setOpen(false);
      trigger.current?.focus({ preventScroll: true });
    }

    // On document, not the menu: Escape must work even when focus sits on the trigger. A handler
    // that already consumed Escape (a dialog) wins.
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      closeAndRefocusTrigger();
    }

    const unregisterDismissal = registerDismissal?.(closeAndRefocusTrigger);
    document.addEventListener('pointerdown', closeOnOutsidePointer);
    document.addEventListener('keydown', closeOnEscape);
    return () => {
      unregisterDismissal?.();
      document.removeEventListener('pointerdown', closeOnOutsidePointer);
      document.removeEventListener('keydown', closeOnEscape);
    };
  }, [open, trigger, registerDismissal]);

  function selectItem(item: OverflowMenuItem | OverflowMenuRadioItem) {
    setOpen(false);
    trigger.current?.focus({ preventScroll: true });
    item.onSelect();
  }

  function moveFocusWithKeys(event: ReactKeyboardEvent<HTMLDivElement>) {
    const enabledItems = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>(FOCUSABLE_MENU_ITEM_SELECTOR));
    if (enabledItems.length === 0) return;
    const index = enabledItems.findIndex((item) => item === document.activeElement);
    let next: number;
    if (event.key === 'ArrowDown') next = index === -1 ? 0 : (index + 1) % enabledItems.length;
    else if (event.key === 'ArrowUp') next = index === -1 ? enabledItems.length - 1 : (index + enabledItems.length - 1) % enabledItems.length;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = enabledItems.length - 1;
    else return;
    event.preventDefault();
    enabledItems[next].focus();
  }

  function renderGroupMember(entry: OverflowMenuGroupMember) {
    if (entry.type === 'separator') return <div key={entry.key} className="overflow-menu-separator" role="separator" />;
    if (entry.type === 'radio') {
      return (
        <button
          key={entry.key}
          type="button"
          role="menuitemradio"
          aria-checked={entry.checked}
          tabIndex={-1}
          className={`overflow-menu-item overflow-menu-item--radio${entry.checked ? ' is-checked' : ''}`}
          onClick={() => selectItem(entry)}
          disabled={entry.disabled}
          title={entry.title}
        >
          {/* The check is decorative (aria-checked carries the state); the icon-sized slot keeps labels aligned. */}
          <span className="overflow-menu-item-check" aria-hidden="true" style={{ width: MENU_ITEM_ICON_SIZE }}>
            {entry.checked && <Icon name="check" size={MENU_ITEM_ICON_SIZE} />}
          </span>
          <span className="overflow-menu-item-label">{entry.label}</span>
        </button>
      );
    }
    return (
      <button
        key={entry.key}
        type="button"
        role="menuitem"
        tabIndex={-1}
        className={`overflow-menu-item${entry.danger ? ' is-danger' : ''}`}
        onClick={() => selectItem(entry)}
        disabled={entry.disabled}
        title={entry.title}
        aria-controls={entry.ariaControls}
        aria-expanded={entry.ariaExpanded}
      >
        {entry.icon && <Icon name={entry.icon} size={MENU_ITEM_ICON_SIZE} />}
        <span className="overflow-menu-item-label">{entry.label}</span>
        {entry.trailing}
      </button>
    );
  }

  return (
    <div className={['overflow-menu', className].filter(Boolean).join(' ')} ref={rootRef}>
      <button
        type="button"
        ref={trigger}
        className={triggerClassName}
        tabIndex={triggerTabIndex}
        onClick={() => setOpen((current) => !current)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={triggerAriaLabel}
        title={triggerTitle}
      >
        {triggerContent ?? <Icon name="more_vert" size={DEFAULT_TRIGGER_ICON_SIZE} />}
      </button>
      {open && (
        <div
          ref={popoverRef}
          style={popoverPosition}
          id={menuId}
          className={['overflow-menu-popover', 'overflow-menu-popover--anchored', menuClassName].filter(Boolean).join(' ')}
          role="menu"
          aria-label={menuAriaLabel}
          onKeyDown={moveFocusWithKeys}
          onBlur={(event) => {
            if (!rootRef.current?.contains(event.relatedTarget)) setOpen(false);
          }}
        >
          {items.map((entry) => entry.type === 'group'
            ? (
              <div key={entry.key} role="group" aria-labelledby={`${menuId}-${entry.key}`} className="overflow-menu-group">
                <div id={`${menuId}-${entry.key}`} className="overflow-menu-group-label">{entry.label}</div>
                {entry.items.map(renderGroupMember)}
              </div>
            )
            : renderGroupMember(entry))}
        </div>
      )}
    </div>
  );
}
