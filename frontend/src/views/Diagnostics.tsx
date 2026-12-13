// Embedding-health diagnostics: near-duplicate notes (candidates to merge), containment pairs
// (one note repeats part of another), blind spots
// (notes weakly connected to everything else), notes with no text, and notes still awaiting
// embedding. Driven by the Rust diagnostics command.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { formatDateTime } from '../lib/formatDate';
import { useStore } from '../lib/store';
import { viewLabel } from '../lib/viewLabels';
import { PageHeader } from '../components/PageHeader';
import { EmptyState } from '../components/EmptyState';
import type { AwaitingEmbeddingReason, DuplicatePair, EmbeddingDiagnostics } from '../types';
import './Diagnostics.css';

const AWAITING_REASON_LABEL: Record<AwaitingEmbeddingReason, string> = {
  missing: 'not embedded yet',
  incompatible: 'embedded with another model',
  stale: 'edited since embedding',
};

/** The contained note first, so each row reads "<inner> appears in <outer>". */
function containmentRowNotes(pair: DuplicatePair) {
  const a = { id: pair.a_id, title: pair.a_title };
  const b = { id: pair.b_id, title: pair.b_title };
  return pair.direction === 'b_in_a' ? { inner: b, outer: a } : { inner: a, outer: b };
}

/** Opens the duplicate review queue, where these pairs are shown side by side with merge, link
 * and dismiss actions. */
function DuplicateReviewQueueLink() {
  const setView = useStore((state) => state.setView);
  return (
    <button type="button" className="dg-review-link" onClick={() => setView('duplicate_review')}>
      Open {viewLabel('duplicate_review')}
    </button>
  );
}

/** The issue-badge count: duplicate and containment pairs, blind spots and empty notes. Awaiting
 * notes are excluded. */
function countDiagnosticIssues(diagnostics: EmbeddingDiagnostics): number {
  return diagnostics.duplicates.length + diagnostics.blind_spots.length + diagnostics.empty_notes.length;
}

/** Nothing to fix: says so, or (while notes still await embedding) why the all-clear is held back,
 * with a re-run as the next step since the checks only see notes once they are embedded. */
function DiagnosticsAllClear({ awaitingCount, running, onRunAgain }: {
  awaitingCount: number;
  running: boolean;
  onRunAgain: () => void;
}) {
  const runAgainAction = { label: 'Run checks again', onClick: onRunAgain, busy: running, primary: false };
  if (awaitingCount > 0) {
    return (
      <EmptyState
        title={`${awaitingCount} awaiting embedding`}
        description="No issues so far. The checks leave these notes out until they are embedded; run them again once they are."
        action={runAgainAction}
      />
    );
  }
  return (
    <EmptyState
      title="No duplicates or blind spots detected"
      description="Healthy book. Run the checks again after adding or editing notes."
      action={runAgainAction}
    />
  );
}

export function Diagnostics() {
  const { openEditor, book, setDiagnosticsIssueCount } = useStore();
  const [diag, setDiag] = useState<EmbeddingDiagnostics | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);

  // Persist last-run timestamp and issue count per book so both survive view switches.
  const lastRunKey = book ? `syllepsis.diag.lastRun.${book.path}` : null;
  const issueCountKey = book ? `syllepsis.diag.issueCount.${book.path}` : null;
  const [lastRun, setLastRun] = useState<string | null>(
    () => (lastRunKey ? localStorage.getItem(lastRunKey) : null),
  );

  // Seed the store badge from the persisted count on mount so it shows before first run.
  useEffect(() => {
    if (issueCountKey) {
      const stored = parseInt(localStorage.getItem(issueCountKey) ?? '0', 10);
      if (!isNaN(stored)) setDiagnosticsIssueCount(stored);
    }
  // Only run on mount (issueCountKey derived from book, won't change mid-session).
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = useCallback(async () => {
    setRunning(true);
    setError(null);
    try {
      const result = await api.embeddingDiagnostics();
      setDiag(result);
      const now = new Date().toISOString();
      setLastRun(now);
      if (lastRunKey) localStorage.setItem(lastRunKey, now);
      const issueCount = countDiagnosticIssues(result);
      setDiagnosticsIssueCount(issueCount);
      if (issueCountKey) localStorage.setItem(issueCountKey, String(issueCount));
    } catch (e) {
      setError(String(e));
    } finally {
      setRunning(false);
    }
  }, [lastRunKey, issueCountKey, setDiagnosticsIssueCount]);

  useEffect(() => { run(); }, [run]);

  // Awaiting notes are a status line, not an issue: the badge leaves them out, so the healthy
  // message is held back until they are embedded rather than shown beside a pending count.
  const issueCount = diag ? countDiagnosticIssues(diag) : 0;
  const awaitingCount = diag?.awaiting_embedding.length ?? 0;
  const nearDuplicates = diag?.duplicates.filter((pair) => pair.kind === 'near_duplicate') ?? [];
  const containmentPairs = diag?.duplicates.filter((pair) => pair.kind === 'containment') ?? [];

  return (
    <div className="dg-root">
      <PageHeader title="Diagnostics">
        <span className="dg-last-run">
          {lastRun ? `Last run: ${formatDateTime(lastRun)}` : 'Not run yet'}
        </span>
        <button className="btn btn--primary" onClick={run} disabled={running}>
          {running ? 'Running…' : 'Run checks'}
        </button>
      </PageHeader>

      {error && <div className="dg-state dg-error">{error}</div>}
      {!diag && !error && <div className="dg-state">Analysing embeddings…</div>}

      {diag && issueCount === 0 && (
        <DiagnosticsAllClear awaitingCount={awaitingCount} running={running} onRunAgain={run} />
      )}

      {nearDuplicates.length > 0 && (
        <section className="dg-section">
          <h3 className="dg-section-title">Possible duplicates ({nearDuplicates.length})</h3>
          <p className="dg-section-hint">Pairs of notes that embed very closely — consider merging.</p>
          <DuplicateReviewQueueLink />
          {nearDuplicates.map((d) => (
            <div key={`${d.a_id}|${d.b_id}`} className="dg-pair">
              <button className="dg-link" onClick={() => openEditor(d.a_id)}>{d.a_title || '(untitled)'}</button>
              <span className="dg-sim">{Math.round(d.similarity * 100)}%</span>
              <button className="dg-link" onClick={() => openEditor(d.b_id)}>{d.b_title || '(untitled)'}</button>
            </div>
          ))}
        </section>
      )}

      {containmentPairs.length > 0 && (
        <section className="dg-section">
          <h3 className="dg-section-title">Repeated passages ({containmentPairs.length})</h3>
          <p className="dg-section-hint">One note repeats much of another — consider merging or linking them.</p>
          <DuplicateReviewQueueLink />
          {containmentPairs.map((pair) => {
            const { inner, outer } = containmentRowNotes(pair);
            return (
              <div key={`${pair.a_id}|${pair.b_id}`} className="dg-pair">
                <button className="dg-link" onClick={() => openEditor(inner.id)}>{inner.title || '(untitled)'}</button>
                <span className="dg-relation">{pair.direction === 'mutual' ? 'overlaps' : 'appears in'}</span>
                <button className="dg-link" onClick={() => openEditor(outer.id)}>{outer.title || '(untitled)'}</button>
                <span className="dg-sim dg-sim-weak" title="Share of the text found in the other note">
                  {Math.round(pair.score * 100)}% contained
                </span>
              </div>
            );
          })}
        </section>
      )}

      {diag && diag.blind_spots.length > 0 && (
        <section className="dg-section">
          <h3 className="dg-section-title">Blind spots ({diag.blind_spots.length})</h3>
          <p className="dg-section-hint">Notes only weakly related to anything else — orphan ideas worth connecting.</p>
          {diag.blind_spots.map((b) => (
            <div key={b.note_id} className="dg-row">
              <button className="dg-link" onClick={() => openEditor(b.note_id)}>{b.title || '(untitled)'}</button>
              <span className="dg-sim dg-sim-weak">
                nearest {Math.round(b.nearest_similarity * 100)}%
              </span>
            </div>
          ))}
        </section>
      )}

      {diag && diag.awaiting_embedding.length > 0 && (
        <section className="dg-section">
          <h3 className="dg-section-title">Awaiting embedding ({diag.awaiting_embedding.length})</h3>
          <p className="dg-section-hint">Notes the embedding worker has not caught up with yet — left out of related notes and these checks until it does.</p>
          {diag.awaiting_embedding.map((n) => (
            <div key={n.note_id} className="dg-row">
              <button className="dg-link" onClick={() => openEditor(n.note_id)}>{n.title || '(untitled)'}</button>
              <span className="dg-sim dg-sim-weak">{AWAITING_REASON_LABEL[n.reason]}</span>
            </div>
          ))}
        </section>
      )}

      {diag && diag.empty_notes.length > 0 && (
        <section className="dg-section">
          <h3 className="dg-section-title">Empty notes ({diag.empty_notes.length})</h3>
          <p className="dg-section-hint">Notes with no title, summary or body — excluded from search, related notes, and diagnostics until content is added.</p>
          {diag.empty_notes.map((n) => (
            <div key={n.note_id} className="dg-row">
              <button className="dg-link" onClick={() => openEditor(n.note_id)}>{n.title || '(untitled)'}</button>
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
