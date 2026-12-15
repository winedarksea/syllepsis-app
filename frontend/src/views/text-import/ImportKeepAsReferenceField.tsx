// The import's "Keep all as reference" box, with what Import will do written under it.

import { useId } from 'react';
import {
  importKeepsNotesAsReference, KEEP_AS_REFERENCE_NEEDS_NO_PLACEMENT_REASON, KEEP_AS_REFERENCE_OFFER,
  keepAsReferenceIsAvailable, keptOutsideManuscriptPreview,
} from './importKeepAsReference';
import type { PlacementMode } from './ImportControls';

interface ImportKeepAsReferenceFieldProps {
  keepAsReference: boolean;
  onChange: (keepAsReference: boolean) => void;
  placementMode: PlacementMode;
  /** Notes Import would save now; 0 without a preview. */
  noteCount: number;
  /** Set while the rest of a part-way import waits: the box is locked along with Placement, whose
   * reason (the element with this id, just above) covers both. */
  lockReasonId: string | undefined;
  disabled: boolean;
}

export function ImportKeepAsReferenceField({
  keepAsReference, onChange, placementMode, noteCount, lockReasonId, disabled,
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
          disabled={disabled || lockReasonId !== undefined || !available}
          aria-describedby={lockReasonId ? `${effectId} ${lockReasonId}` : effectId}
          onChange={(event) => onChange(event.target.checked)}
        />
        <span>Keep all as reference</span>
      </label>
      <p className="ti-source-choice-hint" id={effectId} role="status">{effect}</p>
    </div>
  );
}
