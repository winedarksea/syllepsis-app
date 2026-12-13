import { describe, expect, it } from 'vitest';
import { BUILTIN_THEMES, TOKEN_KEYS, normalizeImportedTheme, resolveThemeVars, type Theme } from './themes';

describe('theme tokens', () => {
  it('every built-in theme defines every token in both modes, including the divider', () => {
    expect(TOKEN_KEYS).toContain('--color-divider');
    for (const theme of BUILTIN_THEMES) {
      for (const mode of ['light', 'dark'] as const) {
        const missing = TOKEN_KEYS.filter((key) => !theme[mode][key]);
        expect({ theme: theme.id, mode, missing }).toEqual({ theme: theme.id, mode, missing: [] });
      }
    }
  });

  it('the divider is quieter than the control border in every built-in theme', () => {
    for (const theme of BUILTIN_THEMES) {
      for (const mode of ['light', 'dark'] as const) {
        expect(theme[mode]['--color-divider']).not.toBe(theme[mode]['--color-border']);
      }
    }
  });

  it('an imported theme without a divider draws its rules in its own border colour', () => {
    const { theme } = normalizeImportedTheme(JSON.stringify({
      name: 'Old export',
      light: { '--color-border': '#123456' },
      dark: { '--color-bg': '#000000' },
    }));
    expect(theme?.light['--color-divider']).toBe('#123456');
    // A mode that sets no border keeps the Nordic pair, which already match each other.
    expect(theme?.dark['--color-divider']).toBe(resolveThemeVars('nordic', 'dark', [])['--color-divider']);
  });

  it('a custom theme saved before the divider existed resolves its divider to its border', () => {
    const savedBeforeDivider: Theme = {
      id: 'saved-earlier',
      name: 'Saved earlier',
      light: { '--color-border': '#654321' },
      dark: { '--color-border': '#111111' },
    };
    expect(resolveThemeVars('saved-earlier', 'light', [savedBeforeDivider])['--color-divider']).toBe('#654321');
    expect(resolveThemeVars('saved-earlier', 'dark', [savedBeforeDivider])['--color-divider']).toBe('#111111');
  });

  it('an imported theme that sets its own divider keeps it', () => {
    const { theme } = normalizeImportedTheme(JSON.stringify({
      name: 'New export',
      light: { '--color-border': '#123456', '--color-divider': '#abcdef' },
    }));
    expect(theme?.light['--color-divider']).toBe('#abcdef');
  });
});
