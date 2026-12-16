// The import's "Keep all as reference" switch, with what Import will do written under it.

import { SwitchRow } from '../../components/SwitchRow';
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
  /** Busy, or locked along with Placement (whose row says why) until the rest of an import is in. */
  disabled: boolean;
}

export function ImportKeepAsReferenceField({
  keepAsReference, onChange, placementMode, noteCount, disabled,
}: ImportKeepAsReferenceFieldProps) {
  const available = keepAsReferenceIsAvailable({ placementMode });
  // Off while unavailable, so the switch never claims what Import will not do.
  const checked = importKeepsNotesAsReference({ keepAsReference, placementMode });
  return (
    <SwitchRow
      label="Keep all as reference"
      description={!available ? KEEP_AS_REFERENCE_NEEDS_NO_PLACEMENT_REASON
        : checked ? keptOutsideManuscriptPreview(noteCount) : KEEP_AS_REFERENCE_OFFER}
      checked={checked}
      disabled={disabled || !available}
      onChange={onChange}
    />
  );
}
