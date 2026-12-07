// Settings hint under a local-model picker: why the chosen built-in model cannot run here.

import { modelUnavailableReason } from '../../lib/modelAvailability';
import type { LocalModelAvailability } from '../../types';

/** "Not included in this build" / "Not available on this device (needs X GB RAM)", or nothing. */
export function ModelUnavailableNotice({ availability, modelId }: {
  availability: LocalModelAvailability | null;
  modelId: string;
}) {
  const reason = modelUnavailableReason(availability, modelId);
  return reason ? <p className="sv-hint" role="note">{reason}</p> : null;
}
