// Why a built-in local model cannot run here, from the backend's LocalModelAvailability. A missing
// runtime outranks low RAM: no amount of memory helps a build that cannot run local models.

import type { LocalModelAvailability } from '../types';

const MEBIBYTES_PER_GIBIBYTE = 1024;

export const MODEL_NOT_IN_BUILD_MESSAGE = 'Not included in this build';

/** "5" for 5120 MiB, "2.5" for 2560 MiB: thresholds are set in half-GB steps. */
function formatRamGigabytes(ramMegabytes: number): string {
  const gigabytes = ramMegabytes / MEBIBYTES_PER_GIBIBYTE;
  return Number.isInteger(gigabytes) ? String(gigabytes) : gigabytes.toFixed(1);
}

/** The user-facing reason `modelId` is unavailable, or null when it can be downloaded and run.
 * Null too while availability is still loading, so nothing is disabled on a guess. */
export function modelUnavailableReason(
  availability: LocalModelAvailability | null | undefined,
  modelId: string,
): string | null {
  if (!availability) return null;
  if (!availability.onnx_compiled) return MODEL_NOT_IN_BUILD_MESSAGE;
  const model = availability.models.find((candidate) => candidate.model_id === modelId);
  if (model && !model.meets_ram_requirement) {
    return `Not available on this device (needs ${formatRamGigabytes(model.min_ram_mb)} GB RAM)`;
  }
  return null;
}
