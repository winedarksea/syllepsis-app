// Arrange's prose context: the sentences either side of a proposed position, read from the text
// Book View already loaded. Notes Book View does not show are not in `items`, so they are never
// quoted; a PIN-locked note is labelled, not quoted.

import { firstProseSentence, lastProseSentence } from '../../lib/proseSentences';
import type { NeighbourProseLookup } from '../../placement/neighbourProse';
import type { RenderItem } from '../../types';

export const NEIGHBOUR_WITHOUT_TEXT_LABELS = {
  locked: 'Locked note',
  empty: 'Empty note',
  noProse: 'No sentences to show',
} as const;

export function neighbourProseFromBook(items: readonly RenderItem[]): NeighbourProseLookup {
  return (noteId, edge) => {
    const note = items.find((item) => item.kind === 'note' && item.id === noteId);
    if (note?.kind !== 'note') return null;
    if (note.pin_locked) return { kind: 'no-text', label: NEIGHBOUR_WITHOUT_TEXT_LABELS.locked };
    // The same text Book View draws for the note.
    const content = note.body || note.summary;
    if (!content.trim()) return { kind: 'no-text', label: NEIGHBOUR_WITHOUT_TEXT_LABELS.empty };
    const sentence = edge === 'last-sentence' ? lastProseSentence(content) : firstProseSentence(content);
    return sentence
      ? { kind: 'sentence', text: sentence }
      : { kind: 'no-text', label: NEIGHBOUR_WITHOUT_TEXT_LABELS.noProse };
  };
}
