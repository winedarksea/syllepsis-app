import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CategoryCombobox } from './CategoryCombobox';

afterEach(cleanup);

function renderCombobox(excluded: string[] = []) {
  const onChoose = vi.fn();
  render(
    <CategoryCombobox
      categories={['Reading', 'spreadsheets', 'work', 'workshop']}
      excluded={excluded}
      onChoose={onChoose}
      ariaLabel="Add category"
      placeholder="Add category"
    />,
  );
  const input = screen.getByRole('combobox', { name: 'Add category' }) as HTMLInputElement;
  return { input, onChoose };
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
    const { input } = renderCombobox(['work']);
    type(input, 'wor');
    expect(optionNames()).toEqual(['workshop', 'Create "wor"']);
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

  it('Escape closes the popup, and a second Escape clears the text', () => {
    const { input } = renderCombobox();
    type(input, 'work');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input.getAttribute('aria-expanded')).toBe('false');
    expect(input.value).toBe('work');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input.value).toBe('');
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
