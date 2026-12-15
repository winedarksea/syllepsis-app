// The link target of one search passage, confirmed against the note's current headings. The check
// reads the note, so hosts start it when the writer reaches for the passage (hover, focus,
// highlight) rather than for every result; until then the answer is what the hit alone tells.

import { useCallback, useRef, useState } from 'react';
import { noteOutlineHeadings } from '../editor/rail/noteOutline';
import type { NoteDto, SearchHitPassage } from '../types';
import { api } from './api';
import { passageLinkTargetFromHit, passageLinkTargetInNote, type PassageLinkTarget } from './passageLinks';

/** The target in a note already read. A locked note's headings stay out of the link, as its title does. */
export function passageLinkTargetInLoadedNote(passage: SearchHitPassage, note: NoteDto): PassageLinkTarget {
  if (note.pin_locked) return { kind: 'note', heading: null, reason: 'pin-locked' };
  return passageLinkTargetInNote(passage, noteOutlineHeadings(note.body));
}

async function readPassageLinkTarget(noteId: string, passage: SearchHitPassage): Promise<PassageLinkTarget> {
  try {
    return passageLinkTargetInLoadedNote(passage, await api.getNote(noteId));
  } catch (readError) {
    console.error('passage link check failed', readError);
    return { kind: 'note', heading: passage.heading, reason: 'note-unreadable' };
  }
}

export interface CheckedPassageLinkTarget {
  /** Null without a passage. */
  target: PassageLinkTarget | null;
  /** False while a `section` target is only what the hit said. */
  isConfirmed: boolean;
  /** Confirms the target and resolves to it. Reads the note once per passage, again after a failed read. */
  confirmTarget: () => Promise<PassageLinkTarget | null>;
}

export function usePassageLinkTarget(noteId: string | null, passage: SearchHitPassage | null): CheckedPassageLinkTarget {
  // Keyed on the passage object: fresh results bring new objects, so they are checked again.
  const [confirmed, setConfirmed] = useState<{ passage: SearchHitPassage; target: PassageLinkTarget } | null>(null);
  const runningCheck = useRef<{ passage: SearchHitPassage; result: Promise<PassageLinkTarget> } | null>(null);

  const confirmTarget = useCallback(async () => {
    if (!passage || noteId === null) return null;
    const fromHit = passageLinkTargetFromHit(passage);
    if (fromHit.kind === 'note') return fromHit;
    if (runningCheck.current?.passage !== passage) {
      runningCheck.current = { passage, result: readPassageLinkTarget(noteId, passage) };
    }
    const check = runningCheck.current;
    const target = await check.result;
    if (runningCheck.current === check) {
      setConfirmed({ passage, target });
      // A failed read may be passing trouble, so the next hover, focus or press reads again.
      if (target.kind === 'note' && target.reason === 'note-unreadable') runningCheck.current = null;
    }
    return target;
  }, [noteId, passage]);

  const confirmedTarget = passage && confirmed?.passage === passage ? confirmed.target : null;
  const target = confirmedTarget ?? (passage ? passageLinkTargetFromHit(passage) : null);
  return { target, isConfirmed: confirmedTarget !== null || target?.kind === 'note', confirmTarget };
}
