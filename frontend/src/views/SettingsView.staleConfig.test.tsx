import { useState } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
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

import { StaleConfigError, toConfigUpdateError } from '../lib/configUpdateErrors';
import { useStore } from '../lib/store';
import { NOTES_CHANGED_EXTERNALLY_EVENT } from '../lib/useNotesChangedExternally';
import { CleanupPanel } from './SettingsView';
import { EXTERNAL_CONFIG_RELOAD_NOTICE, STALE_CONFIG_SAVE_MESSAGE, useBookConfig } from './settings/useBookConfig';

const BOOK = { name: 'Open', path: '/books/open', open_warning: null };

function bookConfig(revision: string, deletionDelayDays: number): BookConfig {
  return {
    config_revision: revision,
    cleanup: { default_vanish_days: 180, deletion_delay_days: deletionDelayDays, todo_archive_days: 14 },
    search: { result_limit: 20 },
  } as unknown as BookConfig;
}

/** Settings' wiring for one panel: the hook owns the config, the panel saves through it. */
function CleanupSettingsHarness({ onRender }: { onRender: (config: BookConfig | null) => void }) {
  const [message, setMessage] = useState('');
  const { config, adoptSavedSection, reportConfigSaveError } = useBookConfig({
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
        configRevision={config.config_revision}
        onSaved={(updated) => adoptSavedSection('cleanup', updated)}
        onError={reportConfigSaveError}
      />
    </>
  );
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

  it('turns a stale-config refusal into the file config plus a re-apply message', async () => {
    const loaded = bookConfig('rev-1', 30);
    const onDisk = bookConfig('rev-2', 45);
    mocks.getBookConfig.mockResolvedValue(loaded);
    mocks.updateCleanupConfig.mockRejectedValue(new StaleConfigError(onDisk));
    let rendered: BookConfig | null = null;
    render(<CleanupSettingsHarness onRender={(config) => { rendered = config; }} />);
    await waitFor(() => expect(deletionDelayInput().value).toBe('30'));

    fireEvent.change(deletionDelayInput(), { target: { value: '7' } });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() => expect(screen.getByTestId('message').textContent).toBe(STALE_CONFIG_SAVE_MESSAGE));
    expect(mocks.updateCleanupConfig).toHaveBeenCalledWith(expect.objectContaining({ deletion_delay_days: 7 }), 'rev-1');
    // The draft shows the external value and the next save carries the file's revision.
    await waitFor(() => expect(deletionDelayInput().value).toBe('45'));
    expect(rendered!.config_revision).toBe('rev-2');
    // A section the external edit did not touch keeps its object, so its open draft survives.
    expect(rendered!.search).toBe(loaded.search);

    mocks.updateCleanupConfig.mockResolvedValue(bookConfig('rev-3', 8));
    fireEvent.change(deletionDelayInput(), { target: { value: '8' } });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));
    await waitFor(() => expect(rendered!.config_revision).toBe('rev-3'));
    expect(mocks.updateCleanupConfig).toHaveBeenLastCalledWith(expect.objectContaining({ deletion_delay_days: 8 }), 'rev-2');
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

describe('toConfigUpdateError', () => {
  it('types a stale refusal and unwraps other failures to their message', () => {
    const current = bookConfig('rev-9', 1);
    const stale = toConfigUpdateError({ kind: 'stale_config', current });
    expect(stale).toBeInstanceOf(StaleConfigError);
    expect((stale as StaleConfigError).current).toBe(current);
    expect(toConfigUpdateError({ kind: 'failed', message: 'disk full' })).toBe('disk full');
    expect(toConfigUpdateError('plain')).toBe('plain');
  });
});
