// Category entry as an ARIA 1.2 combobox (list autocomplete). Typing filters existing categories;
// a new category is created only by choosing the explicit `Create "x"` option. Tab and blur never
// commit, so leaving the field half-typed cannot add a stray category to a note.

import { useId, useMemo, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react';
import {
  buildCategoryComboboxOptions,
  findExactAvailableCategory,
  type CategoryComboboxOption,
} from './categoryComboboxOptions';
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
  const [activeIndex, setActiveIndex] = useState(NO_ACTIVE_OPTION);
  const listboxId = useId();

  const options = useMemo(
    () => buildCategoryComboboxOptions(typedText, categories, excluded),
    [typedText, categories, excluded],
  );
  const popupShown = open && !disabled && options.length > 0;
  const optionId = (index: number) => `${listboxId}-option-${index}`;
  const activeOptionShown = popupShown && activeIndex >= 0 && activeIndex < options.length;

  function choose(option: CategoryComboboxOption) {
    setTypedText('');
    setOpen(false);
    setActiveIndex(NO_ACTIVE_OPTION);
    onChoose(option.name, option.kind === 'create');
  }

  function moveActive(step: 1 | -1) {
    if (options.length === 0) return;
    // Opening with an arrow lands on the first (Down) or last (Up) option.
    const startingIndex = popupShown ? activeIndex : NO_ACTIVE_OPTION;
    const next = startingIndex === NO_ACTIVE_OPTION
      ? (step === 1 ? 0 : options.length - 1)
      : (startingIndex + step + options.length) % options.length;
    setOpen(true);
    setActiveIndex(next);
    document.getElementById(optionId(next))?.scrollIntoView?.({ block: 'nearest' });
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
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
        setActiveIndex(NO_ACTIVE_OPTION);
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
        aria-activedescendant={activeOptionShown ? optionId(activeIndex) : undefined}
        autoComplete="off"
        spellCheck={false}
        value={typedText}
        placeholder={placeholder}
        disabled={disabled}
        onChange={(event) => {
          setTypedText(event.target.value);
          setOpen(true);
          setActiveIndex(NO_ACTIVE_OPTION);
        }}
        onClick={() => setOpen(true)}
        onKeyDown={handleKeyDown}
        onBlur={() => {
          setOpen(false);
          setActiveIndex(NO_ACTIVE_OPTION);
        }}
      />
      {/* Always rendered so aria-controls points at a real element; hidden while closed. */}
      <ul id={listboxId} role="listbox" aria-label={ariaLabel} className="category-combobox-listbox" hidden={!popupShown}>
        {popupShown && options.map((option, index) => (
          <li
            key={`${option.kind}:${option.name}`}
            id={optionId(index)}
            role="option"
            aria-selected={index === activeIndex}
            className={[
              'category-combobox-option',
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
