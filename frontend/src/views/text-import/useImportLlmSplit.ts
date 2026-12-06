import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../lib/api';
import type {
  ImportLlmJobResult,
  LlmRouteStatus,
  TextImportLlmChunk,
} from '../../types';
import type { ChunkSide } from './LlmImportPanel';
import { pollImportLlmJobUntilDone } from './importLlmJobPolling';
import {
  acceptedLlmChunkSource,
  chunksWithPreviewPositions,
  keepChunkEntries,
  unchangedChunkIndices,
} from './llmChunkSource';
import type { EditableImportItem } from './previewItemKeys';

const PROMPT_OVERRIDE_KEY = 'syllepsis.import.promptOverride';
const DEFAULT_CHUNK_MAX_CHARS = 6000;
/** Re-chunking after a title/body edit waits for typing to pause instead of firing per keystroke. */
const RECHUNK_AFTER_EDIT_DEBOUNCE_MS = 400;

interface UseImportLlmSplitOptions {
  /** Current preview items; only accepted ones are chunked, as currently edited. */
  items: EditableImportItem[];
  /** Bumped by the view per applied preview; re-chunks even when the item count is unchanged. */
  previewGeneration: number;
  onError: (message: string) => void;
  /** Side/proposal choices count as preview edits (re-running the preview discards them). */
  onChoiceEdited: () => void;
}

/**
 * AI-assisted chunk splitting for the import preview: chunking, the sequential enqueue+poll run,
 * and the per-chunk side/proposal choices the commit assembly reads.
 */
export function useImportLlmSplit({ items, previewGeneration, onError, onChoiceEdited }: UseImportLlmSplitOptions) {
  const [enabled, setEnabled] = useState(false);
  const [routeStatuses, setRouteStatuses] = useState<LlmRouteStatus[]>([]);
  const [promptOverride, setPromptOverride] = useState(
    () => localStorage.getItem(PROMPT_OVERRIDE_KEY) ?? '',
  );
  const [chunkMaxChars, setChunkMaxChars] = useState(DEFAULT_CHUNK_MAX_CHARS);
  const [chunks, setChunks] = useState<TextImportLlmChunk[] | null>(null);
  /** The chunk-input key the current `chunks` were built from; null when there are none. */
  const [chunkedInputKey, setChunkedInputKey] = useState<string | null>(null);
  /** Mirrors `chunks` for the re-chunk callback, which compares old and new chunk texts. */
  const chunksRef = useRef<TextImportLlmChunk[] | null>(null);
  /** Bumped by "Retry" after a failed chunking; part of the attempt key so the request re-fires. */
  const [chunkingAttempt, setChunkingAttempt] = useState(0);
  /** The last chunking failure, tagged with its attempt key so it hides once input or attempt moves on. */
  const [chunkingFailure, setChunkingFailure] = useState<{ attemptKey: string; message: string } | null>(null);
  /** Mirrors `chunksAreStale` for the run loop, which must not send pre-edit or unticked text. */
  const chunksAreStaleRef = useRef(false);
  const [jobs, setJobs] = useState<Record<number, ImportLlmJobResult>>({});
  const [chunkSides, setChunkSides] = useState<Record<number, ChunkSide>>({});
  const [proposalChecks, setProposalChecks] = useState<Record<number, boolean[]>>({});
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const cancelRequestedRef = useRef(false);
  /** The chunk job being polled, so Cancel can stop it in the backend, not just skip the rest. */
  const inFlightJobIdRef = useRef<string | null>(null);
  /**
   * Bumped on every reset (new preview, removed item, source switch). A poll loop started under an
   * older generation drops its results and exits instead of writing them into the new preview.
   */
  const generationRef = useRef(0);

  useEffect(() => {
    api.llmRouteStatuses().then(setRouteStatuses).catch(console.error);
  }, []);

  useEffect(() => {
    localStorage.setItem(PROMPT_OVERRIDE_KEY, promptOverride);
  }, [promptOverride]);

  const routeStatus = useMemo(
    () => routeStatuses.find((route) => route.task === 'import_split'),
    [routeStatuses],
  );

  const reset = useCallback(() => {
    chunksRef.current = null;
    setChunks(null);
    setChunkedInputKey(null);
    setJobs({});
    setChunkSides({});
    setProposalChecks({});
    setRunning(false);
    setProgress(null);
    cancelRequestedRef.current = true;
    generationRef.current += 1;
    api.clearImportLlmJobs().catch(() => undefined);
  }, []);

  const chunkSource = useMemo(() => acceptedLlmChunkSource(items), [items]);
  const chunkInputKey = `${previewGeneration}|${chunkMaxChars}|${chunkSource.signature}`;
  const acceptedItemCount = chunkSource.backendItems.length;
  /** True while existing chunks lag behind an edit: commit waits so an AI choice made for the old
   * text can't override the edit. With no chunks yet, commit takes the plain items and need not wait. */
  const chunksAreStale = enabled && chunks !== null && chunkedInputKey !== chunkInputKey;
  useEffect(() => { chunksAreStaleRef.current = chunksAreStale; }, [chunksAreStale]);
  const chunkingAttemptKey = `${chunkInputKey}#${chunkingAttempt}`;
  const chunkingError = chunkingFailure?.attemptKey === chunkingAttemptKey ? chunkingFailure.message : null;
  const retryChunking = useCallback(() => setChunkingAttempt((attempt) => attempt + 1), []);

  /** Stop the chunk job in flight (local decode stops at once; a cloud reply is discarded). */
  const cancelInFlightJob = useCallback(() => {
    const jobId = inFlightJobIdRef.current;
    if (!jobId) return;
    api.cancelImportLlmJob(jobId).catch((e) => onError(String(e)));
  }, [onError]);

  /** Swap in fresh chunks, keeping AI results only for chunks whose text is unchanged. */
  const adoptChunks = useCallback((nextChunks: TextImportLlmChunk[], inputKey: string) => {
    const previousChunks = chunksRef.current;
    const keptIndices = unchangedChunkIndices(previousChunks, nextChunks);
    const droppedAnyChunk = (previousChunks ?? []).some((chunk) => !keptIndices.has(chunk.index));
    if (droppedAnyChunk) {
      // A run in progress would write results for text that no longer exists; stop it.
      // Completed unchanged chunks are kept, so "Run all" resumes with only the changed ones.
      cancelRequestedRef.current = true;
      cancelInFlightJob();
      generationRef.current += 1;
      setRunning(false);
      setProgress(null);
    }
    chunksRef.current = nextChunks;
    setChunks(nextChunks);
    setChunkedInputKey(inputKey);
    setJobs((current) => {
      const kept = keepChunkEntries(current, keptIndices);
      if (!droppedAnyChunk) return kept;
      // The cancelled run stops polling, so a kept chunk's queued/running entry would never
      // settle; show it as not run instead, and "Run all" picks it up again.
      return Object.fromEntries(
        Object.entries(kept).filter(([, job]) => job.status === 'complete' || job.status === 'failed'),
      ) as Record<number, ImportLlmJobResult>;
    });
    setChunkSides((current) => keepChunkEntries(current, keptIndices));
    setProposalChecks((current) => keepChunkEntries(current, keptIndices));
  }, [cancelInFlightJob]);

  useEffect(() => {
    if (!enabled || acceptedItemCount === 0) return;
    let cancelled = false;
    const { backendItems, fullPositions } = chunkSource;
    const requestChunks = () => {
      api
        .chunkTextImportForLlm(backendItems, chunkMaxChars)
        .then((subsetChunks) => {
          if (cancelled) return;
          adoptChunks(chunksWithPreviewPositions(subsetChunks, fullPositions), chunkInputKey);
        })
        .catch((e) => {
          if (!cancelled) setChunkingFailure({ attemptKey: chunkingAttemptKey, message: String(e) });
        });
    };
    // First chunking (enable, new preview) is immediate; edits to existing chunks wait for a pause.
    const debounceTimer = chunksRef.current
      ? setTimeout(requestChunks, RECHUNK_AFTER_EDIT_DEBOUNCE_MS)
      : null;
    if (!debounceTimer) requestChunks();
    return () => {
      cancelled = true;
      if (debounceTimer) clearTimeout(debounceTimer);
    };
    // chunkingAttemptKey (input key + retry count) covers everything the chunks depend on (accepted items' text, size, preview);
    // edits that don't change it (categories) must not re-chunk and drop AI results.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, chunkingAttemptKey]);

  const runChunkList = useCallback(async (chunkList: TextImportLlmChunk[]) => {
    if (chunkList.length === 0) return;
    const runGeneration = generationRef.current;
    const isGenerationStale = () => generationRef.current !== runGeneration;
    setRunning(true);
    cancelRequestedRef.current = false;
    try {
      for (let i = 0; i < chunkList.length; i += 1) {
        // Stale chunks hold pre-edit or unticked text; stop rather than send it to the model.
        if (cancelRequestedRef.current || isGenerationStale() || chunksAreStaleRef.current) break;
        const chunk = chunkList[i];
        setProgress(`chunk ${i + 1}/${chunkList.length}`);
        const enqueued = await api.enqueueImportLlmChunk({
          chunk_index: chunk.index,
          heading: chunk.heading ?? null,
          text: chunk.text,
          model_override: null,
          prompt_override: promptOverride.trim() ? promptOverride : null,
        });
        if (isGenerationStale()) break;
        inFlightJobIdRef.current = enqueued.job_id;
        // Cancel was pressed while this chunk was being enqueued.
        if (cancelRequestedRef.current) cancelInFlightJob();
        setJobs((current) => ({ ...current, [chunk.index]: enqueued }));
        const outcome = await pollImportLlmJobUntilDone({
          initialJob: enqueued,
          fetchJob: api.getImportLlmJob,
          isGenerationStale,
          onProgress: (next) => setJobs((current) => ({ ...current, [chunk.index]: next })),
        });
        inFlightJobIdRef.current = null;
        if (outcome.kind === 'stale') break;
        const finished = outcome.job;
        setJobs((current) => ({ ...current, [chunk.index]: finished }));
        if (finished.status === 'complete') {
          // A (re-)run is a new set of proposals: checks from an earlier run would point at
          // different proposals and leave new ones without a check, so start every one checked.
          setProposalChecks((current) => ({ ...current, [chunk.index]: finished.proposed.map(() => true) }));
        }
      }
    } catch (e) {
      if (!isGenerationStale()) onError(String(e));
    } finally {
      inFlightJobIdRef.current = null;
      // After a reset the running state was already cleared, and a newer run may own it now.
      if (!isGenerationStale()) {
        setRunning(false);
        setProgress(null);
      }
    }
  }, [cancelInFlightJob, onError, promptOverride]);

  const runAll = useCallback(() => {
    if (!chunks || chunksAreStale) return;
    const pending = chunks.filter((chunk) => jobs[chunk.index]?.status !== 'complete');
    void runChunkList(pending.length > 0 ? pending : chunks);
  }, [chunks, chunksAreStale, jobs, runChunkList]);

  const runChunk = useCallback((chunkIndex: number) => {
    if (chunksAreStale) return;
    const chunk = chunks?.find((c) => c.index === chunkIndex);
    if (chunk) void runChunkList([chunk]);
  }, [chunks, chunksAreStale, runChunkList]);

  const cancel = useCallback(() => {
    cancelRequestedRef.current = true;
    cancelInFlightJob();
  }, [cancelInFlightJob]);

  const setSide = useCallback((chunkIndex: number, side: ChunkSide) => {
    setChunkSides((current) => ({ ...current, [chunkIndex]: side }));
    onChoiceEdited();
  }, [onChoiceEdited]);

  const setProposalCheck = useCallback((chunkIndex: number, proposalIndex: number, checked: boolean) => {
    setProposalChecks((current) => {
      const jobProposals = jobs[chunkIndex]?.proposed ?? [];
      const checks = [...(current[chunkIndex] ?? jobProposals.map(() => true))];
      checks[proposalIndex] = checked;
      return { ...current, [chunkIndex]: checks };
    });
    onChoiceEdited();
  }, [jobs, onChoiceEdited]);

  const chunkByPosition = useMemo(() => {
    const map = new Map<number, TextImportLlmChunk>();
    chunks?.forEach((chunk) => chunk.item_indices.forEach((position) => map.set(position, chunk)));
    return map;
  }, [chunks]);

  return {
    enabled, setEnabled, routeStatus,
    promptOverride, setPromptOverride, chunkMaxChars, setChunkMaxChars,
    chunks, jobs, chunkSides, proposalChecks, chunkByPosition, chunksAreStale,
    chunkingError, retryChunking,
    running, progress,
    reset, runAll, runChunk, cancel, setSide, setProposalCheck,
  };
}
