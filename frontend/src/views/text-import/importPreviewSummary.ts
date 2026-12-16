// The preview's one-line account of what Import will do: how many notes, where they go, and how
// many may already be in the book.

import { noteCountText } from '../../lib/noteCountText';
import type { ImportDraft } from './importDraftStash';
import { importKeepsNotesAsReference } from './importKeepAsReference';

export interface ImportPreviewSummaryInput {
  readyCount: number;
  detectedSectionCount: number;
  /** Preview items whose text matches a note already in the book. */
  possibleRepeatCount: number;
  destination: Pick<ImportDraft, 'placementMode' | 'placementCategory' | 'keepAsReference'>;
  /** The title of the note an "After a note" import follows; null until one is chosen. */
  previousNoteTitle: string | null;
}

function destinationSentence({ destination, detectedSectionCount, previousNoteTitle }: ImportPreviewSummaryInput): string {
  if (importKeepsNotesAsReference(destination)) return 'They stay outside the manuscript.';
  if (destination.placementMode === 'category') {
    return destination.placementCategory ? `They go to the start of #${destination.placementCategory}.` : 'Choose their category.';
  }
  if (destination.placementMode === 'after_note') {
    return previousNoteTitle === null ? 'Choose the note they follow.' : `They go right after “${previousNoteTitle}”.`;
  }
  return detectedSectionCount > 0
    ? 'Text under a heading follows its section; the rest waits in the Notebox.'
    : 'They wait in the Notebox for review.';
}

export function importPreviewSummary(input: ImportPreviewSummaryInput): string {
  const { readyCount, detectedSectionCount, possibleRepeatCount } = input;
  return [
    `${noteCountText(readyCount)} ready.`,
    `${detectedSectionCount} detected section${detectedSectionCount === 1 ? '' : 's'}.`,
    readyCount > 0 && destinationSentence(input),
    possibleRepeatCount > 0 && `${noteCountText(possibleRepeatCount)} may already be in the book.`,
  ].filter(Boolean).join(' ');
}
