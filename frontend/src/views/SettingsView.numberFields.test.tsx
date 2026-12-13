import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { CleanupPanel } from './SettingsView';
import type { SaveConfigSection } from './settings/useBookConfig';
import { parseSettingNumberText } from './settings/numberFields';
import { SETTING_NUMBER_RANGES } from './settings/settingsNumberRanges';
import type { CleanupConfig } from '../types';

const mocks = vi.hoisted(() => ({
  updateCleanupConfig: vi.fn(async (cleanup: CleanupConfig) => ({ cleanup })),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), message: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));
vi.mock('../lib/api', () => ({ api: { updateCleanupConfig: mocks.updateCleanupConfig } }));

const cleanupDefaults: CleanupConfig = { default_vanish_days: 180, deletion_delay_days: 30, todo_archive_days: 14 };

describe('parseSettingNumberText', () => {
  const { cleanup: cleanupRanges, privacy, search, sync } = SETTING_NUMBER_RANGES;

  it('refuses empty text instead of treating it as 0', () => {
    expect(parseSettingNumberText('', cleanupRanges.deletion_delay_days)).toEqual({ kind: 'invalid', message: 'Enter a value.' });
    expect(parseSettingNumberText('   ', privacy.confirmation_delay_hours).kind).toBe('invalid');
  });

  it('refuses 0 where it is destructive but accepts it where it is meaningful', () => {
    expect(parseSettingNumberText('0', cleanupRanges.deletion_delay_days).kind).toBe('invalid');
    expect(parseSettingNumberText('0', cleanupRanges.default_vanish_days).kind).toBe('invalid');
    expect(parseSettingNumberText('0', privacy.confirmation_delay_hours)).toEqual({ kind: 'valid', value: 0 });
    expect(parseSettingNumberText('0', privacy.pin_idle_relock_minutes)).toEqual({ kind: 'valid', value: 0 });
  });

  it('refuses negative, fractional-integer, overflowing, and non-numeric text', () => {
    expect(parseSettingNumberText('-1', sync.external_edit_skew_secs).kind).toBe('invalid');
    expect(parseSettingNumberText('1.5', cleanupRanges.todo_archive_days)).toEqual({ kind: 'invalid', message: 'Enter a whole number.' });
    expect(parseSettingNumberText('99999999999', cleanupRanges.deletion_delay_days)).toEqual({
      kind: 'invalid',
      message: 'Must be between 1 and 36500.',
    });
    expect(parseSettingNumberText('abc', search.rrf_k)).toEqual({ kind: 'invalid', message: 'Enter a number.' });
  });

  it('mirrors the backend range for passages per search hit: 0 turns them off, 10 is the ceiling', () => {
    expect(parseSettingNumberText('0', search.max_passages_per_hit)).toEqual({ kind: 'valid', value: 0 });
    expect(parseSettingNumberText('10', search.max_passages_per_hit)).toEqual({ kind: 'valid', value: 10 });
    expect(parseSettingNumberText('11', search.max_passages_per_hit).kind).toBe('invalid');
  });

  it('accepts decimals for float settings within range', () => {
    expect(parseSettingNumberText('0.75', search.bm25_b)).toEqual({ kind: 'valid', value: 0.75 });
    expect(parseSettingNumberText('1.5', search.bm25_b).kind).toBe('invalid');
  });
});

/** Stands in for Settings' save queue: sends at a fixed revision. */
const saveAtRevisionOne: SaveConfigSection = (_section, _draft, send) => send({ expectedBookId: 'book-1', expectedConfigRevision: 'rev-1' });

describe('CleanupPanel number validation', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  function deletionDelayInput(): HTMLInputElement {
    return screen.getAllByRole('spinbutton')[1] as HTMLInputElement;
  }

  it('shows an inline error and blocks save when the deletion delay is cleared', async () => {
    render(<CleanupPanel saveConfig={saveAtRevisionOne} value={cleanupDefaults} onSaved={vi.fn()} onError={vi.fn()} />);
    const save = screen.getByRole('button', { name: /^save$/i }) as HTMLButtonElement;

    fireEvent.change(deletionDelayInput(), { target: { value: '31' } });
    await waitFor(() => expect(save.disabled).toBe(false));

    fireEvent.change(deletionDelayInput(), { target: { value: '' } });
    expect((await screen.findByRole('alert')).textContent).toBe('Enter a value.');
    expect(deletionDelayInput().getAttribute('aria-invalid')).toBe('true');
    expect(save.disabled).toBe(true);
    fireEvent.click(save);
    expect(mocks.updateCleanupConfig).not.toHaveBeenCalled();
  });

  it('blocks save for a zero deletion delay and saves once corrected', async () => {
    const onSaved = vi.fn();
    render(<CleanupPanel saveConfig={saveAtRevisionOne} value={cleanupDefaults} onSaved={onSaved} onError={vi.fn()} />);
    const save = screen.getByRole('button', { name: /^save$/i }) as HTMLButtonElement;

    fireEvent.change(deletionDelayInput(), { target: { value: '0' } });
    expect((await screen.findByRole('alert')).textContent).toBe('Must be between 1 and 36500.');
    expect(save.disabled).toBe(true);

    fireEvent.change(deletionDelayInput(), { target: { value: '7' } });
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    fireEvent.click(save);
    await waitFor(() => expect(mocks.updateCleanupConfig).toHaveBeenCalledWith({ ...cleanupDefaults, deletion_delay_days: 7 },
      { expectedBookId: 'book-1', expectedConfigRevision: 'rev-1' }));
    expect(onSaved).toHaveBeenCalled();
  });

  it('flags an out-of-range value already stored in the config', async () => {
    render(<CleanupPanel saveConfig={saveAtRevisionOne} value={{ ...cleanupDefaults, deletion_delay_days: 0 }} onSaved={vi.fn()} onError={vi.fn()} />);
    expect((await screen.findByRole('alert')).textContent).toBe('Must be between 1 and 36500.');
    fireEvent.change(screen.getAllByRole('spinbutton')[0], { target: { value: '90' } });
    expect((screen.getByRole('button', { name: /^save$/i }) as HTMLButtonElement).disabled).toBe(true);
  });
});
