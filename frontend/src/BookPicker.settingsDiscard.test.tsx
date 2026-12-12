// The launch-screen Settings sheet must not drop an unsaved section edit on Escape or Done.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from './components/confirmDialogTestHelpers';
import { BookPicker, DISCARD_UNSAVED_SETTINGS_MESSAGE } from './BookPicker';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('./lib/api', () => ({
  api: {
    listTrackedBooks: vi.fn(() => Promise.resolve([])),
    platformBooksFolder: vi.fn(() => Promise.resolve(null)),
  },
}));
vi.mock('./CloudBookWizard', () => ({ CloudBookWizard: () => null }));
// Stands in for SettingsView: only its onDirtyChange contract matters to the picker.
vi.mock('./views/SettingsView', () => ({
  SettingsView: ({ onDirtyChange }: { onDirtyChange?: (dirty: boolean) => void }) => (
    <button type="button" onClick={() => onDirtyChange?.(true)}>Make an unsaved edit</button>
  ),
}));

async function openLaunchSettings() {
  render(<BookPicker />);
  await act(async () => {});
  fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  return screen.getByRole('dialog', { name: 'Settings' });
}

function settingsSheetIsOpen(): boolean {
  return screen.queryByRole('button', { name: 'Make an unsaved edit' }) !== null;
}

beforeEach(() => {
  renderConfirmDialogHost();
});

afterEach(() => {
  cleanup();
});

describe('BookPicker launch Settings', () => {
  it('closes at once on Done when nothing is unsaved', async () => {
    await openLaunchSettings();

    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    await waitFor(() => expect(settingsSheetIsOpen()).toBe(false));
    expect(queryConfirmDialog()).toBeNull();
  });

  it('asks before Done drops an unsaved edit, and stays open when the user keeps it', async () => {
    await openLaunchSettings();
    fireEvent.click(screen.getByRole('button', { name: 'Make an unsaved edit' }));

    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(await answerConfirmDialog(false)).toBe(DISCARD_UNSAVED_SETTINGS_MESSAGE);
    expect(settingsSheetIsOpen()).toBe(true);
  });

  it('closes on Escape once the user confirms the discard', async () => {
    const settingsDialog = await openLaunchSettings();
    fireEvent.click(screen.getByRole('button', { name: 'Make an unsaved edit' }));

    fireEvent.keyDown(settingsDialog, { key: 'Escape' });

    expect(await answerConfirmDialog(true)).toBe(DISCARD_UNSAVED_SETTINGS_MESSAGE);
    await waitFor(() => expect(settingsSheetIsOpen()).toBe(false));
  });

  it('reopens clean after a discarded edit', async () => {
    await openLaunchSettings();
    fireEvent.click(screen.getByRole('button', { name: 'Make an unsaved edit' }));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    await answerConfirmDialog(true);
    await waitFor(() => expect(settingsSheetIsOpen()).toBe(false));

    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    await waitFor(() => expect(settingsSheetIsOpen()).toBe(false));
    expect(queryConfirmDialog()).toBeNull();
  });
});
