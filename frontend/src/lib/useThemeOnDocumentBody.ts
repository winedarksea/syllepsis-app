// Modal dialogs portal into document.body (useModalDialog makes the body's other children
// inert), which puts them outside App's [data-theme] wrapper: without this they get no theme
// tokens and draw with a transparent panel. Mirrors the theme mode and the active theme's token
// overrides onto <body> so anything portaled there is themed like the app.

import { useEffect } from 'react';

export function useThemeOnDocumentBody(theme: string, themeVars: Record<string, string>) {
  // Keyed by content: themeVars is rebuilt every render.
  const themeVarsKey = JSON.stringify(themeVars);
  useEffect(() => {
    const body = document.body;
    body.dataset.theme = theme;
    const tokens = JSON.parse(themeVarsKey) as Record<string, string>;
    for (const [name, value] of Object.entries(tokens)) body.style.setProperty(name, value);
    return () => {
      delete body.dataset.theme;
      for (const name of Object.keys(tokens)) body.style.removeProperty(name);
    };
  }, [theme, themeVarsKey]);
}
