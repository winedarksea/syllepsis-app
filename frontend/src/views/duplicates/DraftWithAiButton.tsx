// "Draft with AI" for the merge preview (decision 3): queues an AI unify job over the merge's
// notes and puts the drafted body in the editable body. The draft never overwrites the user's
// text silently: if the body differs from core's proposal when the draft arrives, the user is
// asked first, and the body it replaced stays one click away ("Restore previous body") until the
// next draft; restoring over edits made after the draft asks too. The backend job record is
// discarded once read or when the preview closes. An applied draft is ordinary edited text: like
// typing, it is mirrored into mergePreviewDraftStore (persisted per book) until commit or discard.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import type { LlmRouteStatus, MergeUnifyJobResult } from '../../types';
import type { MergeBodyControls } from './MergePreviewDialog';

/** Delay between `get_merge_unify_job` polls while the job is queued or running. */
export const MERGE_UNIFY_POLL_INTERVAL_MS = 1000;
export const REPLACE_EDITED_BODY_MESSAGE =
  'Replace your edited merged body with the AI draft? Your current text stays available under “Restore previous body”.';
const JOB_VANISHED_MESSAGE = 'The AI draft job was cleared before it finished. Try again.';
const TRUNCATED_DRAFT_NOTICE = 'The model stopped at its output limit, so the draft may be incomplete.';
const DECLINED_DRAFT_NOTICE = 'AI draft discarded; your text was kept.';
export const RESTORE_OVER_EDITS_MESSAGE =
  'Restore the previous body? The edits you made after the AI draft will be lost.';

type DraftPhase = 'idle' | 'running';

function isInFlight(job: MergeUnifyJobResult): boolean {
  return job.status === 'queued' || job.status === 'running';
}

function waitMilliseconds(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export function DraftWithAiButton({ controls }: { controls: MergeBodyControls }) {
  const { draft, editedBody, replaceEditedBody, busy } = controls;
  const [phase, setPhase] = useState<DraftPhase>('idle');
  const [route, setRoute] = useState<LlmRouteStatus | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  /** The body the last applied draft replaced, and that draft, so a restore can tell whether the
   * user has edited since. */
  const [previousBody, setPreviousBody] = useState<string | null>(null);
  const [appliedDraftBody, setAppliedDraftBody] = useState<string | null>(null);
  /** The job being polled; cleared when it settles. Read by Cancel and on unmount. */
  const jobIdRef = useRef<string | null>(null);
  /** Bumped by Cancel and unmount so a poll loop in flight drops its result. */
  const runGenerationRef = useRef(0);
  // The draft lands after the user may have kept typing, so the check reads the latest body.
  const editedBodyRef = useRef(editedBody);
  useEffect(() => { editedBodyRef.current = editedBody; }, [editedBody]);

  useEffect(() => {
    let active = true;
    api.llmRouteStatuses()
      .then((routes) => { if (active) setRoute(routes.find((candidate) => candidate.task === 'unify') ?? null); })
      .catch((routeError) => { if (active) setErrorMessage(String(routeError)); });
    return () => { active = false; };
  }, []);

  // Closing the preview stops the job and forgets its draft.
  useEffect(() => () => {
    runGenerationRef.current += 1;
    const jobId = jobIdRef.current;
    jobIdRef.current = null;
    if (jobId) api.discardMergeUnifyJob(jobId).catch(() => undefined);
  }, []);

  const applyDraft = useCallback(async (draftBody: string) => {
    const currentBody = editedBodyRef.current;
    if (currentBody === draftBody) return;
    const userEditedBody = currentBody !== draft.body;
    if (userEditedBody) {
      const confirmed = await requestConfirmation({ message: REPLACE_EDITED_BODY_MESSAGE, confirmLabel: 'Replace', destructive: true });
      if (!confirmed) {
        setNotice(DECLINED_DRAFT_NOTICE);
        return;
      }
    }
    setPreviousBody(currentBody);
    setAppliedDraftBody(draftBody);
    replaceEditedBody(draftBody);
  }, [draft.body, replaceEditedBody]);

  const startDraft = async () => {
    const generation = ++runGenerationRef.current;
    const isStale = () => generation !== runGenerationRef.current;
    setPhase('running');
    setErrorMessage(null);
    setNotice(null);
    try {
      let job = await api.enqueueMergeUnifyJob({
        target_note_id: draft.target_note_id,
        source_note_ids: draft.source_note_ids,
      });
      if (isStale()) {
        api.discardMergeUnifyJob(job.job_id).catch(() => undefined);
        return;
      }
      jobIdRef.current = job.job_id;
      while (isInFlight(job)) {
        await waitMilliseconds(MERGE_UNIFY_POLL_INTERVAL_MS);
        if (isStale()) return;
        const next: MergeUnifyJobResult | null = await api.getMergeUnifyJob(job.job_id);
        if (isStale()) return;
        if (!next) throw new Error(JOB_VANISHED_MESSAGE);
        job = next;
      }
      if (job.status === 'complete' && job.draft_body !== null) {
        await applyDraft(job.draft_body);
        if (job.truncated) setNotice(TRUNCATED_DRAFT_NOTICE);
      } else if (job.status === 'failed') {
        setErrorMessage(job.error ?? 'The AI draft failed.');
      }
    } catch (draftError) {
      if (!isStale()) setErrorMessage(draftError instanceof Error ? draftError.message : String(draftError));
    } finally {
      if (!isStale()) {
        if (jobIdRef.current) api.discardMergeUnifyJob(jobIdRef.current).catch(() => undefined);
        jobIdRef.current = null;
        setPhase('idle');
      }
    }
  };

  const cancelDraft = () => {
    runGenerationRef.current += 1;
    const jobId = jobIdRef.current;
    jobIdRef.current = null;
    setPhase('idle');
    if (jobId) api.discardMergeUnifyJob(jobId).catch((cancelError) => setErrorMessage(String(cancelError)));
  };

  const restorePreviousBody = async () => {
    if (previousBody === null) return;
    const editedSinceDraft = editedBodyRef.current !== appliedDraftBody;
    if (editedSinceDraft) {
      const confirmed = await requestConfirmation({ message: RESTORE_OVER_EDITS_MESSAGE, confirmLabel: 'Restore', destructive: true });
      if (!confirmed) return;
    }
    replaceEditedBody(previousBody);
    setPreviousBody(null);
    setAppliedDraftBody(null);
    setNotice(null);
  };

  const routeUnavailable = route !== null && !route.available;
  return (
    <div className="merge-preview-ai-actions">
      {phase === 'running' ? (
        <>
          <span className="merge-preview-muted" role="status">Drafting with AI…</span>
          <button type="button" className="picker-btn picker-btn-secondary" onClick={cancelDraft}>Cancel draft</button>
        </>
      ) : (
        <>
          {previousBody !== null && (
            <button type="button" className="picker-btn picker-btn-secondary" onClick={restorePreviousBody} disabled={busy}>
              Restore previous body
            </button>
          )}
          <button
            type="button"
            className="picker-btn picker-btn-secondary"
            onClick={() => void startDraft()}
            disabled={busy || routeUnavailable}
            title={routeUnavailable ? `No runnable model for AI drafts (${route.provider}/${route.model})` : undefined}
          >
            Draft with AI
          </button>
        </>
      )}
      {notice && <span className="merge-preview-muted" role="status">{notice}</span>}
      {errorMessage && <span className="editor-dialog-error" role="alert">{errorMessage}</span>}
    </div>
  );
}
