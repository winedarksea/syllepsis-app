import { describe, expect, it } from 'vitest';
import type { PluginDescriptor } from '../../types';
import { importablePluginsFrom } from './importablePlugins';

const plugin = (overrides: Partial<PluginDescriptor>): PluginDescriptor => ({
  id: 'pdf-import', name: 'PDF import', version: '0.1.0', description: '', kind: 'import_source',
  languages: [], import_extensions: ['pdf'], source: 'builtin', enabled: true, can_import_here: true,
  ...overrides,
});

describe('importablePluginsFrom', () => {
  it('keeps only plugins the backend marks runnable here', () => {
    const plugins = [
      plugin({ id: 'pdf-import' }),
      plugin({ id: 'disabled-import', enabled: false, can_import_here: false }),
      plugin({ id: 'android-blocked', can_import_here: false }),
    ];

    expect(importablePluginsFrom(plugins).map((p) => p.id)).toEqual(['pdf-import']);
  });

  it('returns nothing when no plugin can run, so the Source choice collapses to text', () => {
    expect(importablePluginsFrom([plugin({ can_import_here: false })])).toEqual([]);
  });
});
