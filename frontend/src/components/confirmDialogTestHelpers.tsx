// Shared test driver for the in-app confirm/prompt dialog: tests render the real host next to the
// component under test and answer by clicking its buttons, as a user would.

import { fireEvent, render, waitFor } from '@testing-library/react';
import { useConfirmDialogStore } from '../lib/confirmDialogStore';
import { ConfirmDialogHost } from './ConfirmDialog';

/** Mount the dialog host; drops requests a previous test left unanswered so they cannot leak. */
export function renderConfirmDialogHost() {
  useConfirmDialogStore.getState().cancelAllPendingRequests();
  return render(<ConfirmDialogHost />);
}

export function queryConfirmDialog(): HTMLElement | null {
  return document.querySelector<HTMLElement>('.confirm-dialog-panel');
}

export async function findConfirmDialog(): Promise<HTMLElement> {
  return waitFor(() => {
    const dialog = queryConfirmDialog();
    if (!dialog) throw new Error('No confirm dialog is open');
    return dialog;
  });
}

function messageOf(dialog: HTMLElement): string {
  return dialog.querySelector('.confirm-dialog-message')?.textContent ?? '';
}

async function clickAndWaitForClose(dialog: HTMLElement, buttonSelector: string) {
  const button = dialog.querySelector<HTMLButtonElement>(buttonSelector);
  if (!button) throw new Error(`Confirm dialog has no ${buttonSelector}`);
  fireEvent.click(button);
  await waitFor(() => {
    if (dialog.isConnected) throw new Error('Confirm dialog is still open');
  });
}

/** Wait for the open confirmation, answer it, and return its message for assertions. */
export async function answerConfirmDialog(accept: boolean): Promise<string> {
  const dialog = await findConfirmDialog();
  const message = messageOf(dialog);
  await clickAndWaitForClose(dialog, accept ? '.confirm-dialog-accept' : '.confirm-dialog-cancel');
  return message;
}

/** Wait for the open text prompt, type `typedValue` (or cancel when null), and return its message. */
export async function answerTextInputDialog(typedValue: string | null): Promise<string> {
  const dialog = await findConfirmDialog();
  const message = messageOf(dialog);
  if (typedValue === null) {
    await clickAndWaitForClose(dialog, '.confirm-dialog-cancel');
    return message;
  }
  const input = dialog.querySelector<HTMLInputElement>('.confirm-dialog-text-input');
  if (!input) throw new Error('Dialog has no text input');
  fireEvent.change(input, { target: { value: typedValue } });
  await clickAndWaitForClose(dialog, '.confirm-dialog-accept');
  return message;
}
