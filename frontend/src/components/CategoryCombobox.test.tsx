import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CategoryCombobox } from './CategoryCombobox';
import { dispatchBackPress, hasBackLayers, resetBackLayersForTests } from '../lib/backLayers';

afterEach(() => {
  cleanup();
  resetBackLayersForTests();
});

const defaultCategories = ['Reading', 'spreadsheets', 'work', 'workshop'];

function renderCombobox(excluded: string[] = [], onWrapperKeyDown = vi.fn()) {
  const onChoose = vi.fn();
  const renderWith = (categories: string[], excludedNames: string[]) => (
    <div onKeyDown={onWrapperKeyDown}>
      <CategoryCombobox
        categories={categories}
        excluded={excludedNames}
        onChoose={onChoose}
        ariaLabel="Add category"
        placeholder="Add category"
      />
    </div>
  );
  const { rerender } = render(renderWith(defaultCategories, excluded));
  const input = screen.getByRole('combobox', { name: 'Add category' }) as HTMLInputElement;
  return {
    input,
    onChoose,
    onWrapperKeyDown,
    rerenderWith: (categories: string[], excludedNames: string[]) => rerender(renderWith(categories, excludedNames)),
  };
}

function type(input: HTMLInputElement, text: string) {
  fireEvent.change(input, { target: { value: text } });
}

function optionNames() {
  return screen.queryAllByRole('option').map((option) => option.textContent);
}

describe('CategoryCombobox', () => {
  it('exposes the ARIA 1.2 combobox wiring', () => {
    const { input } = renderCombobox();
    expect(input.getAttribute('aria-autocomplete')).toBe('list');
    expect(input.getAttribute('aria-expanded')).toBe('false');
    const listboxId = input.getAttribute('aria-controls');
    expect(listboxId).toBeTruthy();
    type(input, 'w');
    expect(input.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByRole('listbox').id).toBe(listboxId);
  });

  it('filters with prefix matches first, then substring matches', () => {
    const { input } = renderCombobox();
    type(input, 'read');
    expect(optionNames()).toEqual(['Reading', 'spreadsheets', 'Create "read"']);
  });

  it('offers Create only for text that names no existing category', () => {
    const { input } = renderCombobox();
    type(input, 'work');
    expect(optionNames()).toEqual(['work', 'workshop']);
    type(input, '#garden ');
    expect(optionNames()).toEqual(['Create "garden"']);
  });

  it('does not offer categories already on the note', () => {
    const { input } = renderCombobox(['work', 'private']);
    type(input, 'wor');
    expect(optionNames()).toEqual(['workshop', 'Create "wor"']);
    type(input, 'Work');
    expect(optionNames()).toEqual(['workshop']);
    // On the note but not in the picker list: still no Create.
    type(input, 'private');
    expect(optionNames()).toEqual([]);
  });

  it('treats a differently cased existing name as a match, not as Create', () => {
    const { input, onChoose } = renderCombobox();
    type(input, 'WORK');
    expect(optionNames()).toEqual(['work', 'workshop']);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChoose).toHaveBeenCalledExactlyOnceWith('work', false);
  });

  it('drops the highlight when the categories change instead of moving it to another name', () => {
    const { input, rerenderWith } = renderCombobox();
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(screen.getByRole('option', { name: 'work' }).getAttribute('aria-selected')).toBe('true');
    rerenderWith(defaultCategories, ['work']);
    expect(input.hasAttribute('aria-activedescendant')).toBe(false);
    expect(screen.getByRole('option', { name: 'workshop' }).getAttribute('aria-selected')).toBe('false');
  });

  it('ignores keys that belong to an IME composition', () => {
    const { input, onChoose } = renderCombobox();
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'ArrowDown', isComposing: true });
    expect(input.hasAttribute('aria-activedescendant')).toBe(false);
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    fireEvent.keyDown(input, { key: 'Enter', isComposing: true });
    fireEvent.keyDown(input, { key: 'Enter', keyCode: 229 });
    fireEvent.keyDown(input, { key: 'Escape', isComposing: true });
    expect(onChoose).not.toHaveBeenCalled();
    expect(input.getAttribute('aria-expanded')).toBe('true');
    expect(input.value).toBe('work');
  });

  it('scrolls the active option into view after opening with ArrowUp', () => {
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    try {
      const { input } = renderCombobox();
      type(input, 'work');
      fireEvent.keyDown(input, { key: 'Escape' });
      fireEvent.keyDown(input, { key: 'ArrowUp' });
      expect(scrollIntoView).toHaveBeenCalledTimes(1);
      expect(scrollIntoView.mock.contexts[0]).toBe(screen.getByRole('option', { name: 'workshop' }));
    } finally {
      delete (Element.prototype as Partial<Element>).scrollIntoView;
    }
  });

  it('moves aria-activedescendant with the arrow keys and wraps', () => {
    const { input } = renderCombobox();
    type(input, 'work');
    expect(input.hasAttribute('aria-activedescendant')).toBe(false);
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    const [first, second] = screen.getAllByRole('option');
    expect(input.getAttribute('aria-activedescendant')).toBe(first.id);
    expect(first.getAttribute('aria-selected')).toBe('true');
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(input.getAttribute('aria-activedescendant')).toBe(second.id);
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(input.getAttribute('aria-activedescendant')).toBe(first.id);
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    expect(input.getAttribute('aria-activedescendant')).toBe(second.id);
  });

  it('Enter on the Create option creates, then clears the input', () => {
    const { input, onChoose } = renderCombobox();
    type(input, ' #garden');
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChoose).toHaveBeenCalledExactlyOnceWith('garden', true);
    expect(input.value).toBe('');
    expect(input.getAttribute('aria-expanded')).toBe('false');
  });

  it('Enter with nothing active chooses an exact match but never creates implicitly', () => {
    const { input, onChoose } = renderCombobox();
    type(input, 'garden');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChoose).not.toHaveBeenCalled();
    expect(input.value).toBe('garden');
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChoose).toHaveBeenCalledExactlyOnceWith('work', false);
  });

  it('blur and Tab never choose', () => {
    const { input, onChoose } = renderCombobox();
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    fireEvent.keyDown(input, { key: 'Tab' });
    fireEvent.blur(input);
    expect(onChoose).not.toHaveBeenCalled();
    expect(input.getAttribute('aria-expanded')).toBe('false');
    expect(input.value).toBe('work');
  });

  it('Escape closes the popup, and a second Escape clears the text, without reaching the wrapper', () => {
    const { input, onWrapperKeyDown } = renderCombobox();
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input.getAttribute('aria-expanded')).toBe('false');
    expect(input.value).toBe('work');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input.value).toBe('');
    expect(onWrapperKeyDown).not.toHaveBeenCalled();
    // Nothing left to close or clear: Escape is the host's again.
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(onWrapperKeyDown).toHaveBeenCalledTimes(1);
  });

  it('Android Back closes the shown popup like Escape and keeps the typed text', () => {
    const { input } = renderCombobox();
    expect(hasBackLayers()).toBe(false);
    type(input, 'work');
    expect(input.getAttribute('aria-expanded')).toBe('true');
    expect(hasBackLayers()).toBe(true);
    act(() => { dispatchBackPress(); });
    expect(input.getAttribute('aria-expanded')).toBe('false');
    expect(input.value).toBe('work');
    // Closed: the next Back belongs to whatever is beneath (or leaves the app).
    expect(hasBackLayers()).toBe(false);
  });

  it('clicking an option chooses it without blurring the input first', () => {
    const { input, onChoose } = renderCombobox();
    input.focus();
    type(input, 'shop');
    const option = screen.getByRole('option', { name: 'workshop' });
    expect(fireEvent.pointerDown(option)).toBe(false);
    expect(fireEvent.mouseDown(option)).toBe(false);
    fireEvent.click(option);
    expect(onChoose).toHaveBeenCalledExactlyOnceWith('workshop', false);
    expect(input.value).toBe('');
  });
});
