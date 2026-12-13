// Shared fixtures for the Notebox (UnsortedQueue) tests.

import type { ClassificationKind, NoteDto, SourceOrigin } from '../types';

export interface NoteboxNoteFixtureOptions {
  id: string;
  title: string;
  classification?: ClassificationKind;
  sorted?: boolean;
  archived?: boolean;
  hidden?: boolean;
  categories?: string[];
  /** Makes it an imported source's note (`metadata.origin.source`). */
  source?: SourceOrigin;
}

export function noteboxNoteFixture({
  id, title, classification = 'note', sorted = false, archived = false, hidden = false, categories = [], source,
}: NoteboxNoteFixtureOptions): NoteDto {
  return {
    id,
    type: 'note',
    title,
    summary: '',
    body: '',
    categories,
    sorted,
    metadata: {
      classification: {
        kind: classification,
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2024-01-01T00:00:00Z',
        updated: '2024-01-02T00:00:00Z',
      },
      authorship: {},
      lifecycle: { ...(archived ? { archived: true } : {}), ...(hidden ? { hidden: true } : {}) },
      packs: {},
      kanban: {},
      ...(source ? { origin: { source } } : {}),
    },
  };
}

/** The test runner's localStorage is not usable; the sort preference reads this one instead
 * (install with `vi.stubGlobal('localStorage', memoryLocalStorage())`). */
export function memoryLocalStorage(): Pick<Storage, 'getItem' | 'setItem'> {
  const values = new Map<string, string>();
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => { values.set(key, value); },
  };
}
