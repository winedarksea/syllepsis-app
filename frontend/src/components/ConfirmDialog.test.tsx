import { act, cleanup, fireEvent } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { requestConfirmation, requestTextInput, useConfirmDialogStore } from '../lib/confirmDialogStore';
import {
  answerConfirmDialog,
  answerTextInputDialog,
  findConfirmDialog,
  queryConfirmDialog,
  renderConfirmDialogHost,
} from './confirmDialogTestHelpers';

describe('ConfirmDialogHost', () => {
  beforeEach(() => {
    renderConfirmDialogHost();
  });

  afterEach(() => {
    cleanup();
    useConfirmDialogStore.getState().cancelAllPendingRequests();
  });

  it('resolves true when the user confirms', async () => {
    let answer: Promise<boolean> | undefined;
    act(() => { answer = requestConfirmation({ message: 'Delete it?', confirmLabel: 'Delete' }); });
    const dialog = await findConfirmDialog();
    expect(dialog.querySelector('.confirm-dialog-accept')?.textContent).toBe('Delete');
    expect(await answerConfirmDialog(true)).toBe('Delete it?');
    await expect(answer).resolves.toBe(true);
  });

  it('resolves false when the user cancels', async () => {
    let answer: Promise<boolean> | undefined;
    act(() => { answer = requestConfirmation({ message: 'Delete it?' }); });
    await answerConfirmDialog(false);
    await expect(answer).resolves.toBe(false);
  });

  it('resolves false on Escape and on a backdrop click', async () => {
    let escaped: Promise<boolean> | undefined;
    act(() => { escaped = requestConfirmation({ message: 'First?' }); });
    fireEvent.keyDown(await findConfirmDialog(), { key: 'Escape' });
    await expect(escaped).resolves.toBe(false);

    let backdropClicked: Promise<boolean> | undefined;
    act(() => { backdropClicked = requestConfirmation({ message: 'Second?' }); });
    const dialog = await findConfirmDialog();
    fireEvent.click(dialog.parentElement!);
    await expect(backdropClicked).resolves.toBe(false);
    expect(queryConfirmDialog()).toBeNull();
  });

  it('keeps keys typed in the dialog from reaching window shortcuts', async () => {
    const windowKeyDowns: string[] = [];
    const recordKeyDown = (event: KeyboardEvent) => windowKeyDowns.push(event.key);
    window.addEventListener('keydown', recordKeyDown);
    try {
      act(() => { void requestTextInput({ message: 'Name:' }); });
      const input = (await findConfirmDialog()).querySelector<HTMLInputElement>('.confirm-dialog-text-input')!;
      fireEvent.keyDown(input, { key: 's', ctrlKey: true });
      expect(windowKeyDowns).toEqual([]);
    } finally {
      window.removeEventListener('keydown', recordKeyDown);
    }
  });

  it('marks destructive confirmations and starts them on Cancel', async () => {
    act(() => { void requestConfirmation({ message: 'Delete forever?', destructive: true }); });
    const dialog = await findConfirmDialog();
    expect(dialog.classList.contains('confirm-dialog-destructive')).toBe(true);
    expect(document.activeElement).toBe(dialog.querySelector('.confirm-dialog-cancel'));
  });

  it('leaves non-destructive confirmations unmarked', async () => {
    act(() => { void requestConfirmation({ message: 'Hide notes?' }); });
    const dialog = await findConfirmDialog();
    expect(dialog.classList.contains('confirm-dialog-destructive')).toBe(false);
  });

  it('shows queued requests one at a time, in order', async () => {
    let first: Promise<boolean> | undefined;
    let second: Promise<boolean> | undefined;
    act(() => {
      first = requestConfirmation({ message: 'First?' });
      second = requestConfirmation({ message: 'Second?' });
    });
    expect(await answerConfirmDialog(true)).toBe('First?');
    expect(await answerConfirmDialog(false)).toBe('Second?');
    await expect(first).resolves.toBe(true);
    await expect(second).resolves.toBe(false);
  });

  it('text input resolves the typed value, prefilled with the default', async () => {
    let answer: Promise<string | null> | undefined;
    act(() => { answer = requestTextInput({ message: 'Name:', defaultValue: 'Pack name' }); });
    const input = (await findConfirmDialog()).querySelector<HTMLInputElement>('.confirm-dialog-text-input');
    expect(input?.value).toBe('Pack name');
    expect(document.activeElement).toBe(input);
    expect(await answerTextInputDialog('My book')).toBe('Name:');
    await expect(answer).resolves.toBe('My book');
  });

  it('text input resolves null when cancelled', async () => {
    let answer: Promise<string | null> | undefined;
    act(() => { answer = requestTextInput({ message: 'Name:' }); });
    await answerTextInputDialog(null);
    await expect(answer).resolves.toBeNull();
  });

  it('cancelling all pending requests settles them as cancelled', async () => {
    let confirmation: Promise<boolean> | undefined;
    let textInput: Promise<string | null> | undefined;
    act(() => {
      confirmation = requestConfirmation({ message: 'Delete?' });
      textInput = requestTextInput({ message: 'Name:' });
    });
    act(() => useConfirmDialogStore.getState().cancelAllPendingRequests());
    await expect(confirmation).resolves.toBe(false);
    await expect(textInput).resolves.toBeNull();
    expect(queryConfirmDialog()).toBeNull();
  });
});
