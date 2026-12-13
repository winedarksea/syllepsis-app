// Which plugins the Import page offers as sources. The backend's `can_import_here` already folds in
// enabled, the import-source kind and platform support (Android has no WASM host), so the page only
// reads that flag. Listing a plugin that cannot run would offer a choice that fails on pick.

import type { PluginDescriptor } from '../../types';

export function importablePluginsFrom(plugins: PluginDescriptor[]): PluginDescriptor[] {
  return plugins.filter((plugin) => plugin.can_import_here);
}
