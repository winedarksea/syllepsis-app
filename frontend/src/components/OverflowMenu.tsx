// "More actions" button plus its menu, following the WAI-ARIA menu-button pattern: opening focuses
// the first enabled item, arrows / Home / End move between items, Escape closes and returns focus
// to the trigger, and a click or focus move outside closes it. Used by the editor header and by
// page headers that collapse their actions on narrow screens.

import { useEffect, useId, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode, type RefObject } from 'react';
import { Icon } from './Icon';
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

export type OverflowMenuEntry = OverflowMenuItem | OverflowMenuSeparator;

export interface OverflowMenuProps {
  items: OverflowMenuEntry[];
  /** Accessible name of the trigger button. */
  triggerAriaLabel: string;
  triggerTitle?: string;
  /** Trigger contents; defaults to a "more" icon. */
  triggerContent?: ReactNode;
  triggerClassName?: string;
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
const DEFAULT_TRIGGER_ICON_SIZE = 20;

export function OverflowMenu({
  items,
  triggerAriaLabel,
  triggerTitle,
  triggerContent,
  triggerClassName,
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

  useEffect(() => {
    if (!open) return;
    const root = rootRef.current;
    root?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)')?.focus({ preventScroll: true });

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

  function selectItem(item: OverflowMenuItem) {
    setOpen(false);
    trigger.current?.focus({ preventScroll: true });
    item.onSelect();
  }

  function moveFocusWithKeys(event: ReactKeyboardEvent<HTMLDivElement>) {
    const enabledItems = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)'));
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

  return (
    <div className={['overflow-menu', className].filter(Boolean).join(' ')} ref={rootRef}>
      <button
        type="button"
        ref={trigger}
        className={triggerClassName}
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
          id={menuId}
          className={['overflow-menu-popover', `overflow-menu-popover--${align}`, menuClassName].filter(Boolean).join(' ')}
          role="menu"
          aria-label={menuAriaLabel}
          onKeyDown={moveFocusWithKeys}
          onBlur={(event) => {
            if (!rootRef.current?.contains(event.relatedTarget)) setOpen(false);
          }}
        >
          {items.map((entry) => entry.type === 'separator'
            ? <div key={entry.key} className="overflow-menu-separator" role="separator" />
            : (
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
            ))}
        </div>
      )}
    </div>
  );
}
