// Reads collected notes as they are now and leaves out every one that must not be shown or linked:
// PIN-locked (unlocked ones too: a draft is plain text), hidden, kept out of search, in Trash,
// merged or deleted. Run when the panel opens and again before drafting, since a note can change in
// between. A note left out is only counted, never named.

import { noteOutlineHeadings } from '../editor/rail/noteOutline';
import { api } from '../lib/api';
import { categoryHidesItsNotes, categoryKeepsItsNotesOutOfSearch } from '../lib/categoryVisibility';
import { withoutHiddenMarkup } from '../lib/hiddenMarkup';
import { headingSlug, ulidTail } from '../lib/noteLinks';
import { noteTitleOrFirstLineLabel } from '../lib/noteLinkText';
import { passageLinkTargetInLoadedNote } from '../lib/usePassageLinkTarget';
import { sectionLinkText, type PassageLinkTarget } from '../lib/passageLinks';
import type { CategoryListing, NoteDto } from '../types';
import type { CollectedEntry } from './collectedNotesStore';

export interface LoadedCollectedNote {
  entry: CollectedEntry;
  note: NoteDto;
  /** The note's title, or its first line. */
  label: string;
  /** `label`, or "Journal › Trial 17" for a passage whose heading is still in the note. */
  title: string;
  /** Where a link to the passage may point; null for a whole note. */
  passageTarget: PassageLinkTarget | null;
}

/** `withheld`: private or gone. `unreadable`: could not be checked, so it is left out as well, but
 * another try may succeed. */
export type CollectedNoteLoad =
  | { status: 'available'; loaded: LoadedCollectedNote }
  | { status: 'withheld' }
  | { status: 'unreadable' };

/** Whether a note may be collected, shown with an excerpt and linked from a draft. */
export function noteMayBeCollected(note: NoteDto, categories: readonly CategoryListing[]): boolean {
  const { hidden, exclude_from_search: keptOutOfSearch, marked_for_deletion_at: trashedAt, merged_into: mergedInto } =
    note.metadata.lifecycle ?? {};
  if (note.pin_locked || hidden || keptOutOfSearch || trashedAt || mergedInto) return false;
  // Core's answer also covers category files it could not read.
  if (note.hidden_by_categories && note.hidden_by_categories.length > 0) return false;
  return !note.categories.some((name) => (
    categoryHidesItsNotes(name, categories) || categoryKeepsItsNotesOutOfSearch(name, categories)
  ));
}

/** The passage's heading as the note reads now, not as the search hit had it: part of it may have
 * become a cloze since, which keeps the slug. Null when there is none any more. */
function currentPassageHeading(entry: CollectedEntry, note: NoteDto): string | null {
  const collectedHeading = entry.passage?.heading?.trim();
  if (!collectedHeading) return null;
  const wantedSlug = headingSlug(collectedHeading);
  const heading = noteOutlineHeadings(note.body).find((candidate) => headingSlug(candidate.text) === wantedSlug);
  return heading ? withoutHiddenMarkup(heading.text) : null;
}

export async function loadCollectedNote(
  entry: CollectedEntry, categories: readonly CategoryListing[],
): Promise<CollectedNoteLoad> {
  try {
    // A new title renames the id, so the collected one may be stale. Another ulid is a merge target:
    // a different note from the one the writer chose.
    const currentId = await api.resolveNoteLink(entry.noteId);
    if (currentId === null || ulidTail(currentId).toLowerCase() !== ulidTail(entry.noteId).toLowerCase()) {
      return { status: 'withheld' };
    }
    const note = await api.getNote(currentId);
    if (!noteMayBeCollected(note, categories)) return { status: 'withheld' };
    const label = noteTitleOrFirstLineLabel({ title: note.title, firstLine: note.body, summary: note.summary });
    const heading = currentPassageHeading(entry, note);
    return {
      status: 'available',
      loaded: {
        entry,
        note,
        label,
        title: heading ? sectionLinkText(label, heading) : label,
        passageTarget: entry.passage && passageLinkTargetInLoadedNote(entry.passage, note),
      },
    };
  } catch (readError) {
    console.error('collected note check failed', readError);
    return { status: 'unreadable' };
  }
}

export interface CollectedNotesLoad {
  /** In list order. */
  available: LoadedCollectedNote[];
  leftOutKeys: string[];
}

/** Rejects when the categories cannot be read: without them no note can be cleared for showing. */
export async function loadCollectedNotes(entries: readonly CollectedEntry[]): Promise<CollectedNotesLoad> {
  const categories = await api.allCategories();
  const loads = await Promise.all(entries.map((entry) => loadCollectedNote(entry, categories)));
  return {
    available: loads.flatMap((load) => (load.status === 'available' ? [load.loaded] : [])),
    leftOutKeys: entries.filter((_, index) => loads[index].status !== 'available').map((entry) => entry.key),
  };
}
