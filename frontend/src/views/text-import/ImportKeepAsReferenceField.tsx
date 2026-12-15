// The import's "Keep all as reference" box, with what Import will do written under it.

import { useId } from 'react';
import {
  importKeepsNotesAsReference, KEEP_AS_REFERENCE_NEEDS_NO_PLACEMENT_REASON, KEEP_AS_REFERENCE_OFFER,
  keepAsReferenceIsAvailable, keptOutsideManuscriptPreview,
} from './importKeepAsReference';
import { SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON } from './importSourceChoice';
import type { PlacementMode } from './ImportControls';

interface ImportKeepAsReferenceFieldProps {
  keepAsReference: boolean;
  onChange: (keepAsReference: boolean) => void;
  placementMode: PlacementMode;
  /** Notes Import would save now; 0 without a preview. */
  noteCount: number;
  /** The rest of a part-way import waits: it must land where the saved notes did. */
  lockedForRetry: boolean;
  disabled: boolean;
}

export function ImportKeepAsReferenceField({
  keepAsReference, onChange, placementMode, noteCount, lockedForRetry, disabled,
}: ImportKeepAsReferenceFieldProps) {
  const effectId = useId();
  const available = keepAsReferenceIsAvailable({ placementMode });
  // Unticked while unavailable, so the box never claims what Import will not do.
  const checked = importKeepsNotesAsReference({ keepAsReference, placementMode });
  const effect = !available
    ? KEEP_AS_REFERENCE_NEEDS_NO_PLACEMENT_REASON
    : checked ? keptOutsideManuscriptPreview(noteCount) : KEEP_AS_REFERENCE_OFFER;
  return (
    <div className="ti-source-choice">
      <label className="ti-toggle">
        <input
          type="checkbox"
          checked={checked}
          disabled={disabled || lockedForRetry || !available}
          aria-describedby={effectId}
          onChange={(event) => onChange(event.target.checked)}
        />
        <span>Keep all as reference</span>
      </label>
      <p className="ti-source-choice-hint" id={effectId} role="status">{effect}</p>
      {available && lockedForRetry && <p className="ti-source-choice-hint">{SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON}</p>}
    </div>
  );
}
