import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TaskFilterBar } from './TaskFilterBar';
import { DEFAULT_TASK_PREFERENCES } from './taskPreferences';

afterEach(cleanup);

const categoryBox = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;

describe('TaskFilterBar categories', () => {
  it('keeps the last checked category on, so the selection can never snap back to "all"', () => {
    const onChange = vi.fn();
    render(
      <TaskFilterBar
        preferences={{ ...DEFAULT_TASK_PREFERENCES, selectedCategories: ['home'] }}
        categories={['home', 'work']}
        effectiveSelectedCategories={['home']}
        onChange={onChange}
      />,
    );
    expect(categoryBox('home').checked).toBe(true);
    expect(categoryBox('home').disabled).toBe(true);
    expect(categoryBox('work').disabled).toBe(false);
  });

  it('narrows "all" to the others when one box is cleared', () => {
    const onChange = vi.fn();
    render(
      <TaskFilterBar
        preferences={DEFAULT_TASK_PREFERENCES}
        categories={['home', 'work']}
        effectiveSelectedCategories={[]}
        onChange={onChange}
      />,
    );
    expect(categoryBox('home').disabled).toBe(false);
    fireEvent.click(categoryBox('work'));
    expect(onChange).toHaveBeenCalledWith({ selectedCategories: ['home'] });
  });

  it('disables the only category when it is the only one offered', () => {
    render(
      <TaskFilterBar
        preferences={DEFAULT_TASK_PREFERENCES}
        categories={['home']}
        effectiveSelectedCategories={[]}
        onChange={vi.fn()}
      />,
    );
    expect(categoryBox('home').disabled).toBe(true);
  });
});
