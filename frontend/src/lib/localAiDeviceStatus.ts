// Plain-language summaries of the Local AI worker's device state for the Stats and Settings views:
// what this device can do (its memory tier), what the worker is doing about it right now, and
// where a phone's background model download stands.

import type { LocalAiStatus } from '../types';

const BYTES_PER_MEBIBYTE = 1024 * 1024;
const MEBIBYTES_PER_GIBIBYTE = 1024;

function formatGigabytes(megabytes: number): string {
  return `${(megabytes / MEBIBYTES_PER_GIBIBYTE).toFixed(1)} GB`;
}

function embeddingModelFit(status: LocalAiStatus) {
  return status.model_availability.models.find((model) => model.model_id === status.embedding_model_id);
}

/** "Full", "Text only, while charging" etc., with the RAM that put the device there. */
export function describeDeviceTier(status: LocalAiStatus): { label: string; reason: string } {
  const profile = status.worker.runtime_profile;
  const deviceRam = status.model_availability.device_total_ram_mb;
  const ram = deviceRam === null ? 'unreported RAM' : `${formatGigabytes(deviceRam)} RAM`;
  const fit = embeddingModelFit(status);
  if (profile.tier === 'unsupported') {
    const floor = fit ? ` (needs ${formatGigabytes(fit.min_ram_mb)})` : '';
    return { label: 'Not available', reason: `${ram}${floor}` };
  }
  if (profile.tier === 'constrained') {
    const limits = [
      profile.embeds_images ? null : 'text only',
      profile.require_charging ? 'while charging' : null,
      profile.pause_while_app_hidden ? 'while the app is open' : null,
    ].filter((limit): limit is string => limit !== null);
    return { label: 'Limited', reason: `${ram}: ${limits.join(', ')}` };
  }
  return { label: 'Full', reason: ram };
}

/** One line for what is happening with background note embeddings right now. */
export function describeWorkerState(status: LocalAiStatus): string {
  const { worker, model_provisioning: provisioning } = status;
  if (provisioning.state === 'downloading') return 'Downloading the model';
  if (!status.embedding_model_cached) return 'Model not installed';
  if (worker.current_job) return 'Working';
  if (worker.waiting_for_free_memory) return 'Waiting for free memory';
  if (worker.note_block_reason) return worker.note_block_reason;
  if (worker.pending_note_jobs > 0) return 'Queued';
  return worker.embedding_model_loaded ? 'Idle, model loaded' : 'Idle, model unloaded';
}

/** The phone download's progress or wait, or null on desktop and once installed. */
export function describeModelProvisioning(status: LocalAiStatus): string | null {
  const provisioning = status.model_provisioning;
  switch (provisioning.state) {
    case 'downloading': {
      if (provisioning.bytes_total === 0) return 'Starting download';
      const percent = Math.floor((provisioning.bytes_done / provisioning.bytes_total) * 100);
      const doneMb = Math.round(provisioning.bytes_done / BYTES_PER_MEBIBYTE);
      const totalMb = Math.round(provisioning.bytes_total / BYTES_PER_MEBIBYTE);
      return `Downloading ${provisioning.file_name}: ${percent}% (${doneMb} of ${totalMb} MB)`;
    }
    case 'waiting':
      return `Download waiting: ${provisioning.reason}`;
    case 'failed':
      return `Download failed: ${provisioning.message}`;
    case 'turned_off':
      return 'Removed; download it again to use semantic search';
    default:
      return null;
  }
}

/** Phones provision the model themselves; only there can it be removed and re-fetched. */
export function deviceManagesModelDownload(status: LocalAiStatus): boolean {
  return status.model_provisioning.state !== 'not_applicable';
}

/** The device forces "pause on battery" (a constrained phone); the toggle shows it locked. */
export function chargingRequiredByDevice(status: LocalAiStatus | null): boolean {
  return status?.worker.runtime_profile.require_charging ?? false;
}
