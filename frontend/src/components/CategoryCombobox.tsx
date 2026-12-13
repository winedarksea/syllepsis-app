// Category entry as an ARIA 1.2 combobox (list autocomplete). Typing filters existing categories;
// a new category is created only by choosing the explicit `Create "x"` option. Tab and blur never
// commit, so leaving the field half-typed cannot add a stray category to a note.

import { useEffect, useId, useMemo, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react';
import {
  buildCategoryComboboxOptions,
  findExactAvailableCategory,
  type CategoryComboboxOption,
} from './categoryComboboxOptions';
import { useBackLayer } from '../lib/backLayers';
import './OverflowMenu.css';
import './CategoryCombobox.css';

export interface CategoryComboboxProps {
  /** Existing category names to offer (callers pass the picker-visible list). */
  categories: readonly string[];
  /** Names already on the note: never offered, not even as Create. */
  excluded?: readonly string[];
  /** Called with the normalised name; `isNew` is true only for the Create option. */
  onChoose: (name: string, isNew: boolean) => void;
  placeholder?: string;
  ariaLabel: string;
  disabled?: boolean;
  className?: string;
}

const NO_ACTIVE_OPTION = -1;
/** keyCode some browsers report for keys that belong to an IME composition. */
const IME_COMPOSITION_KEY_CODE = 229;

function optionKey(option: CategoryComboboxOption): string {
  return `${option.kind}:${option.name}`;
}

function optionLabel(option: CategoryComboboxOption): string {
  return option.kind === 'create' ? `Create "${option.name}"` : option.name;
}

export function CategoryCombobox({
  categories,
  excluded,
  onChoose,
  placeholder,
  ariaLabel,
  disabled = false,
  className,
}: CategoryComboboxProps) {
  const [typedText, setTypedText] = useState('');
  const [open, setOpen] = useState(false);
  // Tracked by option key, not index: when `categories`/`excluded` change under an open popup the
  // highlight disappears instead of silently landing on a different name.
  const [activeOptionKey, setActiveOptionKey] = useState<string | null>(null);
  const listboxId = useId();

  const options = useMemo(
    () => buildCategoryComboboxOptions(typedText, categories, excluded),
    [typedText, categories, excluded],
  );
  const popupShown = open && !disabled && options.length > 0;
  const optionId = (index: number) => `${listboxId}-option-${index}`;
  const activeIndex = popupShown && activeOptionKey !== null
    ? options.findIndex((option) => optionKey(option) === activeOptionKey)
    : NO_ACTIVE_OPTION;
  const activeOptionShown = activeIndex !== NO_ACTIVE_OPTION;
  const activeOptionElementId = activeOptionShown ? optionId(activeIndex) : undefined;

  // Android Back closes the shown popup like Escape, before any enclosing dialog or panel.
  useBackLayer(popupShown, () => {
    setOpen(false);
    setActiveOptionKey(null);
  });

  // After render, so an option revealed by opening the popup (ArrowUp lands on the last) exists.
  useEffect(() => {
    if (activeOptionElementId) document.getElementById(activeOptionElementId)?.scrollIntoView?.({ block: 'nearest' });
  }, [activeOptionElementId]);

  function choose(option: CategoryComboboxOption) {
    setTypedText('');
    setOpen(false);
    setActiveOptionKey(null);
    onChoose(option.name, option.kind === 'create');
  }

  function moveActive(step: 1 | -1) {
    if (options.length === 0) return;
    // Opening with an arrow lands on the first (Down) or last (Up) option.
    const next = activeIndex === NO_ACTIVE_OPTION
      ? (step === 1 ? 0 : options.length - 1)
      : (activeIndex + step + options.length) % options.length;
    setOpen(true);
    setActiveOptionKey(optionKey(options[next]));
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
    // Enter/arrows/Escape mid-composition belong to the IME (confirming a candidate), not to us.
    if (event.nativeEvent.isComposing || event.keyCode === IME_COMPOSITION_KEY_CODE) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      moveActive(event.key === 'ArrowDown' ? 1 : -1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (activeOptionShown) {
        choose(options[activeIndex]);
        return;
      }
      const exactCategory = findExactAvailableCategory(typedText, categories, excluded);
      if (exactCategory !== undefined) choose({ kind: 'existing', name: exactCategory });
    } else if (event.key === 'Escape') {
      // Consumed here so an enclosing panel or dialog does not also close.
      if (popupShown) {
        event.preventDefault();
        event.stopPropagation();
        setOpen(false);
        setActiveOptionKey(null);
      } else if (typedText) {
        event.preventDefault();
        event.stopPropagation();
        setTypedText('');
      }
    }
  }

  return (
    <div className={['category-combobox', className].filter(Boolean).join(' ')}>
      <input
        type="text"
        className="category-combobox-input"
        role="combobox"
        aria-label={ariaLabel}
        aria-autocomplete="list"
        aria-expanded={popupShown}
        aria-controls={listboxId}
        aria-activedescendant={activeOptionElementId}
        autoComplete="off"
        spellCheck={false}
        value={typedText}
        placeholder={placeholder}
        disabled={disabled}
        onChange={(event) => {
          setTypedText(event.target.value);
          setOpen(true);
          setActiveOptionKey(null);
        }}
        onClick={() => setOpen(true)}
        onKeyDown={handleKeyDown}
        onBlur={() => {
          setOpen(false);
          setActiveOptionKey(null);
        }}
      />
      {/* Always rendered so aria-controls points at a real element; hidden while closed. */}
      <ul id={listboxId} role="listbox" aria-label={ariaLabel} className="overflow-menu-popover overflow-menu-popover--start category-combobox-listbox" hidden={!popupShown}>
        {popupShown && options.map((option, index) => (
          <li
            key={optionKey(option)}
            id={optionId(index)}
            role="option"
            aria-selected={index === activeIndex}
            className={[
              'overflow-menu-item category-combobox-option',
              option.kind === 'create' ? 'is-create' : '',
              index === activeIndex ? 'is-active' : '',
            ].filter(Boolean).join(' ')}
            // Keeps focus in the input so the click does not blur (and close) first. Both events:
            // Chromium still moves focus on mousedown when only pointerdown is prevented.
            onPointerDown={(event) => event.preventDefault()}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => choose(option)}
          >
            {optionLabel(option)}
          </li>
        ))}
      </ul>
    </div>
  );
}
