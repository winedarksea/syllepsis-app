// Turns a `set_checklist_item_checked` rejection (Rust `ChecklistCommandError`) into a
// `StaleChecklistError` carrying the checklist as it is now, or a plain message string for every
// other failure, so `String(error)` reporting keeps working.

import type { ChecklistCommandError, NoteChecklist } from '../types';

/** The checklist changed since it was read; nothing was ticked. Show `currentChecklist` and let
 * the user tick again: an index read before the change may now name another item. */
export class StaleChecklistError extends Error {
  readonly currentChecklist: NoteChecklist;

  constructor(message: string, currentChecklist: NoteChecklist) {
    super(message);
    this.name = 'StaleChecklistError';
    this.currentChecklist = currentChecklist;
  }
}

const CHECKLIST_COMMAND_ERROR_KINDS = new Set(['stale_checklist', 'failed']);

function isChecklistCommandError(error: unknown): error is ChecklistCommandError {
  if (typeof error !== 'object' || error === null) return false;
  const kind = (error as { kind?: unknown }).kind;
  return typeof kind === 'string' && CHECKLIST_COMMAND_ERROR_KINDS.has(kind);
}

export function toChecklistTickError(error: unknown): unknown {
  if (!isChecklistCommandError(error)) return error;
  if (error.kind === 'stale_checklist') {
    return new StaleChecklistError(error.message, error.current_checklist);
  }
  return error.message;
}
