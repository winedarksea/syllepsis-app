// The open book's config as Settings shows it, kept in step with `_config.yaml`: it carries the
// file revision every save sends back, runs panel saves one at a time, swaps in the file's config
// when a save is refused as stale (rejected, not merged: the user re-applies, shown what they had
// typed), and refetches after an external edit.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { StaleConfigError } from '../../lib/configUpdateErrors';
import { describeUnsavedConfigValues, unsavedConfigValues } from '../../lib/unsavedConfigValues';
import { useNotesChangedExternally } from '../../lib/useNotesChangedExternally';
import type { BookConfig } from '../../types';

export const STALE_CONFIG_SAVE_MESSAGE =
  'Not saved: _config.yaml was changed outside Syllepsis. Settings now show the file’s current values; re-apply your change and save again.';
export const EXTERNAL_CONFIG_RELOAD_NOTICE =
  'Settings reloaded: _config.yaml was changed outside Syllepsis.';
export const BOOK_CHANGED_DURING_SAVE_MESSAGE =
  'Not applied: a different book was opened while these settings were being saved.';

/** Sections a settings panel saves on its own. */
export type SavedConfigSection = 'llm' | 'privacy' | 'publish' | 'sync' | 'search' | 'embedding' | 'cleanup';

/** Queue one section save. `send` performs the update with the revision to check against; the
 * queue adopts the result, so the caller only reports success. */
export type SaveConfigSection = <Section extends SavedConfigSection>(
  section: Section,
  draft: BookConfig[Section],
  send: (expectedConfigRevision: string) => Promise<BookConfig>,
) => Promise<BookConfig>;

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
  const [config, setConfigState] = useState<BookConfig | null>(null);
  // Mirrors `config` synchronously, so a queued save reads the revision left by the save before it.
  const configRef = useRef<BookConfig | null>(null);
  // Bumped per opened book: a fetch or save begun for an earlier book is not applied.
  const bookGenerationRef = useRef(0);
  // Only the newest fetch may land; an older one answering late would roll the config back.
  const latestFetchRef = useRef(0);
  // Revisions the app's own saves replaced since the config was last taken from the file. A save
  // whose form was loaded at one of them was overtaken only by the app, never by an outside edit.
  const revisionsReplacedByOwnSavesRef = useRef(new Set<string>());
  const saveQueueRef = useRef<Promise<unknown>>(Promise.resolve());
  const callbacksRef = useRef({ onNotice, onError });
  callbacksRef.current = { onNotice, onError };

  const replaceConfig = useCallback((next: BookConfig | null, takenFromFile: boolean) => {
    configRef.current = next;
    if (takenFromFile) revisionsReplacedByOwnSavesRef.current.clear();
    setConfigState(next);
  }, []);

  const fetchConfig = useCallback((adopt: (next: BookConfig) => void) => {
    const generation = bookGenerationRef.current;
    const fetchNumber = ++latestFetchRef.current;
    const isCurrent = () => generation === bookGenerationRef.current && fetchNumber === latestFetchRef.current;
    api.getBookConfig()
      .then((next) => { if (isCurrent()) adopt(next); })
      .catch((e) => { if (isCurrent()) callbacksRef.current.onError(String(e)); });
  }, []);

  useEffect(() => {
    bookGenerationRef.current += 1;
    replaceConfig(null, true);
    if (!bookOpen) return;
    fetchConfig((loaded) => replaceConfig(loaded, true));
  }, [bookOpen, fetchConfig, replaceConfig]);

  useNotesChangedExternally((change) => {
    if (!change.config_changed) return;
    fetchConfig((next) => {
      replaceConfig(keepUnchangedSections(configRef.current, next), true);
      // An unparseable file is shown by its own banner (`config_file_error`), not as a reload.
      if (!next.config_file_error) callbacksRef.current.onNotice(EXTERNAL_CONFIG_RELOAD_NOTICE);
    });
  });

  const saveConfigSection = useCallback<SaveConfigSection>((section, draft, send) => {
    const generation = bookGenerationRef.current;
    const formRevision = configRef.current?.config_revision;
    const save = saveQueueRef.current.then(async () => {
      const loaded = configRef.current;
      if (generation !== bookGenerationRef.current || !loaded || formRevision === undefined) {
        throw new Error(BOOK_CHANGED_DURING_SAVE_MESSAGE);
      }
      const expectedRevision = revisionsReplacedByOwnSavesRef.current.has(formRevision)
        ? loaded.config_revision
        : formRevision;
      try {
        const updated = await send(expectedRevision);
        if (generation !== bookGenerationRef.current || !configRef.current) {
          throw new Error(BOOK_CHANGED_DURING_SAVE_MESSAGE);
        }
        revisionsReplacedByOwnSavesRef.current.add(expectedRevision);
        // Only the saved section and the revision: other sections keep their open drafts.
        replaceConfig({
          ...configRef.current,
          [section]: updated[section],
          config_revision: updated.config_revision,
          config_file_error: updated.config_file_error,
        }, false);
        return updated;
      } catch (error) {
        if (!(error instanceof StaleConfigError) || generation !== bookGenerationRef.current) throw error;
        replaceConfig(keepUnchangedSections(configRef.current, error.current), true);
        throw new StaleConfigError(
          error.current,
          unsavedConfigValues(section, draft, loaded[section], error.current[section]),
        );
      }
    });
    saveQueueRef.current = save.catch(() => undefined);
    return save;
  }, [replaceConfig]);

  /** A config panel's save failed. A stale refusal (the queue already swapped in the file's
   * config) asks the user to re-apply and shows what they had typed; anything else as is. */
  const reportConfigSaveError = useCallback((error: unknown) => {
    if (error instanceof StaleConfigError) {
      const unsaved = describeUnsavedConfigValues(error.unsavedValues);
      callbacksRef.current.onError(unsaved ? `${STALE_CONFIG_SAVE_MESSAGE} ${unsaved}` : STALE_CONFIG_SAVE_MESSAGE);
      return;
    }
    callbacksRef.current.onError(error instanceof Error ? error.message : String(error));
  }, []);

  return { config, saveConfigSection, reportConfigSaveError };
}
