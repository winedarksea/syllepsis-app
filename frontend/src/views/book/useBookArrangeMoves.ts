// State behind Arrange's Move up / Move down / Move…: a move is previewed first (the neighbour
// preview under the row), written on confirm, and offered back through an Undo toast. The toast's
// Undo works even after Book View has closed; it then only skips reloading the view.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { requestPlaceInBook } from '../../placement';
import { showErrorToast, showToast } from '../../lib/toastStore';
import type { RenderItem } from '../../types';
import type { PlacementPreview } from '../../types/placement';
import {
  buildArrangeSections, planAdjacentMove, recordNotePosition,
  type AdjacentSwap, type ArrangeDirection, type ArrangePlacementCandidate, type ArrangeSection,
} from './bookArrangeModel';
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
 *  the pair the placement moves, but the writer asked about this one. */
function previewForChosenNote(
  swap: AdjacentSwap, noteId: string, backendPreview: PlacementPreview, titleById: ReadonlyMap<string, string>,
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
    newly_following: [],
    shown_in_book_view: true,
    refusal_reason: null,
  };
}

function titlesById(sections: readonly ArrangeSection[]): Map<string, string> {
  return new Map(sections.flatMap((section) => section.notes.map((note) => [note.id, note.title] as const)));
}

export function useBookArrangeMoves(items: readonly RenderItem[], reloadBookView: () => Promise<RenderItem[] | null>) {
  const sections = useMemo(() => buildArrangeSections(items), [items]);
  const titleById = useMemo(() => titlesById(sections), [sections]);
  const [pendingMove, setPendingMove] = useState<PendingArrangeMove | null>(null);
  const [committing, setCommitting] = useState(false);
  const latestRequestSerialRef = useRef(0);
  // An Undo pressed after Book View closed must not reload a view that is gone.
  const reloadWhileMountedRef = useRef<(() => Promise<RenderItem[] | null>) | null>(reloadBookView);
  useEffect(() => {
    reloadWhileMountedRef.current = reloadBookView;
    return () => { reloadWhileMountedRef.current = null; };
  }, [reloadBookView]);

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
        preview: previewForChosenNote(swap, noteId, verified.preview, titleById),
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
    await reloadWhileMountedRef.current?.();
  }, []);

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
      const exact = reloaded === null || bookOrderMatches(buildArrangeSections(reloaded), swap.expectedOrder);
      showToast({
        kind: exact && result.warnings.length === 0 ? 'success' : 'info',
        message: exact ? `Moved “${title}” ${direction}.` : `Moved “${title}”, but other notes changed order too.`,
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
    const outcome = await requestPlaceInBook({ noteId, noteTitle: position?.title });
    if (outcome.kind === 'cancelled') return;
    await reloadWhileMountedRef.current?.();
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
  }, [cancelMove, reportUndo, sections]);

  return { sections, pendingMove, committing, requestMove, cancelMove, confirmMove, moveWithDialog };
}
