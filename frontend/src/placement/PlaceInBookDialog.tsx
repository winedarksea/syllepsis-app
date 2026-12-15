// "Place in book" / "Move in book" / "Remove from book" for one note. Every control only edits an
// unconfirmed draft and asks for read-only previews; the book changes once, when the writer
// presses the primary button. Errors stay inline and keep the dialog open. On phones it is a
// bottom sheet sized to the visible viewport, and it leads with the preview when it has a target
// (usePlacementLocationDisclosure).

import { useEffect, useMemo, useRef, useState } from 'react';
import { Dialog } from '../components/Dialog';
import { noteOutsideBookLabel } from '../lib/noteBookStanding';
import { categoriesForPickers } from '../lib/categoryVisibility';
import { describeError } from '../lib/describeError';
import { placementApi } from '../lib/placementApi';
import { useStore } from '../lib/store';
import { showErrorToast, showToast } from '../lib/toastStore';
import { displayTitle } from '../lib/utils';
import type { NoteRemoval, NoteRemovalPreview, PlaceNoteResult, PlacementPreview, RemovalScope } from '../types/placement';
import { PlaceInBookForm } from './PlaceInBookForm';
import { RemoveFromBookPanel } from './RemoveFromBookPanel';
import { commitNotePlacement, commitNoteRemoval } from './commitPlacement';
import type { PlaceInBookMode, PlaceInBookOutcome, PlaceInBookRequest } from './placeInBookTypes';
import { noteIsInBook, usePlacementDialogData } from './usePlacementDialogData';
import {
  addCategoryOfDraft, offeredSuggestedCategory, placementTargetOfDraft, usePlaceInBookDraft,
} from './usePlaceInBookDraft';
import { useDebouncedLatestPreview } from './usePlacementPreview';
import { usePlacementLocationDisclosure } from './usePlacementLocationDisclosure';
import { recentPlacementTargetIds, rememberPlacementTarget } from './recentPlacementTargets';
import './PlaceInBookDialog.css';

const DEFAULT_REMOVAL_SCOPE: RemovalScope = 'only_this_note';
const FALLBACK_NOTE_TITLE = 'This note';

interface PlaceInBookDialogProps {
  request: PlaceInBookRequest;
  onSettle: (outcome: PlaceInBookOutcome) => void;
  /** True when the write starts, false if it failed and the dialog is editable again. */
  onCommittingChange: (committing: boolean) => void;
}

function reportPlacementWarnings(result: PlaceNoteResult) {
  if (result.warnings.length === 0) return;
  showToast({
    kind: 'error',
    message: 'Placed, but some notes that followed could not move.',
    detail: result.warnings.join('\n'),
  });
}

function reportRemovalWarnings(result: NoteRemoval) {
  if (result.warnings.length === 0) return;
  showToast({
    kind: 'error',
    message: 'Some notes could not be taken out of the book.',
    detail: result.warnings.join('\n'),
  });
}

export function PlaceInBookDialog({ request, onSettle, onCommittingChange }: PlaceInBookDialogProps) {
  const { noteId, suggestion, editorSession } = request;
  const data = usePlacementDialogData(noteId);
  const note = data.status === 'ready' ? data.note : null;
  const inBook = note ? noteIsInBook(note) : false;

  const allCategories = useStore((state) => state.categories);
  const headingCategories = useMemo(() => categoriesForPickers(allCategories), [allCategories]);
  const headingCategoryNames = useMemo(() => headingCategories.map((category) => category.name), [headingCategories]);
  const draftControls = usePlaceInBookDraft(suggestion, headingCategoryNames);
  const { draft } = draftControls;

  const [requestedMode, setRequestedMode] = useState<PlaceInBookMode>(request.initialMode ?? 'place');
  // Removal only applies to a note in the book: a note found not to be in it shows the place form.
  const mode: PlaceInBookMode = requestedMode === 'remove' && (note === null || inBook) ? 'remove' : 'place';
  const [removalScope, setRemovalScope] = useState<RemovalScope>(DEFAULT_REMOVAL_SCOPE);
  const [busy, setBusy] = useState(false);
  const [commitError, setCommitError] = useState<string | null>(null);
  const [opensWithTarget] = useState(() => placementTargetOfDraft(draft) !== null);
  const locationDisclosure = usePlacementLocationDisclosure(opensWithTarget);
  const { changeLocationButtonRef, kindSelectRef } = locationDisclosure;
  const [recentNoteIds] = useState(recentPlacementTargetIds);
  const removalScopeRef = useRef<HTMLInputElement>(null);
  const focusAfterModeSwitchRef = useRef(false);
  const commitInFlightRef = useRef(false);

  const offeredCategory = offeredSuggestedCategory(suggestion, note);
  const offeredCategoryHeading = offeredCategory ? (suggestion?.category?.heading || offeredCategory) : null;
  const placementTarget = placementTargetOfDraft(draft);
  const addCategory = addCategoryOfDraft(draft, offeredCategory);

  const placementPreviewKey = mode === 'place' && placementTarget && note
    ? JSON.stringify({ placementTarget, addCategory })
    : null;
  const placementPreview = useDebouncedLatestPreview<PlacementPreview>(
    placementPreviewKey,
    () => placementApi.previewNotePlacement(noteId, placementTarget!, addCategory),
  );
  const removalPreview = useDebouncedLatestPreview<NoteRemovalPreview>(
    mode === 'remove' && note ? removalScope : null,
    () => placementApi.previewNoteRemoval(noteId, removalScope),
  );

  const noteTitle = note ? displayTitle(note.title, note.summary, note.body) : request.noteTitle || FALLBACK_NOTE_TITLE;
  const placeActionLabel = inBook ? 'Move in book' : 'Place in book';
  const title = mode === 'remove' ? 'Remove from book' : placeActionLabel;
  const activePreview = mode === 'remove' ? removalPreview : placementPreview;
  const previewAllowsCommit = activePreview.status === 'ready' && !activePreview.preview.refusal_reason;
  const canCommit = !busy && data.status === 'ready' && previewAllowsCommit;

  const cancel = () => {
    if (!busy) onSettle({ kind: 'cancelled' });
  };

  // Only the write decides between "keep the dialog open with an error" and "settle". Once it
  // succeeded, nothing (a throwing onPlaced included) may re-enable a second write. No timeout:
  // a tauri invoke always settles, so `busy` cannot stick.
  const runCommit = async <Outcome extends PlaceInBookOutcome>(
    write: () => Promise<Outcome>,
    afterSuccess: (outcome: Outcome) => void,
  ) => {
    if (commitInFlightRef.current) return;
    commitInFlightRef.current = true;
    setBusy(true);
    setCommitError(null);
    onCommittingChange(true);
    let outcome: Outcome;
    try {
      outcome = await write();
    } catch (error) {
      commitInFlightRef.current = false;
      onCommittingChange(false);
      setCommitError(describeError(error).summary);
      setBusy(false);
      return;
    }
    try {
      afterSuccess(outcome);
    } catch (error) {
      console.error('Place in book follow-up failed', error);
      showErrorToast(error, 'Saved, but a follow-up step failed');
    }
    onSettle(outcome);
  };

  const place = (andNext: boolean) => {
    if (!canCommit || !placementTarget) return;
    void runCommit(
      async () => {
        const result = await commitNotePlacement({ noteId, target: placementTarget, addCategory, editorSession });
        return { kind: 'placed', result, andNext } as const;
      },
      ({ result }) => {
        if (placementTarget.kind === 'after_note') rememberPlacementTarget(placementTarget.after_id);
        reportPlacementWarnings(result);
        request.onPlaced?.(result);
      },
    );
  };

  const remove = () => {
    if (!canCommit) return;
    void runCommit(
      async () => ({ kind: 'removed', result: await commitNoteRemoval({ noteId, scope: removalScope, editorSession }) } as const),
      ({ result }) => reportRemovalWarnings(result),
    );
  };

  const switchMode = (nextMode: PlaceInBookMode) => {
    setCommitError(null);
    focusAfterModeSwitchRef.current = true;
    setRequestedMode(nextMode);
  };

  // The button that switched modes disappears; put focus on the new mode's first control.
  useEffect(() => {
    if (!focusAfterModeSwitchRef.current) return;
    focusAfterModeSwitchRef.current = false;
    // Never the filter: on a phone that would raise the keyboard over the preview.
    const firstControl = mode === 'remove' ? removalScopeRef.current : (changeLocationButtonRef.current ?? kindSelectRef.current);
    firstControl?.focus();
  }, [mode, changeLocationButtonRef, kindSelectRef]);

  const actions = mode === 'remove' ? <>
    <button type="button" className="btn" onClick={cancel} disabled={busy}>Cancel</button>
    <button type="button" className="btn btn--danger btn--primary" onClick={remove} disabled={!canCommit}>
      {busy ? 'Removing…' : 'Remove from book'}
    </button>
  </> : <>
    <button type="button" className="btn" onClick={cancel} disabled={busy}>Cancel</button>
    {request.offerPlaceAndNext && (
      <button type="button" className="btn" onClick={() => place(true)} disabled={!canCommit}>
        {inBook ? 'Move and next' : 'Place and next'}
      </button>
    )}
    <button type="button" className="btn btn--primary" onClick={() => place(false)} disabled={!canCommit}>
      {busy ? 'Saving…' : placeActionLabel}
    </button>
  </>;

  return (
    <Dialog
      open
      onClose={cancel}
      dismissible={!busy}
      title={title}
      size="lg"
      sheet
      className="place-in-book-dialog"
      {...locationDisclosure.initialFocus}
      actions={actions}
    >
      <p className="placement-note-name">{noteTitle}{note && <span className="placement-hint"> · {inBook ? 'In book' : noteOutsideBookLabel(note)}</span>}</p>
      {data.status === 'failed'
        ? <p className="placement-error" role="alert">Could not load the note: {data.message}</p>
        : mode === 'remove' ? <>
        <RemoveFromBookPanel
          scope={removalScope}
          onScopeChange={setRemovalScope}
          previewState={removalPreview}
          firstControlRef={removalScopeRef}
          disabled={busy}
        />
        <button type="button" className="btn btn--ghost btn--sm placement-mode-switch" onClick={() => switchMode('place')} disabled={busy}>
          Back to Move in book
        </button>
      </> : <>
        <PlaceInBookForm
          draftControls={draftControls}
          anchors={suggestion?.anchors ?? []}
          targets={data.status === 'ready' ? data.targets : null}
          headingCategories={headingCategories}
          offeredCategoryHeading={offeredCategoryHeading}
          previewState={placementPreview}
          noteTitle={noteTitle}
          neighbourProse={request.neighbourProse}
          noteProse={request.neighbourProse?.(noteId, 'first-sentence')}
          recentNoteIds={recentNoteIds}
          locationPickerShown={locationDisclosure.locationPickerOpen}
          onOpenLocationPicker={locationDisclosure.openLocationPicker}
          onLocationConfirmed={locationDisclosure.confirmLocation}
          changeLocationButtonRef={changeLocationButtonRef}
          filterInputRef={locationDisclosure.filterInputRef}
          kindSelectRef={kindSelectRef}
          disabled={busy}
        />
        {inBook && (
          <button type="button" className="btn btn--ghost btn--sm placement-mode-switch" onClick={() => switchMode('remove')} disabled={busy}>
            Remove from book…
          </button>
        )}
      </>}
      {commitError && <p className="placement-error" role="alert">{commitError}</p>}
    </Dialog>
  );
}
