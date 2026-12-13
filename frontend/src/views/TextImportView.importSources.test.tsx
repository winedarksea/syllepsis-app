import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { TEXT_ONLY_SOURCE_LABEL } from './text-import/ImportControls';
import { emptyImportDraft, stashImportDraft } from './text-import/importDraftStash';
import { useStore } from '../lib/store';
import type { PluginDescriptor } from '../types';
import { stubInMemoryLocalStorage, stubTextImportApiDefaults } from './text-import/textImportTestFixtures';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
  listPlugins: vi.fn(),
  llmRouteStatuses: vi.fn(),
  previewTextImport: vi.fn(),
  commitTextImport: vi.fn(),
  suggestTextImportCategories: vi.fn(),
  chunkTextImportForLlm: vi.fn(),
  enqueueImportLlmChunk: vi.fn(),
  getImportLlmJob: vi.fn(),
  clearImportLlmJobs: vi.fn(),
  cancelImportLlmJob: vi.fn(),
  allCategories: vi.fn(),
  unsortedNotes: vi.fn(),
  checkTextImportDuplicates: vi.fn(),
  cancelTextImportDuplicateChecks: vi.fn(),
  importBatches: vi.fn(),
  readTextImportFile: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const PDF_PLUGIN_ID = 'pdf-import';
const BOOK_PATH = '/books/field-notes';
const PLUGIN_INTRO_FRAGMENT = 'or an import plugin, preview the split';
const TEXT_ONLY_INTRO_FRAGMENT = 'Bring in text from a paste or a .txt or .md file';

const importPlugin = (overrides: Partial<PluginDescriptor>): PluginDescriptor => ({
  id: PDF_PLUGIN_ID, name: 'PDF import', version: '0.1.0', description: '', kind: 'import_source',
  languages: [], import_extensions: ['pdf'], source: 'builtin', enabled: true, can_import_here: true,
  ...overrides,
});

/** Renders the view and lets the plugin list settle, so its effect has applied. */
async function renderWithPlugins(plugins: PluginDescriptor[]) {
  apiMocks.listPlugins.mockResolvedValue(plugins);
  render(<TextImportView />);
  await act(async () => {});
}

beforeEach(() => {
  stubInMemoryLocalStorage(vi.stubGlobal);
  useStore.setState({ categories: [], openEditor: vi.fn() });
  stubTextImportApiDefaults(apiMocks);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  useStore.setState({ book: null });
});

describe('TextImportView source choices', () => {
  it('offers only the plugins that can run here, and the intro mentions plug-ins', async () => {
    await renderWithPlugins([
      importPlugin({}),
      importPlugin({ id: 'android-ocr', name: 'Android OCR', can_import_here: false }),
      importPlugin({ id: 'off-import', name: 'Off import', enabled: false, can_import_here: false }),
    ]);

    expect(screen.getByRole('option', { name: 'Paste or text file' })).toBeTruthy();
    expect(screen.getByRole('option', { name: 'PDF import (.pdf)' })).toBeTruthy();
    expect(screen.queryByRole('option', { name: /Android OCR/ })).toBeNull();
    expect(screen.queryByRole('option', { name: /Off import/ })).toBeNull();
    expect(screen.getByText(new RegExp(PLUGIN_INTRO_FRAGMENT))).toBeTruthy();
  });

  it('replaces the picker with a text-only label when no plugin can run here', async () => {
    await renderWithPlugins([importPlugin({ can_import_here: false })]);

    expect(screen.queryByRole('option', { name: 'Paste or text file' })).toBeNull();
    expect(screen.queryByRole('option', { name: /PDF import/ })).toBeNull();
    expect(screen.getByText(TEXT_ONLY_SOURCE_LABEL)).toBeTruthy();
    expect(screen.getByText(new RegExp(TEXT_ONLY_INTRO_FRAGMENT))).toBeTruthy();
    expect(screen.queryByText(new RegExp(PLUGIN_INTRO_FRAGMENT))).toBeNull();
  });

  it('keeps a stashed plugin source that is still runnable here', async () => {
    useStore.setState({ book: { name: 'Field Notes', path: BOOK_PATH, book_id: 'field-notes', open_warning: null } });
    stashImportDraft(BOOK_PATH, { draft: { ...emptyImportDraft(), source: PDF_PLUGIN_ID }, pendingCommitOutcome: null });
    await renderWithPlugins([importPlugin({})]);

    expect(screen.getByRole('button', { name: 'Choose PDF import' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Choose file' })).toBeNull();
  });

  it('falls back to the text source when a stashed plugin source is no longer runnable', async () => {
    const pastedText = 'Pasted before the plug-in was disabled';
    useStore.setState({ book: { name: 'Field Notes', path: BOOK_PATH, book_id: 'field-notes', open_warning: null } });
    stashImportDraft(BOOK_PATH, {
      draft: { ...emptyImportDraft(), source: PDF_PLUGIN_ID, sourceText: pastedText },
      pendingCommitOutcome: null,
    });
    vi.mocked(openDialog).mockResolvedValue('/files/notes.txt');
    apiMocks.readTextImportFile.mockResolvedValue('Text from the file');

    await renderWithPlugins([importPlugin({ enabled: false, can_import_here: false })]);

    expect(screen.getByText(TEXT_ONLY_SOURCE_LABEL)).toBeTruthy();
    expect(screen.getByDisplayValue(pastedText)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Choose PDF import/ })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Choose file' }));
    await waitFor(() => expect(screen.getByDisplayValue('Text from the file')).toBeTruthy());
    expect(apiMocks.readTextImportFile).toHaveBeenCalledWith('/files/notes.txt');
  });
});
