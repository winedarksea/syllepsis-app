// Shared fixtures for the Editor test files. vi.mock calls stay in each test file because vitest
// hoists them per module; only plain data builders and stubs live here.
import { fireEvent, screen } from '@testing-library/react';
import { vi } from 'vitest';
import type { NoteDto } from '../types';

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
