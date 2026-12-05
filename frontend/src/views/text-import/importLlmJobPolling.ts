import type { ImportLlmJobResult } from '../../types';

/** Delay between `get_import_llm_job` polls while a chunk job is queued or running. */
export const IMPORT_LLM_POLL_INTERVAL_MS = 1000;

export const VANISHED_JOB_ERROR =
  'The AI job was cleared before it finished (the queue was reset). Run this chunk again.';

/**
 * How a poll loop ended:
 * - `settled`: the job reached `complete` or `failed`.
 * - `vanished`: the backend no longer knows the job (cleared queue, restart). Polling a missing
 *   job forever is what left Import disabled and Cancel dead, so this ends the loop.
 * - `stale`: the preview was reset/re-run while polling; the result belongs to an older preview
 *   and must not be written into the new one.
 */
export type ImportLlmPollOutcome =
  | { kind: 'settled'; job: ImportLlmJobResult }
  | { kind: 'vanished'; job: ImportLlmJobResult }
  | { kind: 'stale' };

export interface PollImportLlmJobOptions {
  initialJob: ImportLlmJobResult;
  fetchJob: (jobId: string) => Promise<ImportLlmJobResult | null>;
  /** True once the preview generation that started this job has been superseded. */
  isGenerationStale: () => boolean;
  /** Called with every fresh in-flight snapshot from the current generation. */
  onProgress: (job: ImportLlmJobResult) => void;
  wait?: (ms: number) => Promise<void>;
}

export function isImportLlmJobInFlight(job: ImportLlmJobResult): boolean {
  return job.status === 'queued' || job.status === 'running';
}

export async function pollImportLlmJobUntilDone({
  initialJob,
  fetchJob,
  isGenerationStale,
  onProgress,
  wait = sleepMilliseconds,
}: PollImportLlmJobOptions): Promise<ImportLlmPollOutcome> {
  let job = initialJob;
  while (isImportLlmJobInFlight(job)) {
    if (isGenerationStale()) return { kind: 'stale' };
    await wait(IMPORT_LLM_POLL_INTERVAL_MS);
    if (isGenerationStale()) return { kind: 'stale' };
    const next = await fetchJob(job.job_id);
    if (isGenerationStale()) return { kind: 'stale' };
    if (next === null) {
      return { kind: 'vanished', job: { ...job, status: 'failed', error: VANISHED_JOB_ERROR } };
    }
    job = next;
    if (isImportLlmJobInFlight(job)) onProgress(job);
  }
  return { kind: 'settled', job };
}

function sleepMilliseconds(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
