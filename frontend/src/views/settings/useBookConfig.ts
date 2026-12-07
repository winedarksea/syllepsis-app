// The open book's config as Settings shows it, kept in step with `_config.yaml`: it carries the
// file revision every save sends back, swaps in the file's config when a save is refused as stale
// (rejected, not merged: the user re-applies), and refetches after an external edit.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { StaleConfigError } from '../../lib/configUpdateErrors';
import { useNotesChangedExternally } from '../../lib/useNotesChangedExternally';
import type { BookConfig } from '../../types';

export const STALE_CONFIG_SAVE_MESSAGE =
  'Not saved: _config.yaml was changed outside Syllepsis. Settings now show the file’s current values; re-apply your change and save again.';
export const EXTERNAL_CONFIG_RELOAD_NOTICE =
  'Settings reloaded: _config.yaml was changed outside Syllepsis.';

/** Sections a settings panel saves on its own. */
export type SavedConfigSection = 'llm' | 'privacy' | 'publish' | 'sync' | 'search' | 'embedding' | 'cleanup';

/** `next`, keeping `previous`'s object for every section whose content did not change, so a panel
 * whose section is untouched keeps its unsaved draft (drafts reset when their value changes). */
export function keepUnchangedSections(previous: BookConfig | null, next: BookConfig): BookConfig {
  if (!previous) return next;
  const merged: Record<string, unknown> = { ...next };
  for (const key of Object.keys(next) as (keyof BookConfig)[]) {
    if (JSON.stringify(previous[key]) === JSON.stringify(next[key])) merged[key] = previous[key];
  }
  return merged as unknown as BookConfig;
}

export function useBookConfig({ bookOpen, onNotice, onError }: {
  /** Changes identity when a different book opens; falsy when none is open. */
  bookOpen: unknown;
  onNotice: (message: string) => void;
  onError: (message: string) => void;
}) {
  const [config, setConfig] = useState<BookConfig | null>(null);

  useEffect(() => {
    if (!bookOpen) { setConfig(null); return; }
    api.getBookConfig().then(setConfig).catch((e) => onError(String(e)));
  }, [bookOpen, onError]);

  useNotesChangedExternally((change) => {
    if (!change.config_changed) return;
    api.getBookConfig()
      .then((next) => {
        setConfig((previous) => keepUnchangedSections(previous, next));
        onNotice(EXTERNAL_CONFIG_RELOAD_NOTICE);
      })
      .catch((e) => onError(String(e)));
  });

  /** Adopt a successful save: the saved section and the new revision; other sections (and the
   * drafts open on them) are left alone. */
  const adoptSavedSection = useCallback((section: SavedConfigSection, updated: BookConfig) => {
    setConfig((previous) => previous && {
      ...previous,
      [section]: updated[section],
      config_revision: updated.config_revision,
    });
  }, []);

  /** A config panel's save failed. A stale refusal swaps in the file's config and asks the user to
   * re-apply; anything else is reported as is. */
  const reportConfigSaveError = useCallback((error: unknown) => {
    if (error instanceof StaleConfigError) {
      setConfig((previous) => keepUnchangedSections(previous, error.current));
      onError(STALE_CONFIG_SAVE_MESSAGE);
      return;
    }
    onError(String(error));
  }, [onError]);

  return { config, adoptSavedSection, reportConfigSaveError };
}
