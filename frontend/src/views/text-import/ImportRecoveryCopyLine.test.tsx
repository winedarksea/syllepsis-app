import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ImportRecoveryCopyLine, LONG_PASTE_CHARACTERS } from './ImportRecoveryCopyLine';

const mocks = vi.hoisted(() => ({
  readImportRecoveryCopy: vi.fn(), saveImportRecoveryCopy: vi.fn(), deleteImportRecoveryCopy: vi.fn(), requestConfirmation: vi.fn(),
}));
vi.mock('../../lib/api', () => ({ api: mocks }));
vi.mock('../../lib/confirmDialogStore', () => ({ requestConfirmation: mocks.requestConfirmation }));

const LONG_PASTE = 'x'.repeat(LONG_PASTE_CHARACTERS);
const SAVED_AT = '2026-12-15T10:00:00Z';
const onRestore = vi.fn();
const line = (sourceText: string, fromFile = false) => (
  <ImportRecoveryCopyLine sourceText={sourceText} sourceTextIsFromFile={fromFile} onRestore={onRestore} disabled={false} />
);
const button = (name: string) => screen.getByRole('button', { name });

beforeEach(() => {
  vi.resetAllMocks();
  mocks.readImportRecoveryCopy.mockResolvedValue(null);
  mocks.saveImportRecoveryCopy.mockResolvedValue(SAVED_AT);
  mocks.deleteImportRecoveryCopy.mockResolvedValue(undefined);
});
afterEach(cleanup);

it('offers a copy for a long paste only, and writes nothing until asked', async () => {
  const { rerender } = render(line('short'));
  await waitFor(() => expect(mocks.readImportRecoveryCopy).toHaveBeenCalled());
  expect(screen.queryByRole('group')).toBeNull();
  rerender(line(LONG_PASTE, true));
  expect(screen.queryByRole('group')).toBeNull();
  rerender(line(LONG_PASTE));
  expect(mocks.saveImportRecoveryCopy).not.toHaveBeenCalled();
  fireEvent.click(button('Keep a recovery copy'));
  expect(await screen.findByText(/A recovery copy is on this device/)).toBeTruthy();
  expect(mocks.saveImportRecoveryCopy).toHaveBeenCalledWith(LONG_PASTE);
});

it('gives an earlier copy back, and asks before deleting text that may exist nowhere else', async () => {
  mocks.readImportRecoveryCopy.mockResolvedValue({ saved_at: SAVED_AT, source_text: 'years of notes' });
  render(line(''));
  fireEvent.click(await screen.findByRole('button', { name: 'Restore text' }));
  expect(onRestore).toHaveBeenCalledWith('years of notes');
  mocks.requestConfirmation.mockResolvedValueOnce(false);
  fireEvent.click(button('Delete copy'));
  await waitFor(() => expect(mocks.requestConfirmation).toHaveBeenCalled());
  expect(mocks.deleteImportRecoveryCopy).not.toHaveBeenCalled();
});

it('asks before replacing a copy of different text, not one the paste still contains', async () => {
  mocks.readImportRecoveryCopy.mockResolvedValue({ saved_at: SAVED_AT, source_text: 'something else' });
  const { rerender } = render(line(LONG_PASTE));
  mocks.requestConfirmation.mockResolvedValueOnce(false);
  fireEvent.click(await screen.findByRole('button', { name: 'Update recovery copy' }));
  await waitFor(() => expect(mocks.requestConfirmation).toHaveBeenCalledTimes(1));
  expect(mocks.saveImportRecoveryCopy).not.toHaveBeenCalled();
  rerender(line(`${LONG_PASTE} something else`));
  fireEvent.click(button('Update recovery copy'));
  await waitFor(() => expect(mocks.saveImportRecoveryCopy).toHaveBeenCalled());
  expect(mocks.requestConfirmation).toHaveBeenCalledTimes(1);
});

it('keeps offering when the copy could not be written', async () => {
  mocks.saveImportRecoveryCopy.mockRejectedValue('disk full');
  render(line(LONG_PASTE));
  fireEvent.click(await screen.findByRole('button', { name: 'Keep a recovery copy' }));
  expect((await screen.findByRole('alert')).textContent).toBe('disk full');
  expect(button('Keep a recovery copy')).toBeTruthy();
});
