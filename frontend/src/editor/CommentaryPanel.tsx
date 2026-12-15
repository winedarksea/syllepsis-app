import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../lib/api';
import { formatDateTime } from '../lib/formatDate';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { Dialog } from '../components/Dialog';
import { Icon } from '../components/Icon';
import type { CommentaryReviewWarning, CommentarySummary, NoteDto } from '../types';
import {
  FACT_CHECK_STALE_BADGE, factCheckDateText, factCheckFreshness, factCheckFreshnessNotice, isFactCheckOfNote, useTextSha256,
} from './factCheckFreshness';
import { CommentaryEmptyState, type CommentaryFactCheckProps } from './rail/CommentaryEmptyState';

const REVIEW_WARNING_TEXT: Record<CommentaryReviewWarning, string> = {
  truncated: 'The model stopped at its length limit: this text is incomplete.',
  empty_reply: 'The model returned nothing: applying would blank this field.',
  stale_base: 'The note changed after this was generated: applying needs an explicit replace.',
  hidden_comments_reattached: 'Your %%comments%% were not sent to the model; they were moved to the end of the proposal.',
  protected_markup_changed: 'The model changed #tags, @refs, locations, ||hidden|| spans or code it was asked to keep: check them before applying.',
};

const SEALED_COMMENTARY_TEXT = 'Sealed with this PIN-locked note. Unlock the note to read or apply it.';

interface Props extends CommentaryFactCheckProps {
  note: NoteDto;
  /** In the editor rail beside the note, rather than a panel over it (narrow screens). */
  docked?: boolean;
  currentBody: string;
  /** What a fact-check of the note is compared with: the stored body until the writer edits it
   *  (`currentBody` may be a re-export of it); null when there is nothing to compare. */
  textForFactCheck: string | null;
  focusId?: string | null;
  onClose: () => void;
  onApplied: (note: NoteDto) => void;
  /** Runs before Apply/Replace rewrites the note (saving the editor's unsaved text). Resolves to
   *  an error message to abort with, or null to go ahead. */
  prepareForApply?: () => Promise<string | null>;
  onCountChange?: (count: number) => void;
  unlockDelayHours?: number;
}

function label(value: string | undefined | null): string {
  return (value ?? '').replaceAll('_', ' ') || 'commentary';
}

function groupTitle(item: CommentarySummary): 'Proposals' | 'Feedback' | 'Pinned' {
  if (item.metadata.status === 'pinned' || item.metadata.kind === 'footnote') return 'Pinned';
  if (item.metadata.kind === 'proposal') return 'Proposals';
  return 'Feedback';
}

function splitLines(text: string): string[] {
  return text.length === 0 ? [''] : text.split(/\r?\n/);
}

function DiffPreview({
  base,
  current,
  proposed,
}: {
  base: string;
  current: string;
  proposed: string;
}) {
  const baseLines = splitLines(base);
  const proposedLines = splitLines(proposed);
  const max = Math.max(baseLines.length, proposedLines.length);
  return (
    <div className="commentary-diff">
      <div className="commentary-diff-column">
        <span className="commentary-diff-label">Current</span>
        <pre>{current}</pre>
      </div>
      <div className="commentary-diff-column">
        <span className="commentary-diff-label">Proposal</span>
        <pre>
          {Array.from({ length: max }).map((_, index) => {
            const before = baseLines[index] ?? '';
            const after = proposedLines[index] ?? '';
            const changed = before !== after;
            return (
              <span key={index} className={changed ? 'changed' : ''}>
                {after || ' '}
                {'\n'}
              </span>
            );
          })}
        </pre>
      </div>
    </div>
  );
}

/** Returns the ms timestamp when an unlock_delay proposal becomes applicable. */
function unlockAtMs(item: CommentarySummary, unlockDelayHours: number): number {
  return new Date(item.created).getTime() + unlockDelayHours * 3_600_000;
}

export function CommentaryPanel({
  note,
  currentBody,
  textForFactCheck,
  focusId,
  onClose,
  onApplied,
  prepareForApply,
  onCountChange,
  unlockDelayHours = 24,
  docked = false,
  saveEditorTextFirst,
  factCheckDisabledReason,
}: Props) {
  const [items, setItems] = useState<CommentarySummary[]>([]);
  // False until the first list arrives, so the empty state (and its fact-check button) never
  // flashes for a note that has commentary.
  const [listed, setListed] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(focusId ?? null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Tick every 60 s so unlock countdowns re-evaluate without a full refresh.
  const [tick, setTick] = useState(0);
  const tickRef = useRef<ReturnType<typeof setInterval> | null>(null);

  const lockMode = note.metadata.lifecycle?.lock ?? 'none';
  // A PIN-locked note's commentary is sealed; the backend opens it only while the session is
  // unlocked, so re-list whenever the note flips between unlocked and locked.
  const noteUnlocked = !!note.unlocked;

  const refresh = useCallback(() => {
    api.listCommentary(note.id)
      .then((next) => {
        setItems(next);
        setListed(true);
        onCountChange?.(next.length);
      })
      .catch((err) => setError(String(err)));
  }, [note.id, onCountChange]);

  useEffect(() => { refresh(); }, [refresh, noteUnlocked]);
  useEffect(() => {
    if (focusId) setSelectedId(focusId);
  }, [focusId]);

  // Keep a 60-second ticker alive while any unlock_delay proposal is visible and pending.
  useEffect(() => {
    const hasDelayedLocked = items.some(
      (i) => i.metadata.kind === 'proposal' && i.metadata.status === 'locked' && lockMode === 'unlock_delay',
    );
    if (hasDelayedLocked) {
      if (!tickRef.current) {
        tickRef.current = setInterval(() => setTick((t) => t + 1), 60_000);
      }
    } else {
      if (tickRef.current) {
        clearInterval(tickRef.current);
        tickRef.current = null;
      }
    }
    return () => {
      if (tickRef.current) { clearInterval(tickRef.current); tickRef.current = null; }
    };
  }, [items, lockMode]);

  const selected = items.find((item) => item.id === selectedId) ?? null;
  const currentTextSha256 = useTextSha256(textForFactCheck, items.some(isFactCheckOfNote));
  const closeDetail = useCallback(() => setSelectedId(null), []);
  const groups = useMemo(() => {
    const grouped: Record<'Proposals' | 'Feedback' | 'Pinned', CommentarySummary[]> = {
      Proposals: [],
      Feedback: [],
      Pinned: [],
    };
    for (const item of items) grouped[groupTitle(item)].push(item);
    return grouped;
  }, [items]);

  /** For a given proposal, find the FactCheck commentary that evaluates it, if any. */
  const factCheckFor = useCallback((proposalId: string) => {
    return items.find(
      (i) =>
        i.metadata.kind === 'fact_check' &&
        i.metadata.approves_commentary_id === proposalId,
    ) ?? null;
  }, [items]);

  const apply = useCallback(async (forceReplace = false) => {
    if (!selected) return;
    setBusy(true);
    setError(null);
    try {
      const blockedReason = prepareForApply ? await prepareForApply() : null;
      if (blockedReason) {
        setError(blockedReason);
        return;
      }
      const updated = await api.applyCommentary(selected.id, {
        force_replace: forceReplace,
        fact_check_passed: false,
      });
      onApplied(updated);
      setSelectedId(null);
      refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [onApplied, prepareForApply, refresh, selected]);

  const dismiss = useCallback(async () => {
    if (!selected) return;
    setBusy(true);
    try {
      await api.dismissCommentary(selected.id);
      setSelectedId(null);
      refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [refresh, selected]);

  const pin = useCallback(async () => {
    if (!selected) return;
    setBusy(true);
    try {
      await api.pinCommentary(selected.id);
      setSelectedId(null);
      refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [refresh, selected]);

  /** Derive the apply-eligibility for a proposal card / detail. */
  function applyGate(item: CommentarySummary): { allowed: boolean; reason: string | null } {
    if (item.metadata.kind !== 'proposal') return { allowed: true, reason: null };
    if (item.sealed) return { allowed: false, reason: 'Unlock this note to apply it' };

    if (lockMode === 'unlock_delay' && item.metadata.status === 'locked') {
      const unlockMs = unlockAtMs(item, unlockDelayHours);
      void tick; // depend on tick so this re-evaluates each minute
      if (Date.now() < unlockMs) {
        const unlockDate = formatDateTime(unlockMs);
        return { allowed: false, reason: `Unlocks ${unlockDate}` };
      }
      return { allowed: true, reason: null };
    }

    if (lockMode === 'fact_check_gate') {
      const fc = factCheckFor(item.id);
      if (!fc) return { allowed: false, reason: 'Pending fact-check' };
      if (fc.metadata.fact_check_passed === false) return { allowed: false, reason: 'Fact-check failed' };
      // A verdict that does not record the text it judged (from an older build) approves nothing.
      if (fc.metadata.fact_check_passed === true && !fc.metadata.fact_checked_text_sha256) {
        return { allowed: false, reason: 'Fact-check needs to be run again' };
      }
      if (fc.metadata.fact_check_passed === true) return { allowed: true, reason: null };
      return { allowed: false, reason: 'Pending fact-check' };
    }

    return { allowed: true, reason: null };
  }

  /** Badge shown on the card for locked proposals. */
  function lockBadge(item: CommentarySummary): string | null {
    if (item.metadata.kind !== 'proposal') return null;

    if (lockMode === 'unlock_delay' && item.metadata.status === 'locked') {
      const unlockMs = unlockAtMs(item, unlockDelayHours);
      void tick;
      if (Date.now() < unlockMs) {
        return `Unlocks ${formatDateTime(unlockMs, 'day')}`;
      }
      return 'Ready to apply';
    }

    if (lockMode === 'fact_check_gate') {
      const fc = factCheckFor(item.id);
      if (!fc) return 'Fact-check: Pending';
      if (fc.metadata.fact_check_passed === true && !fc.metadata.fact_checked_text_sha256) {
        return 'Fact-check: Run again';
      }
      if (fc.metadata.fact_check_passed === true) return 'Fact-check: Passed';
      if (fc.metadata.fact_check_passed === false) return 'Fact-check: Failed';
      return 'Fact-check: Pending';
    }

    return null;
  }

  const gate = selected ? applyGate(selected) : { allowed: false, reason: null };

  return (
    <>
      <aside className={`commentary-panel${docked ? ' commentary-panel--docked' : ''}`} aria-label="Commentary">
        <div className="commentary-panel-header">
          <span>Commentary</span>
          <button onClick={onClose} title="Close commentary">
            <Icon name="close" size={16} />
          </button>
        </div>
        {error && <button className="commentary-error" onClick={() => setError(null)}>{error}</button>}
        {listed && items.length === 0 && (
          <CommentaryEmptyState
            noteId={note.id}
            saveEditorTextFirst={saveEditorTextFirst}
            factCheckDisabledReason={factCheckDisabledReason}
          />
        )}
        {(['Proposals', 'Feedback', 'Pinned'] as const).map((group) => (
          groups[group].length > 0 && (
            <section key={group} className="commentary-group">
              <h3>{group}</h3>
              {groups[group].map((item) => {
                const checkOfNote = isFactCheckOfNote(item);
                const badge = checkOfNote && factCheckFreshness(item, currentTextSha256) === 'text_changed'
                  ? FACT_CHECK_STALE_BADGE
                  : lockBadge(item);
                return (
                  <button
                    key={item.id}
                    className={`commentary-card ${item.id === selectedId ? 'active' : ''}`}
                    onClick={() => setSelectedId(item.id)}
                  >
                    <span className="commentary-card-title">{item.title}</span>
                    <span className="commentary-card-meta">
                      {label(item.metadata.kind)} · {label(item.metadata.status)}
                      {checkOfNote && ` · ${factCheckDateText(item)}`}
                      {badge && <span className="commentary-lock-badge">{badge}</span>}
                    </span>
                    <span className="commentary-card-body">{item.sealed ? SEALED_COMMENTARY_TEXT : item.body}</span>
                  </button>
                );
              })}
            </section>
          )
        ))}
      </aside>
      <Dialog
        open={selected !== null}
        onClose={closeDetail}
        // Mid apply/pin/delete the outcome (or its error) must be seen.
        dismissible={!busy}
        title={selected?.title}
        size="lg"
        className="commentary-detail"
        actions={selected && <>
          <button className="btn" onClick={closeDetail} disabled={busy}>
            Back
          </button>
          {selected.metadata.kind === 'proposal' && (
            <>
              <button
                className="btn btn--primary"
                onClick={() => void apply(false)}
                disabled={busy || !gate.allowed}
                title={gate.reason ?? undefined}
              >
                Apply
              </button>
              {selected.metadata.target_field !== 'categories' && (
                <button
                  className="btn"
                  onClick={() => void apply(true)}
                  disabled={busy || !gate.allowed}
                  title={gate.reason ?? undefined}
                >
                  Replace current
                </button>
              )}
            </>
          )}
          {selected.metadata.status !== 'pinned' && (
            <button className="btn" onClick={pin} disabled={busy}>
              Pin
            </button>
          )}
          <button className="btn" onClick={dismiss} disabled={busy}>
            Delete
          </button>
        </>}
      >
        {selected && <>
          <span className="commentary-detail-meta">
            {label(selected.metadata.kind)} · {label(selected.metadata.source)} · {label(selected.metadata.status)}
          </span>
          {selected.sealed ? (
            <div className="commentary-gate-notice">{SEALED_COMMENTARY_TEXT}</div>
          ) : selected.metadata.kind === 'proposal' && selected.metadata.target_field === 'body' ? (
            <DiffPreview
              base={selected.metadata.base_body ?? ''}
              current={currentBody}
              proposed={selected.body}
            />
          ) : (
            <MarkdownRenderer markdown={selected.body} className="commentary-detail-markdown" />
          )}
          {isFactCheckOfNote(selected) && (
            <div className="commentary-gate-notice">
              {factCheckFreshnessNotice(selected, factCheckFreshness(selected, currentTextSha256))}
            </div>
          )}
          {(selected.metadata.review_warnings ?? []).map((warning) => (
            <div key={warning} className="commentary-gate-notice">{REVIEW_WARNING_TEXT[warning]}</div>
          ))}
          {gate.reason && (
            <div className="commentary-gate-notice">{gate.reason}</div>
          )}
          {error && <div className="commentary-gate-notice" role="alert">{error}</div>}
        </>}
      </Dialog>
    </>
  );
}
