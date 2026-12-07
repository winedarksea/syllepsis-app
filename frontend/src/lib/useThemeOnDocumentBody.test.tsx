import { renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { useThemeOnDocumentBody } from './useThemeOnDocumentBody';

describe('useThemeOnDocumentBody', () => {
  it('themes <body> so dialogs portaled there resolve theme tokens, and cleans up', () => {
    const { rerender, unmount } = renderHook(
      ({ theme, vars }) => useThemeOnDocumentBody(theme, vars),
      { initialProps: { theme: 'light', vars: { '--color-surface': '#f3f0e8' } as Record<string, string> } },
    );
    expect(document.body.dataset.theme).toBe('light');
    expect(document.body.style.getPropertyValue('--color-surface')).toBe('#f3f0e8');

    rerender({ theme: 'dark', vars: { '--color-bg': '#111111' } });
    expect(document.body.dataset.theme).toBe('dark');
    expect(document.body.style.getPropertyValue('--color-surface')).toBe('');
    expect(document.body.style.getPropertyValue('--color-bg')).toBe('#111111');

    unmount();
    expect(document.body.dataset.theme).toBeUndefined();
    expect(document.body.style.getPropertyValue('--color-bg')).toBe('');
  });
});
