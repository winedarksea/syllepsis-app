import { useState } from 'react';
import { act, cleanup, configure, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BookConfig, NotesChangedExternally } from '../types';

const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());
const mocks = vi.hoisted(() => ({
  getBookConfig: vi.fn(),
  updateCleanupConfig: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), message: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));
vi.mock('../lib/api', () => ({ api: mocks }));

// The first test pays SettingsView's cold render; under a loaded full-suite run its promise-driven
// updates have exceeded the 1 s default waitFor window (observed flake), so allow more time here.
configure({ asyncUtilTimeout: 4000 });

import { StaleConfigError, UnparseableConfigError, toConfigUpdateError } from '../lib/configUpdateErrors';
import { useStore } from '../lib/store';
import { NOTES_CHANGED_EXTERNALLY_EVENT } from '../lib/useNotesChangedExternally';
import { CleanupPanel } from './SettingsView';
import { EXTERNAL_CONFIG_RELOAD_NOTICE, STALE_CONFIG_SAVE_MESSAGE, useBookConfig } from './settings/useBookConfig';

const BOOK = { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null };

function bookConfig(revision: string, deletionDelayDays: number, bookId = 'book-1'): BookConfig {
  return {
    config_revision: revision,
    book_id: bookId,
    config_file_error: null,
    cleanup: { default_vanish_days: 180, deletion_delay_days: deletionDelayDays, todo_archive_days: 14 },
    search: { result_limit: 20 },
  } as unknown as BookConfig;
}

/** Settings' wiring for one panel: the hook owns the config, the panel saves through it. */
function CleanupSettingsHarness({ onRender }: { onRender: (config: BookConfig | null) => void }) {
  const [message, setMessage] = useState('');
  const { config, saveConfigSection, reportConfigSaveError } = useBookConfig({
    bookOpen: BOOK,
    onNotice: setMessage,
    onError: setMessage,
  });
  onRender(config);
  if (!config) return null;
  return (
    <>
      <p data-testid="message">{message}</p>
      <CleanupPanel
        value={config.cleanup}
        saveConfig={saveConfigSection}
        onSaved={() => {}}
        onError={reportConfigSaveError}
      />
    </>
  );
}

function expectedFor(revision: string, bookId = 'book-1') {
  return { expectedBookId: bookId, expectedConfigRevision: revision };
}

function deliverExternalConfigChange() {
  const change: NotesChangedExternally = {
    book_root: BOOK.path, note_ids: [], book_wide: true, config_changed: true,
  };
  act(() => listeners.get(NOTES_CHANGED_EXTERNALLY_EVENT)?.({ payload: change }));
}

function deletionDelayInput(): HTMLInputElement {
  return screen.getAllByRole('spinbutton')[1] as HTMLInputElement;
}

describe('useBookConfig', () => {
  beforeEach(() => {
    useStore.setState({ book: BOOK });
  });
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    listeners.clear();
    useStore.setState({ book: null });
  });

  it('turns a stale-config refusal into the file config plus a re-apply message showing the typed value', async () => {
    const loaded = bookConfig('rev-1', 30);
    const onDisk = bookConfig('rev-2', 45);
    mocks.getBookConfig.mockResolvedValue(loaded);
    mocks.updateCleanupConfig.mockRejectedValue(new StaleConfigError(onDisk));
    let rendered: BookConfig | null = null;
    render(<CleanupSettingsHarness onRender={(config) => { rendered = config; }} />);
    await waitFor(() => expect(deletionDelayInput().value).toBe('30'));

    fireEvent.change(deletionDelayInput(), { target: { value: '7' } });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    // The draft resets to the file's value, so the notice keeps what the user had typed.
    await waitFor(() => expect(screen.getByTestId('message').textContent).toBe(
      `${STALE_CONFIG_SAVE_MESSAGE} Your unsaved value: cleanup.deletion_delay_days = 7 (the file now says 45).`,
    ));
    expect(mocks.updateCleanupConfig).toHaveBeenCalledWith(expect.objectContaining({ deletion_delay_days: 7 }), expectedFor('rev-1'));
    // The draft shows the external value and the next save carries the file's revision.
    await waitFor(() => expect(deletionDelayInput().value).toBe('45'));
    expect(rendered!.config_revision).toBe('rev-2');
    // A section the external edit did not touch keeps its object, so its open draft survives.
    expect(rendered!.search).toBe(loaded.search);

    mocks.updateCleanupConfig.mockResolvedValue(bookConfig('rev-3', 8));
    fireEvent.change(deletionDelayInput(), { target: { value: '8' } });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));
    await waitFor(() => expect(rendered!.config_revision).toBe('rev-3'));
    expect(mocks.updateCleanupConfig).toHaveBeenLastCalledWith(expect.objectContaining({ deletion_delay_days: 8 }), expectedFor('rev-2'));
  });

  it('refetches the config when the watcher reports an external config edit', async () => {
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30));
    render(<CleanupSettingsHarness onRender={() => {}} />);
    await waitFor(() => expect(deletionDelayInput().value).toBe('30'));
    await waitFor(() => expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(true));

    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-2', 60));
    const change: NotesChangedExternally = {
      book_root: BOOK.path, note_ids: [], book_wide: true, config_changed: true,
    };
    act(() => listeners.get(NOTES_CHANGED_EXTERNALLY_EVENT)?.({ payload: change }));

    await waitFor(() => expect(deletionDelayInput().value).toBe('60'));
    expect(screen.getByTestId('message').textContent).toBe(EXTERNAL_CONFIG_RELOAD_NOTICE);
  });
});

describe('useBookConfig ordering', () => {
  afterEach(() => {
    vi.clearAllMocks();
    listeners.clear();
    useStore.setState({ book: null });
  });

  function renderBookConfig(bookOpen: unknown) {
    return renderHook(({ open }) => useBookConfig({ bookOpen: open, onNotice: () => {}, onError: () => {} }), {
      initialProps: { open: bookOpen },
    });
  }

  it('runs overlapping saves one after another, each on the revision the previous save left', async () => {
    mocks.getBookConfig.mockResolvedValue(bookConfig('rev-1', 30));
    const { result } = renderBookConfig(BOOK);
    await waitFor(() => expect(result.current.config?.config_revision).toBe('rev-1'));
    let finishFirst!: (updated: BookConfig) => void;
    const sendFirst = vi.fn(() => new Promise<BookConfig>((resolve) => { finishFirst = resolve; }));
    const sendSecond = vi.fn(async () => bookConfig('rev-3', 30));

    let first!: Promise<BookConfig>;
    let second!: Promise<BookConfig>;
    act(() => {
      first = result.current.saveConfigSection('cleanup', bookConfig('', 31).cleanup, sendFirst);
      second = result.current.saveConfigSection('search', { result_limit: 5 } as BookConfig['search'], sendSecond);
    });
    await waitFor(() => expect(sendFirst).toHaveBeenCalledWith(expectedFor('rev-1')));
    expect(sendSecond).not.toHaveBeenCalled();
    await act(async () => { finishFirst(bookConfig('rev-2', 31)); await first; await second; });

    expect(sendSecond).toHaveBeenCalledWith(expectedFor('rev-2'));
    expect(result.current.config?.config_revision).toBe('rev-3');
    expect(result.current.config?.cleanup.deletion_delay_days).toBe(31);
  });

  it('ignores a config response that arrives after a different book opened', async () => {
    let answerFirstBook!: (config: BookConfig) => void;
    mocks.getBookConfig.mockReturnValueOnce(new Promise<BookConfig>((resolve) => { answerFirstBook = resolve; }));
    const { result, rerender } = renderBookConfig({ path: '/books/first' });
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('second-book', 2));
    rerender({ open: { path: '/books/second' } });
    await waitFor(() => expect(result.current.config?.config_revision).toBe('second-book'));

    await act(async () => { answerFirstBook(bookConfig('first-book', 1)); });

    expect(result.current.config?.config_revision).toBe('second-book');
  });

  it('reports a save that lands after a book switch as saved, without adopting it into the new book', async () => {
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30, 'first-book'));
    const { result, rerender } = renderBookConfig({ path: '/books/first' });
    await waitFor(() => expect(result.current.config?.book_id).toBe('first-book'));
    let finishSave!: (updated: BookConfig) => void;
    const send = vi.fn(() => new Promise<BookConfig>((resolve) => { finishSave = resolve; }));
    let save!: Promise<BookConfig>;
    act(() => { save = result.current.saveConfigSection('cleanup', bookConfig('', 31).cleanup, send); });
    await waitFor(() => expect(send).toHaveBeenCalledWith(expectedFor('rev-1', 'first-book')));

    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30, 'second-book'));
    rerender({ open: { path: '/books/second' } });
    await waitFor(() => expect(result.current.config?.book_id).toBe('second-book'));
    const savedToFirstBook = bookConfig('rev-2', 31, 'first-book');
    await act(async () => { finishSave(savedToFirstBook); });

    await expect(save).resolves.toBe(savedToFirstBook);
    expect(result.current.config?.book_id).toBe('second-book');
    expect(result.current.config?.config_revision).toBe('rev-1');
    expect(result.current.config?.cleanup.deletion_delay_days).toBe(30);
  });

  it('asks again when a fetch begun before a save is answered after it', async () => {
    useStore.setState({ book: BOOK });
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30));
    const { result } = renderBookConfig(BOOK);
    await waitFor(() => expect(result.current.config?.config_revision).toBe('rev-1'));
    await waitFor(() => expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(true));
    let answerEarlyFetch!: (config: BookConfig) => void;
    mocks.getBookConfig.mockReturnValueOnce(new Promise<BookConfig>((resolve) => { answerEarlyFetch = resolve; }));
    deliverExternalConfigChange();

    await act(async () => {
      await result.current.saveConfigSection('cleanup', bookConfig('', 31).cleanup, async () => bookConfig('rev-2', 31));
    });
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-2', 31));
    await act(async () => { answerEarlyFetch(bookConfig('rev-1', 30)); });

    await waitFor(() => expect(mocks.getBookConfig).toHaveBeenCalledTimes(3));
    expect(result.current.config?.config_revision).toBe('rev-2');
    expect(result.current.config?.cleanup.deletion_delay_days).toBe(31);
  });
});

describe('useBookConfig with an unparseable _config.yaml', () => {
  beforeEach(() => {
    useStore.setState({ book: BOOK });
  });
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    listeners.clear();
    useStore.setState({ book: null });
  });

  it('refetches to learn the file error and does not announce a reload', async () => {
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30));
    let rendered: BookConfig | null = null;
    render(<CleanupSettingsHarness onRender={(config) => { rendered = config; }} />);
    await waitFor(() => expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(true));

    mocks.getBookConfig.mockResolvedValueOnce({ ...bookConfig('rev-1', 30), config_file_error: 'bad yaml' });
    deliverExternalConfigChange();

    await waitFor(() => expect(rendered!.config_file_error).toBe('bad yaml'));
    expect(screen.getByTestId('message').textContent).toBe('');
  });

  it('shows the file error from a refused save without waiting for the watcher', async () => {
    mocks.getBookConfig.mockResolvedValueOnce(bookConfig('rev-1', 30));
    mocks.updateCleanupConfig.mockRejectedValue(new UnparseableConfigError('not overwritten', 'bad yaml'));
    let rendered: BookConfig | null = null;
    render(<CleanupSettingsHarness onRender={(config) => { rendered = config; }} />);
    await waitFor(() => expect(deletionDelayInput().value).toBe('30'));

    fireEvent.change(deletionDelayInput(), { target: { value: '7' } });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() => expect(rendered!.config_file_error).toBe('bad yaml'));
    expect(screen.getByTestId('message').textContent).toBe('not overwritten');
    expect(mocks.getBookConfig).toHaveBeenCalledTimes(1);
  });
});

describe('toConfigUpdateError', () => {
  it('types a stale refusal and unwraps other failures to their message', () => {
    const current = bookConfig('rev-9', 1);
    const stale = toConfigUpdateError({ kind: 'stale_config', current });
    expect(stale).toBeInstanceOf(StaleConfigError);
    expect((stale as StaleConfigError).current).toBe(current);
    expect(toConfigUpdateError({ kind: 'failed', message: 'disk full' })).toBe('disk full');
    expect(toConfigUpdateError({ kind: 'other_book_open', message: 'other book' })).toBe('other book');
    const unparseable = toConfigUpdateError({ kind: 'unparseable_config', message: 'not overwritten', config_file_error: 'bad yaml' });
    expect(unparseable).toBeInstanceOf(UnparseableConfigError);
    expect((unparseable as UnparseableConfigError).configFileError).toBe('bad yaml');
    expect(toConfigUpdateError('plain')).toBe('plain');
  });
});
