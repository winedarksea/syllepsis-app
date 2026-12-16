import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { TEXT_FILE_FORMATS_LABEL } from './text-import/ImportControls';
import { emptyImportDraft, stashImportDraft } from './text-import/importDraftStash';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import type { PluginDescriptor } from '../types';
import { stubTextImportApiDefaults } from './text-import/textImportTestFixtures';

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
  readImportRecoveryCopy: vi.fn(),
  readTextImportFile: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const PDF_PLUGIN_ID = 'pdf-import';
const BOOK_PATH = '/books/field-notes';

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
  it('offers only the plugins that can run here', async () => {
    await renderWithPlugins([
      importPlugin({}),
      importPlugin({ id: 'android-ocr', name: 'Android OCR', can_import_here: false }),
      importPlugin({ id: 'off-import', name: 'Off import', enabled: false, can_import_here: false }),
    ]);

    expect(screen.getByRole('option', { name: 'Paste or text file' })).toBeTruthy();
    expect(screen.getByRole('option', { name: 'PDF import (.pdf)' })).toBeTruthy();
    expect(screen.queryByRole('option', { name: /Android OCR/ })).toBeNull();
    expect(screen.queryByRole('option', { name: /Off import/ })).toBeNull();
  });

  it('offers no picker, only the text file formats, when no plugin can run here', async () => {
    await renderWithPlugins([importPlugin({ can_import_here: false })]);

    expect(screen.queryByRole('option', { name: 'Paste or text file' })).toBeNull();
    expect(screen.queryByRole('option', { name: /PDF import/ })).toBeNull();
    expect(screen.getByText(TEXT_FILE_FORMATS_LABEL)).toBeTruthy();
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

    expect(screen.getByText(TEXT_FILE_FORMATS_LABEL)).toBeTruthy();
    expect(screen.getByDisplayValue(pastedText)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Choose PDF import/ })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Choose file' }));
    await waitFor(() => expect(screen.getByDisplayValue('Text from the file')).toBeTruthy());
    expect(apiMocks.readTextImportFile).toHaveBeenCalledWith('/files/notes.txt');
  });
});
