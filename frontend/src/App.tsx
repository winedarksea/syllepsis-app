import { useEffect, useState } from 'react';
import type { CSSProperties } from 'react';
import { ask } from '@tauri-apps/plugin-dialog';
import { checkForUpdateOnStartup, installUpdate } from './lib/updater';
import { useStore } from './lib/store';
import { resolveThemeVars, resolveThemeStyle } from './theme/themes';
import { BookPicker } from './BookPicker';
import { Workspace } from './Workspace';
import { DismissibleErrorBanner } from './workspaceBanners';
import { ConfirmDialogHost } from './components/ConfirmDialog';
import { ToastHost } from './components/ToastHost';
import { useThemeOnDocumentBody } from './lib/useThemeOnDocumentBody';
import { useCloudReconnectNoticeListener } from './lib/cloudReconnectNotice';
import './App.css';

export default function App() {
  const { book, theme, themePref, syncSystemTheme, themeId, customThemes } = useStore();
  const [updateError, setUpdateError] = useState<string | null>(null);

  // Here, not in the Workspace: a reconnect from the launch screen's cloud wizard must clear the
  // notice too. The Workspace shows it (CloudReconnectNoticeBanner).
  useCloudReconnectNoticeListener();

  // One-shot startup update check (desktop only; silently no-ops elsewhere). If an update is
  // available, offer it non-blockingly; installing downloads then relaunches into the new build.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const update = await checkForUpdateOnStartup();
      if (cancelled || !update) return;
      const accepted = await ask(
        `Syllepsis ${update.version} is available. Update now?`,
        { title: 'Update available', kind: 'info' },
      );
      if (accepted) await installUpdate(update);
    })().catch((error) => {
      // The user accepted (or was being asked about) an update; a silent failure would leave
      // them waiting for a relaunch that never comes.
      if (!cancelled) setUpdateError(`Update failed: ${String(error)}`);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  // When following the system theme, re-resolve live as the OS color scheme changes.
  useEffect(() => {
    if (themePref !== 'system') return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => syncSystemTheme();
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, [themePref, syncSystemTheme]);

  // Apply the active theme family's token map for the current mode as inline custom properties,
  // overriding the base light.css/dark.css. Built-in Nordic resolves to the same values it has in
  // CSS; other built-ins and imported custom themes override here.
  const themeVars = resolveThemeVars(themeId, theme, customThemes);
  const themeStyle = resolveThemeStyle(themeId, customThemes);
  useThemeOnDocumentBody(theme, themeVars);

  return (
    <div
      data-theme={theme}
      data-graph-edge={themeStyle.graphEdge}
      data-graph-node={themeStyle.graphNode}
      data-divider={themeStyle.divider}
      data-grid={themeStyle.grid}
      style={{ height: '100%', ...themeVars } as CSSProperties}
    >
      {updateError && <DismissibleErrorBanner message={updateError} onDismiss={() => setUpdateError(null)} />}
      {/* Keyed by path so swapping books (import-as-book) remounts every per-book component:
          load-issues banner, Sidebar sync provider, LLM job tray, PIN status. */}
      {book ? <Workspace key={book.path} /> : <BookPicker />}
      {/* Outside the keyed Workspace so confirmations and toasts work on the BookPicker too. */}
      <ConfirmDialogHost />
      <ToastHost />
    </div>
  );
}
