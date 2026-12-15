// State behind Arrange's Move up / Move down / Move…: a move is previewed first (the neighbour
// preview under the row), written on confirm, and offered back through an Undo toast. The toast's
// Undo outlives this panel (Done, or leaving Book View), so it reloads through Book View's own
// reload, which itself skips the read once Book View has closed.

import { useCallback, useMemo, useRef, useState } from 'react';
import { requestPlaceInBook } from '../../placement';
import { showErrorToast, showToast } from '../../lib/toastStore';
import type { RenderItem } from '../../types';
import type { PlacementPreview } from '../../types/placement';
import {
  buildArrangeSections, planAdjacentMove, recordNotePosition,
  type AdjacentSwap, type ArrangeDirection, type ArrangePlacementCandidate, type ArrangeSection,
} from './bookArrangeModel';
import { neighbourProseFromBook } from './bookNeighbourProse';
import {
  ARRANGE_MESSAGES, bookOrderMatches, findVerifiedPlacement, undoAdjacentSwap, undoRecordedMove,
  writeArrangePlacement, type ArrangeUndoOutcome,
} from './bookArrangeMoves';

export type PendingArrangeMove =
  | { status: 'checking'; noteId: string; direction: ArrangeDirection }
  | {
    status: 'ready'; noteId: string; direction: ArrangeDirection;
    swap: AdjacentSwap; candidate: ArrangePlacementCandidate;
    /** Where the chosen note will sit: its new neighbours, as the verified preview showed them. */
    preview: PlacementPreview;
  }
  | { status: 'refused'; noteId: string; direction: ArrangeDirection; reason: string };

/** The verified preview told from the chosen note's side: the backend previewed whichever note of
 *  the pair the placement moves, but the writer asked about this one. Who newly follows is only
 *  named when the backend previewed the chosen note itself; otherwise its list is about the other
 *  note, and `previewMatchesCandidate` already allowed nothing there beyond the next note. */
function previewForChosenNote(
  swap: AdjacentSwap, noteId: string, verifiedCandidate: ArrangePlacementCandidate,
  backendPreview: PlacementPreview, titleById: ReadonlyMap<string, string>,
): PlacementPreview {
  const index = swap.expectedOrder.indexOf(noteId);
  const refAt = (position: number) => {
    const id = swap.expectedOrder[position];
    return id === undefined ? null : { id, title: titleById.get(id) ?? '' };
  };
  return {
    previous: refAt(index - 1),
    next: refAt(index + 1),
    chapter_path: backendPreview.chapter_path,
    newly_following: verifiedCandidate.noteId === noteId ? backendPreview.newly_following : [],
    shown_in_book_view: true,
    refusal_reason: null,
  };
}

type MovedOrderCheck = 'exact' | 'other-notes-moved' | 'unchecked';

/** A failed re-read must not pass for an exact move: the writer is told the order was not checked. */
function arrangeMoveResultMessage(title: string, direction: ArrangeDirection, orderCheck: MovedOrderCheck): string {
  if (orderCheck === 'exact') return `Moved “${title}” ${direction}.`;
  if (orderCheck === 'other-notes-moved') return `Moved “${title}”, but other notes changed order too.`;
  return `Moved “${title}” ${direction}, but the book could not be read back to check the new order.`;
}

function titlesById(sections: readonly ArrangeSection[]): Map<string, string> {
  return new Map(sections.flatMap((section) => section.notes.map((note) => [note.id, note.title] as const)));
}

/** `reloadBookView` must belong to Book View, not to the Arrange panel: the Undo toast calls it
 *  after the panel is gone, and it must still refresh a Book View that is open. */
export function useBookArrangeMoves(items: readonly RenderItem[], reloadBookView: () => Promise<RenderItem[] | null>) {
  const sections = useMemo(() => buildArrangeSections(items), [items]);
  const titleById = useMemo(() => titlesById(sections), [sections]);
  const neighbourProse = useMemo(() => neighbourProseFromBook(items), [items]);
  const [pendingMove, setPendingMove] = useState<PendingArrangeMove | null>(null);
  const [committing, setCommitting] = useState(false);
  const latestRequestSerialRef = useRef(0);

  const requestMove = useCallback(async (noteId: string, direction: ArrangeDirection) => {
    const swap = planAdjacentMove(sections, noteId, direction);
    if (!swap) return;
    const requestSerial = ++latestRequestSerialRef.current;
    setPendingMove({ status: 'checking', noteId, direction });
    const verified = await findVerifiedPlacement(swap.candidates, ARRANGE_MESSAGES.noSingleStepMove);
    if (requestSerial !== latestRequestSerialRef.current) return;
    setPendingMove(verified.kind === 'refused'
      ? { status: 'refused', noteId, direction, reason: verified.reason }
      : {
        status: 'ready', noteId, direction, swap, candidate: verified.candidate,
        preview: previewForChosenNote(swap, noteId, verified.candidate, verified.preview, titleById),
      });
  }, [sections, titleById]);

  const cancelMove = useCallback(() => {
    latestRequestSerialRef.current += 1;
    setPendingMove(null);
  }, []);

  const reportUndo = useCallback(async (undo: () => Promise<ArrangeUndoOutcome>) => {
    try {
      const outcome = await undo();
      if (outcome.kind === 'undone') showToast({ kind: 'success', message: ARRANGE_MESSAGES.undone });
      else showToast({ kind: 'error', message: outcome.reason });
    } catch (error) {
      showErrorToast(error, 'Could not undo the move');
    }
    await reloadBookView();
  }, [reloadBookView]);

  const confirmMove = useCallback(async () => {
    if (pendingMove?.status !== 'ready' || committing) return;
    const { swap, candidate, noteId, direction } = pendingMove;
    const title = titleById.get(noteId) ?? '';
    setCommitting(true);
    try {
      // The preview may be minutes old: check it again right before writing.
      const stillVerified = await findVerifiedPlacement([candidate], ARRANGE_MESSAGES.noSingleStepMove);
      if (stillVerified.kind === 'refused') {
        setPendingMove({ status: 'refused', noteId, direction, reason: stillVerified.reason });
        return;
      }
      const result = await writeArrangePlacement(candidate);
      setPendingMove(null);
      const reloaded = await reloadBookView();
      const orderCheck = reloaded === null ? 'unchecked'
        : bookOrderMatches(buildArrangeSections(reloaded), swap.expectedOrder) ? 'exact' : 'other-notes-moved';
      showToast({
        kind: orderCheck === 'exact' && result.warnings.length === 0 ? 'success' : 'info',
        message: arrangeMoveResultMessage(title, direction, orderCheck),
        detail: result.warnings.length > 0 ? result.warnings.join('\n') : undefined,
        action: {
          label: 'Undo',
          accessibleLabel: `Undo: move “${title}” back`,
          onAction: () => { void reportUndo(() => undoAdjacentSwap(swap)); },
        },
      });
    } catch (error) {
      showErrorToast(error, 'Could not move the note');
      await reloadBookView();
    } finally {
      setCommitting(false);
    }
  }, [committing, pendingMove, reloadBookView, reportUndo, titleById]);

  /** Move… opens the Place in book dialog; Undo puts the note back between its old neighbours. */
  const moveWithDialog = useCallback(async (noteId: string) => {
    cancelMove();
    const position = recordNotePosition(sections, noteId);
    const outcome = await requestPlaceInBook({ noteId, noteTitle: position?.title, neighbourProse });
    if (outcome.kind === 'cancelled') return;
    await reloadBookView();
    if (outcome.kind !== 'placed' || !position || position.candidates.length === 0) return;
    showToast({
      kind: 'success',
      message: `Moved “${position.title}”.`,
      action: {
        label: 'Undo',
        accessibleLabel: `Undo: move “${position.title}” back`,
        onAction: () => { void reportUndo(() => undoRecordedMove(position)); },
      },
    });
  }, [cancelMove, neighbourProse, reloadBookView, reportUndo, sections]);

  return { sections, neighbourProse, pendingMove, committing, requestMove, cancelMove, confirmMove, moveWithDialog };
}
