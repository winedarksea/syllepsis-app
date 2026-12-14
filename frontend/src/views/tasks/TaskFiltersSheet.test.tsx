import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TaskFiltersSheet } from './TaskFiltersSheet';
import { changedTaskFilterGroupCount, DEFAULT_TASK_PREFERENCES } from './taskPreferences';

afterEach(cleanup);

const categoryBox = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;
const openCategories = () => fireEvent.click(screen.getByRole('button', { name: /^Categories/ }));

describe('TaskFiltersSheet categories', () => {
  it('keeps the last checked category on, so the selection can never snap back to "all"', () => {
    const onChange = vi.fn();
    render(
      <TaskFiltersSheet
        id="task-filters"
        onClose={vi.fn()}
        preferences={{ ...DEFAULT_TASK_PREFERENCES, selectedCategories: ['home'] }}
        categories={['home', 'work']}
        effectiveSelectedCategories={['home']}
        onChange={onChange}
      />,
    );
    openCategories();
    expect(categoryBox('home').checked).toBe(true);
    expect(categoryBox('home').disabled).toBe(true);
    expect(categoryBox('work').disabled).toBe(false);
  });

  it('narrows "all" to the others when one box is cleared', () => {
    const onChange = vi.fn();
    render(
      <TaskFiltersSheet
        id="task-filters"
        onClose={vi.fn()}
        preferences={DEFAULT_TASK_PREFERENCES}
        categories={['home', 'work']}
        effectiveSelectedCategories={[]}
        onChange={onChange}
      />,
    );
    openCategories();
    expect(categoryBox('home').disabled).toBe(false);
    fireEvent.click(categoryBox('work'));
    expect(onChange).toHaveBeenCalledWith({ selectedCategories: ['home'] });
  });

  it('disables the only category when it is the only one offered', () => {
    render(
      <TaskFiltersSheet
        id="task-filters"
        onClose={vi.fn()}
        preferences={DEFAULT_TASK_PREFERENCES}
        categories={['home']}
        effectiveSelectedCategories={[]}
        onChange={vi.fn()}
      />,
    );
    openCategories();
    expect(categoryBox('home').disabled).toBe(true);
  });
});

describe('TaskFiltersSheet groups and reset', () => {
  it('counts changed groups and restores every default with Reset all', () => {
    const onChange = vi.fn();
    const preferences = {
      ...DEFAULT_TASK_PREFERENCES, scope: 'all_notes' as const, selectedPriorities: ['core' as const],
    };
    expect(changedTaskFilterGroupCount(preferences, ['home'])).toBe(3);
    expect(changedTaskFilterGroupCount(DEFAULT_TASK_PREFERENCES, [])).toBe(0);
    render(
      <TaskFiltersSheet
        id="task-filters"
        onClose={vi.fn()}
        preferences={preferences}
        categories={['home', 'work']}
        effectiveSelectedCategories={['home']}
        onChange={onChange}
      />,
    );
    // Each row shows its current choice before it is opened.
    expect(screen.getByRole('button', { name: 'Categories: home' }).getAttribute('aria-expanded')).toBe('false');
    expect(screen.getByRole('button', { name: 'Importance: Core' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Reset all' }));
    expect(onChange).toHaveBeenCalledWith({
      scope: DEFAULT_TASK_PREFERENCES.scope,
      selectedCategories: [],
      selectedPriorities: DEFAULT_TASK_PREFERENCES.selectedPriorities,
    });
  });

  it('offers no reset while every group is at its default', () => {
    render(
      <TaskFiltersSheet
        id="task-filters"
        onClose={vi.fn()}
        preferences={DEFAULT_TASK_PREFERENCES}
        categories={['home']}
        effectiveSelectedCategories={[]}
        onChange={vi.fn()}
      />,
    );
    expect((screen.getByRole('button', { name: 'Reset all' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
