// The "place" side of the dialog: kind, target (note or heading), join, the optional suggested
// category, and the preview. Presentational; every change only edits the unconfirmed draft.

import { useId, type RefObject } from 'react';
import type { CategoryListing, PriorKind } from '../types';
import type { PlacementAnchor, PlacementPreview, PlacementTargetNote } from '../types/placement';
import { PlacementPreviewStrip } from './PlacementPreviewStrip';
import { PlacementTargetPicker } from './PlacementTargetPicker';
import {
  PLACEMENT_KIND_LABELS, PRIOR_KIND_LABELS, PRIOR_KIND_ORDER, type PlacementKind,
} from './placementDialogConfig';
import type { PlaceInBookDraftControls } from './usePlaceInBookDraft';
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
  filterInputRef: RefObject<HTMLInputElement | null>;
  kindSelectRef: RefObject<HTMLSelectElement | null>;
  disabled: boolean;
}

export function PlaceInBookForm({
  draftControls, anchors, targets, headingCategories, offeredCategoryHeading, previewState, noteTitle,
  filterInputRef, kindSelectRef, disabled,
}: PlaceInBookFormProps) {
  const fieldId = useId();
  const { draft } = draftControls;
  return (
    <div className="placement-form">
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

      {draft.kind === 'after_note' ? <>
        <PlacementTargetPicker
          anchors={anchors}
          targets={targets}
          selectedNoteId={draft.afterNoteId}
          onChoose={draftControls.chooseAfterNote}
          filterInputRef={filterInputRef}
          disabled={disabled}
        />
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
      </> : (
        <div className="placement-field">
          <label className="placement-field-label" htmlFor={`${fieldId}-heading`}>Heading</label>
          <select
            id={`${fieldId}-heading`}
            value={draft.category ?? ''}
            onChange={(event) => draftControls.chooseCategory(event.target.value || null)}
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

      {offeredCategoryHeading && (
        <label className="placement-checkbox">
          <input
            type="checkbox"
            checked={draft.addSuggestedCategory}
            onChange={(event) => draftControls.setAddSuggestedCategory(event.target.checked)}
            disabled={disabled}
          />
          Also add category <strong>{offeredCategoryHeading}</strong>
        </label>
      )}

      <PlacementPreviewStrip previewState={previewState} noteTitle={noteTitle} />
    </div>
  );
}
