// The "place" side of the dialog. Decision first: once a target is chosen (or suggested) the
// preview leads and the location picker folds behind "Change location", so a phone opens on the
// answer rather than on a text field and its keyboard. Join and the suggested category stay
// separate controls in both states. Presentational; every change only edits the unconfirmed draft.

import { useId, type RefObject } from 'react';
import type { CategoryListing, PriorKind } from '../types';
import type { PlacementAnchor, PlacementPreview, PlacementTargetNote } from '../types/placement';
import type { NeighbourProse, NeighbourProseLookup } from './neighbourProse';
import { PlacementPreviewStrip } from './PlacementPreviewStrip';
import { PlacementTargetPicker } from './PlacementTargetPicker';
import {
  PLACEMENT_KIND_LABELS, PRIOR_KIND_LABELS, PRIOR_KIND_ORDER, type PlacementKind,
} from './placementDialogConfig';
import { placementTargetOfDraft, type PlaceInBookDraftControls } from './usePlaceInBookDraft';
import type { PreviewRequestState } from './usePlacementPreview';

const PLACEMENT_KINDS = Object.keys(PLACEMENT_KIND_LABELS) as PlacementKind[];

interface PlaceInBookFormProps {
  draftControls: PlaceInBookDraftControls;
  anchors: readonly PlacementAnchor[];
  targets: readonly PlacementTargetNote[] | null;
  headingCategories: readonly CategoryListing[];
  /** Heading text of the suggested category the checkbox offers; null hides the checkbox. */
  offeredCategoryHeading: string | null;
  previewState: PreviewRequestState<PlacementPreview>;
  noteTitle: string;
  neighbourProse?: NeighbourProseLookup;
  noteProse?: NeighbourProse | null;
  /** Note ids recently placed after, for the picker's "Recently used" group. */
  recentNoteIds: readonly string[];
  /** False folds kind and target behind "Change location"; only honoured once a target is set. */
  locationPickerShown: boolean;
  onOpenLocationPicker: () => void;
  /** A target was settled on (tap, Enter or a heading): fold back to the preview. */
  onLocationConfirmed: () => void;
  changeLocationButtonRef: RefObject<HTMLButtonElement | null>;
  filterInputRef: RefObject<HTMLInputElement | null>;
  kindSelectRef: RefObject<HTMLSelectElement | null>;
  disabled: boolean;
}

export function PlaceInBookForm(props: PlaceInBookFormProps) {
  const { draftControls, offeredCategoryHeading, previewState, noteTitle, disabled } = props;
  const fieldId = useId();
  const { draft } = draftControls;
  const joinField = draft.kind === 'after_note' && (
    <div className="placement-field">
      <label className="placement-field-label" htmlFor={`${fieldId}-join`}>Join</label>
      <select
        id={`${fieldId}-join`}
        value={draft.join}
        onChange={(event) => draftControls.setJoin(event.target.value as PriorKind)}
        disabled={disabled}
      >
        {PRIOR_KIND_ORDER.map((join) => <option key={join} value={join}>{PRIOR_KIND_LABELS[join]}</option>)}
      </select>
    </div>
  );
  const suggestedCategoryCheckbox = offeredCategoryHeading && (
    <label className="placement-checkbox">
      <input
        type="checkbox"
        checked={draft.addSuggestedCategory}
        onChange={(event) => draftControls.setAddSuggestedCategory(event.target.checked)}
        disabled={disabled}
      />
      Also add category <strong>{offeredCategoryHeading}</strong>
    </label>
  );
  const targetChosen = placementTargetOfDraft(draft) !== null;
  const decisionLayout = targetChosen && !props.locationPickerShown;
  const previewStrip = (
    <PlacementPreviewStrip
      previewState={previewState}
      noteTitle={noteTitle}
      neighbourProse={props.neighbourProse}
      noteProse={props.noteProse}
      keepInViewWhenKeyboardOpens={decisionLayout}
    />
  );

  if (decisionLayout) {
    return (
      <div className="placement-form placement-form--decision">
        {previewStrip}
        <button
          type="button"
          ref={props.changeLocationButtonRef}
          className="btn btn--sm placement-change-location"
          onClick={props.onOpenLocationPicker}
          disabled={disabled}
        >
          Change location
        </button>
        {joinField}
        {suggestedCategoryCheckbox}
      </div>
    );
  }

  return (
    <div className="placement-form">
      <PlacementLocationFields {...props} fieldId={fieldId} />
      {joinField}
      {suggestedCategoryCheckbox}
      {targetChosen && (
        <button type="button" className="btn btn--ghost btn--sm placement-mode-switch" onClick={props.onLocationConfirmed} disabled={disabled}>
          Use this location
        </button>
      )}
      {previewStrip}
    </div>
  );
}

/** Kind, then the note picker or the heading select: the part "Change location" reveals. */
function PlacementLocationFields({
  draftControls, anchors, recentNoteIds, targets, headingCategories, filterInputRef, kindSelectRef,
  onLocationConfirmed, disabled, fieldId,
}: PlaceInBookFormProps & { fieldId: string }) {
  const { draft } = draftControls;
  return (
    <>
      <div className="placement-field">
        <label className="placement-field-label" htmlFor={`${fieldId}-kind`}>Place</label>
        <select
          id={`${fieldId}-kind`}
          ref={kindSelectRef}
          value={draft.kind}
          onChange={(event) => draftControls.setKind(event.target.value as PlacementKind)}
          disabled={disabled}
        >
          {PLACEMENT_KINDS.map((kind) => <option key={kind} value={kind}>{PLACEMENT_KIND_LABELS[kind]}</option>)}
        </select>
      </div>

      {draft.kind === 'after_note' ? (
        <PlacementTargetPicker
          anchors={anchors}
          recentNoteIds={recentNoteIds}
          targets={targets}
          selectedNoteId={draft.afterNoteId}
          onChoose={draftControls.chooseAfterNote}
          onConfirm={onLocationConfirmed}
          filterInputRef={filterInputRef}
          disabled={disabled}
        />
      ) : (
        <div className="placement-field">
          <label className="placement-field-label" htmlFor={`${fieldId}-heading`}>Heading</label>
          <select
            id={`${fieldId}-heading`}
            value={draft.category ?? ''}
            onChange={(event) => {
              const category = event.target.value || null;
              draftControls.chooseCategory(category);
              if (category) onLocationConfirmed();
            }}
            disabled={disabled}
          >
            <option value="">Choose a heading…</option>
            {headingCategories.map((category) => (
              <option key={category.name} value={category.name}>{category.long_name || category.name}</option>
            ))}
          </select>
          {headingCategories.length === 0 && (
            <p className="placement-hint">The book has no categories yet. Add one to a note first.</p>
          )}
        </div>
      )}
    </>
  );
}
