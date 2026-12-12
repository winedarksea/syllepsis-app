// Shared fixtures for the Editor test files. vi.mock calls stay in each test file because vitest
// hoists them per module; only plain data builders and stubs live here.
import { fireEvent, screen } from '@testing-library/react';
import { vi } from 'vitest';
import type { NoteDto } from '../types';
import { isApplePlatform } from '../lib/appShortcuts';
import { AUTOSAVE_DELAY_AFTER_LAST_EDIT_MS } from './editorTimings';

export function lockedNote(): NoteDto {
  return {
    id: 'note-locked-01j00000000000000000000000',
    type: 'note',
    title: 'Locked',
    summary: '',
    body: 'baseline body',
    categories: [],
    sorted: false,
    metadata: {
      classification: {
        kind: 'note',
        basis: 'none',
        checkability: 'none',
        stability: 'settled',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2026-07-07T00:00:00Z',
        updated: '2026-07-07T00:00:00Z',
      },
      authorship: {},
      lifecycle: { lock: 'unlock_delay' },
      packs: {},
      kanban: {},
    },
  };
}

export function unlockedNote(overrides: Partial<NoteDto> = {}): NoteDto {
  return {
    ...lockedNote(),
    id: 'note-unlocked-01j00000000000000000000000',
    title: 'Unlocked',
    metadata: {
      ...lockedNote().metadata,
      lifecycle: {},
    },
    ...overrides,
  };
}

export function installLocalStorageStub() {
  const values = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
    clear: () => values.clear(),
    key: (index: number) => [...values.keys()][index] ?? null,
    get length() {
      return values.size;
    },
  });
}

/** A promise whose settlement the test controls, used to hold a save "in flight". */
export function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((onResolve, onReject) => {
    resolve = onResolve;
    reject = onReject;
  });
  return { promise, resolve, reject };
}

/** An empty summary is tucked into Details: open Details (desktop toggle) and ask for the field. */
export function openTuckedSummaryField(): HTMLTextAreaElement {
  fireEvent.click(screen.getByRole('button', { name: /Details/ }));
  fireEvent.click(screen.getByRole('button', { name: /Add summary/ }));
  return screen.getByLabelText<HTMLTextAreaElement>('Note summary');
}

/** Presses Cmd+<key> on Apple platforms and Ctrl+<key> elsewhere, as the shortcut registry expects. */
export function pressModifierShortcut(target: Element, key: string) {
  fireEvent.keyDown(target, isApplePlatform() ? { key, metaKey: true } : { key, ctrlKey: true });
}

/** Fraction of the autosave pause an explicit-save assertion may wait: well short of it, with
 * room for a loaded test run. */
const EXPLICIT_SAVE_WAIT_FRACTION_OF_AUTOSAVE_DELAY = 1 / 3;

/** waitFor options that give up well before autosave fires, so a save seen came from Save itself. */
export const BEFORE_AUTOSAVE_WAIT_OPTIONS = {
  timeout: AUTOSAVE_DELAY_AFTER_LAST_EDIT_MS * EXPLICIT_SAVE_WAIT_FRACTION_OF_AUTOSAVE_DELAY,
};

/** The dirty marker on the Save button (the save status text also covers failed saves). */
export function unsavedChangesIndicator(): Element | null {
  return document.querySelector('.editor-save-btn.is-dirty');
}
