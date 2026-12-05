import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../lib/api';
import type {
  ImportLlmJobResult,
  LlmRouteStatus,
  TextImportLlmChunk,
  TextImportPreviewItem,
} from '../../types';
import type { ChunkSide } from './LlmImportPanel';
import { pollImportLlmJobUntilDone } from './importLlmJobPolling';

const PROMPT_OVERRIDE_KEY = 'syllepsis.import.promptOverride';
const DEFAULT_CHUNK_MAX_CHARS = 6000;

interface UseImportLlmSplitOptions {
  /** Current preview items, UI fields stripped. */
  backendItems: TextImportPreviewItem[];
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
export function useImportLlmSplit({ backendItems, previewGeneration, onError, onChoiceEdited }: UseImportLlmSplitOptions) {
  const [enabled, setEnabled] = useState(false);
  const [routeStatuses, setRouteStatuses] = useState<LlmRouteStatus[]>([]);
  const [promptOverride, setPromptOverride] = useState(
    () => localStorage.getItem(PROMPT_OVERRIDE_KEY) ?? '',
  );
  const [chunkMaxChars, setChunkMaxChars] = useState(DEFAULT_CHUNK_MAX_CHARS);
  const [chunks, setChunks] = useState<TextImportLlmChunk[] | null>(null);
  const [jobs, setJobs] = useState<Record<number, ImportLlmJobResult>>({});
  const [chunkSides, setChunkSides] = useState<Record<number, ChunkSide>>({});
  const [proposalChecks, setProposalChecks] = useState<Record<number, boolean[]>>({});
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const cancelRequestedRef = useRef(false);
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
    setChunks(null);
    setJobs({});
    setChunkSides({});
    setProposalChecks({});
    setRunning(false);
    setProgress(null);
    cancelRequestedRef.current = true;
    generationRef.current += 1;
    api.clearImportLlmJobs().catch(() => undefined);
  }, []);

  const itemCount = backendItems.length;
  useEffect(() => {
    if (!enabled || itemCount === 0) return;
    let cancelled = false;
    api
      .chunkTextImportForLlm(backendItems, chunkMaxChars)
      .then((nextChunks) => {
        if (!cancelled) setChunks(nextChunks);
      })
      .catch((e) => onError(String(e)));
    return () => {
      cancelled = true;
    };
    // Re-chunk only when enabled, the size changes, the item count changes, or a new preview
    // lands — title/body edits keep positions stable and existing job results meaningful.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, chunkMaxChars, itemCount, previewGeneration]);

  const runChunkList = useCallback(async (chunkList: TextImportLlmChunk[]) => {
    if (chunkList.length === 0) return;
    const runGeneration = generationRef.current;
    const isGenerationStale = () => generationRef.current !== runGeneration;
    setRunning(true);
    cancelRequestedRef.current = false;
    try {
      for (let i = 0; i < chunkList.length; i += 1) {
        if (cancelRequestedRef.current || isGenerationStale()) break;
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
        setJobs((current) => ({ ...current, [chunk.index]: enqueued }));
        const outcome = await pollImportLlmJobUntilDone({
          initialJob: enqueued,
          fetchJob: api.getImportLlmJob,
          isGenerationStale,
          onProgress: (next) => setJobs((current) => ({ ...current, [chunk.index]: next })),
        });
        if (outcome.kind === 'stale') break;
        const finished = outcome.job;
        setJobs((current) => ({ ...current, [chunk.index]: finished }));
        if (finished.status === 'complete' && finished.proposed.length > 0) {
          setProposalChecks((current) =>
            current[chunk.index] ? current : { ...current, [chunk.index]: finished.proposed.map(() => true) },
          );
        }
      }
    } catch (e) {
      if (!isGenerationStale()) onError(String(e));
    } finally {
      // After a reset the running state was already cleared, and a newer run may own it now.
      if (!isGenerationStale()) {
        setRunning(false);
        setProgress(null);
      }
    }
  }, [onError, promptOverride]);

  const runAll = useCallback(() => {
    if (!chunks) return;
    const pending = chunks.filter((chunk) => jobs[chunk.index]?.status !== 'complete');
    void runChunkList(pending.length > 0 ? pending : chunks);
  }, [chunks, jobs, runChunkList]);

  const runChunk = useCallback((chunkIndex: number) => {
    const chunk = chunks?.find((c) => c.index === chunkIndex);
    if (chunk) void runChunkList([chunk]);
  }, [chunks, runChunkList]);

  const cancel = useCallback(() => {
    cancelRequestedRef.current = true;
  }, []);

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

  /**
   * Unchecks proposals that were already saved, so a retry after a partial commit does not save
   * them again. Does not count as a preview edit: the saved notes are the record of this choice.
   */
  const uncheckSavedProposals = useCallback((savedProposals: { chunkIndex: number; proposalIndex: number }[]) => {
    setProposalChecks((current) => {
      const next = { ...current };
      savedProposals.forEach(({ chunkIndex, proposalIndex }) => {
        const jobProposals = jobs[chunkIndex]?.proposed ?? [];
        const checks = [...(next[chunkIndex] ?? jobProposals.map(() => true))];
        checks[proposalIndex] = false;
        next[chunkIndex] = checks;
      });
      return next;
    });
  }, [jobs]);

  const chunkByPosition = useMemo(() => {
    const map = new Map<number, TextImportLlmChunk>();
    chunks?.forEach((chunk) => chunk.item_indices.forEach((position) => map.set(position, chunk)));
    return map;
  }, [chunks]);

  return {
    enabled, setEnabled, routeStatus,
    promptOverride, setPromptOverride, chunkMaxChars, setChunkMaxChars,
    chunks, jobs, chunkSides, proposalChecks, chunkByPosition,
    running, progress,
    reset, runAll, runChunk, cancel, setSide, setProposalCheck, uncheckSavedProposals,
  };
}
