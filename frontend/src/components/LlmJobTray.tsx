import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { formatRelativeTime } from '../lib/formatDate';
import { useStore } from '../lib/store';
import type { QueuedLlmJobResult } from '../types';
import { Icon } from './Icon';

function taskLabel(task: string): string {
  return task.replaceAll('_', ' ');
}

const TRAY_POLL_INTERVAL_MS = 2500;
const HISTORY_POLL_INTERVAL_MS = 3000;

// Only a queued/running job can still change on its own; anything else is settled until the user
// acts. Polling is gated on this so an idle app stops waking the backend (and the device radio).
function isJobInFlight(job: QueuedLlmJobResult): boolean {
  return job.status === 'queued' || job.status === 'running';
}

function hasJobStillInFlight(jobs: QueuedLlmJobResult[]): boolean {
  return jobs.some(isJobInFlight);
}

const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

const ULID_TIMESTAMP_CHARS = 10;

function relativeTime(jobId: string): string {
  // Job IDs are ULIDs: the first 10 chars encode a 48-bit ms timestamp in Crockford base-32.
  let createdAtMilliseconds = 0;
  for (const c of jobId.slice(0, ULID_TIMESTAMP_CHARS).toUpperCase()) {
    const idx = CROCKFORD.indexOf(c);
    if (idx === -1) return '';
    createdAtMilliseconds = createdAtMilliseconds * CROCKFORD.length + idx;
  }
  return formatRelativeTime(createdAtMilliseconds);
}

function JobCard({
  job,
  onDismiss,
  onCancel,
  onOpen,
}: {
  job: QueuedLlmJobResult;
  onDismiss?: (jobId: string) => void;
  onCancel: (jobId: string) => void;
  onOpen: (job: QueuedLlmJobResult) => void;
}) {
  return (
    <div
      className={`llm-job-card ${job.status}`}
      onClick={() => onOpen(job)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') onOpen(job); }}
    >
      <div className="llm-job-main">
        <span className="llm-job-title">{taskLabel(job.task)}</span>
        <span className="llm-job-status-badge">{job.auto_applied ? 'applied' : job.status}</span>
        <span className="llm-job-time">{relativeTime(job.job_id)}</span>
        {job.error && <span className="llm-job-error">{job.error}</span>}
      </div>
      <div className="llm-job-actions" onClick={(e) => e.stopPropagation()}>
        <button className="btn btn--ghost btn--sm" title="Open result" onClick={() => onOpen(job)}>
          <Icon name="open_in_new" size={14} />
        </button>
        {job.status === 'complete' && job.commentary_id && !job.auto_applied && (
          <button className="btn btn--primary btn--sm" onClick={() => onOpen(job)}>Review</button>
        )}
        {isJobInFlight(job) && (
          <button className="btn btn--ghost btn--sm llm-job-cancel-btn" title="Stop this job" onClick={() => onCancel(job.job_id)}>
            Cancel
          </button>
        )}
        {!isJobInFlight(job) && onDismiss && (
          <button className="btn btn--ghost btn--sm" title="Dismiss" onClick={() => onDismiss(job.job_id)}>
            <Icon name="close" size={14} />
          </button>
        )}
      </div>
    </div>
  );
}

function LlmJobHistory({ onClose }: { onClose: () => void }) {
  const { openEditor, openCommentary } = useStore();
  const llmJobSubmittedSignal = useStore((state) => state.llmJobSubmittedSignal);
  const [jobs, setJobs] = useState<QueuedLlmJobResult[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refreshHistory = useCallback(() => {
    api.listAllLlmJobs().then(setJobs).catch((e) => setError(String(e)));
  }, []);

  // This panel is mounted only while open, so the unconditional fetch below is the "fetch on open"
  // pass; the interval is then added only while a job can still change.
  const historyHasJobInFlight = hasJobStillInFlight(jobs);
  useEffect(() => {
    refreshHistory();
    if (!historyHasJobInFlight) return;
    const timer = window.setInterval(refreshHistory, HISTORY_POLL_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [historyHasJobInFlight, llmJobSubmittedSignal, refreshHistory]);

  const dismiss = useCallback(async (jobId: string) => {
    try {
      await api.dismissLlmJobResult(jobId);
      refreshHistory();
    } catch (e) {
      setError(String(e));
    }
  }, [refreshHistory]);

  const cancel = useCallback(async (jobId: string) => {
    try {
      await api.cancelLlmJob(jobId);
      refreshHistory();
    } catch (e) {
      setError(String(e));
    }
  }, [refreshHistory]);

  const openJob = useCallback((job: QueuedLlmJobResult) => {
    // An auto-applied result is already in the note; its commentary is merged and hidden.
    if (job.commentary_id && !job.auto_applied) openCommentary(job.target_note_id, job.commentary_id);
    else openEditor(job.target_note_id, 'read');
  }, [openCommentary, openEditor]);

  return (
    <div className="llm-job-history-panel">
      <div className="llm-job-history-header">
        <span>Job history</span>
        <button onClick={onClose} title="Close"><Icon name="close" size={14} /></button>
      </div>
      {error && <div className="llm-job-card error" onClick={() => setError(null)}>{error}</div>}
      {jobs.length === 0 && <div className="llm-job-history-empty">No jobs yet.</div>}
      {jobs.map((job) => (
        <JobCard
          key={job.job_id}
          job={job}
          onDismiss={dismiss}
          onCancel={cancel}
          onOpen={openJob}
        />
      ))}
    </div>
  );
}

export function LlmJobTray() {
  const { openEditor, openCommentary } = useStore();
  const llmJobSubmittedSignal = useStore((state) => state.llmJobSubmittedSignal);
  const [jobs, setJobs] = useState<QueuedLlmJobResult[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);

  const refresh = useCallback(() => {
    api.listLlmJobs().then(setJobs).catch((e) => setError(String(e)));
  }, []);

  // Fetch once, then keep polling only while something is in flight. The effect re-runs when that
  // condition flips (so the tray picks up the terminal state once) and when a new job is submitted
  // or the history panel is opened, which is what restarts polling after the tray has gone quiet.
  const trayHasJobInFlight = hasJobStillInFlight(jobs);
  useEffect(() => {
    refresh();
    if (!trayHasJobInFlight) return;
    const timer = window.setInterval(refresh, TRAY_POLL_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [historyOpen, llmJobSubmittedSignal, refresh, trayHasJobInFlight]);

  const dismiss = useCallback(async (jobId: string) => {
    try {
      await api.dismissLlmJobResult(jobId);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }, [refresh]);

  const cancel = useCallback(async (jobId: string) => {
    try {
      await api.cancelLlmJob(jobId);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }, [refresh]);

  const openJob = useCallback((job: QueuedLlmJobResult) => {
    // An auto-applied result is already in the note; its commentary is merged and hidden.
    if (job.commentary_id && !job.auto_applied) openCommentary(job.target_note_id, job.commentary_id);
    else openEditor(job.target_note_id, 'read');
  }, [openCommentary, openEditor]);

  const visibleJobs = jobs.filter((job) => job.status !== 'complete' || job.commentary_id || job.proposal);
  if (visibleJobs.length === 0 && !error && !historyOpen) return null;

  return (
    <>
      {historyOpen && <LlmJobHistory onClose={() => setHistoryOpen(false)} />}
      <div className="llm-job-tray" aria-live="polite">
        {error && (
          <div className="llm-job-card error" onClick={() => setError(null)}>{error}</div>
        )}
        {visibleJobs.slice(-4).map((job) => (
          <JobCard
            key={job.job_id}
            job={job}
            onDismiss={dismiss}
            onCancel={cancel}
            onOpen={openJob}
          />
        ))}
        <div className="llm-job-tray-footer">
          <button
            className="btn btn--ghost btn--sm"
            onClick={() => setHistoryOpen((v) => !v)}
            title="Job history"
          >
            <Icon name="history" size={14} />
            History
          </button>
        </div>
      </div>
    </>
  );
}
