import { noteLinkMarkdown } from '../lib/noteLinks';
import { passageLinkTargetInLoadedNote } from '../lib/usePassageLinkTarget';
import type { NoteDto, SearchHit, SearchHitPassage } from '../types';
import { linkToHit } from './quickLookupLinks';

/** What "Insert passage at cursor" writes: the passage, then a paragraph linking to its section (or note). */
export function passageWithSourceLink(passageText: string, hit: SearchHit, passage: SearchHitPassage, note: NoteDto): string {
  const link = linkToHit(hit, passageLinkTargetInLoadedNote(passage, note), note.pin_locked);
  return `${passageText}\n\nFrom ${noteLinkMarkdown(link.linkText, link.noteId, link.headingSlug)}`;
}
