import { useEffect, useMemo, useState } from 'react';
import { api } from '../../lib/api';
import type { PluginDescriptor } from '../../types';
import type { ImportDraft } from './importDraftStash';
import { TEXT_SOURCE } from './ImportControls';
import { importablePluginsFrom } from './importablePlugins';

interface UseImportPluginListOptions {
  source: string;
  updateDraft: (update: Partial<ImportDraft>) => void;
}

/** The import plug-ins that can run here, and the one the draft's source names, if any. */
export function useImportPluginList({ source, updateDraft }: UseImportPluginListOptions) {
  const [importPlugins, setImportPlugins] = useState<PluginDescriptor[]>([]);
  // Set once the list has resolved or failed: until then a plugin source may still be valid.
  const [pluginListSettled, setPluginListSettled] = useState(false);

  useEffect(() => {
    api
      .listPlugins()
      .then((plugins) => setImportPlugins(importablePluginsFrom(plugins)))
      .catch(console.error)
      .finally(() => setPluginListSettled(true));
  }, []);

  const activePlugin = useMemo(
    () => importPlugins.find((plugin) => plugin.id === source) ?? null,
    [importPlugins, source],
  );

  // A draft (restored from the stash, or saved before a plug-in was disabled) can name a source the
  // picker no longer offers. Its Choose button would then do nothing, so fall back to text. The
  // pasted text and the preview stay; the file name goes, since the text is no longer that file's.
  useEffect(() => {
    if (pluginListSettled && source !== TEXT_SOURCE && !activePlugin) {
      updateDraft({ source: TEXT_SOURCE, sourceFileName: null });
    }
  }, [activePlugin, pluginListSettled, source, updateDraft]);

  return { importPlugins, activePlugin };
}
