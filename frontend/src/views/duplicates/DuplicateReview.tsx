// The duplicate review queue: diagnostics pairs (minus dismissed and already-linked ones) worked
// through one at a time. Merge opens the same editable merge preview as the editor; Link appends a
// "See also" link to the contained note; Dismiss hides the pair until either note changes.
// Keyboard: ↑/↓ or k/j move through the list, m merge, l link, d dismiss.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { viewLabel } from '../../lib/viewLabels';
import { PageHeader } from '../../components/PageHeader';
import { EmptyState } from '../../components/EmptyState';
import type { DuplicateReviewPair, MergeNotesRequest, MergeNotesResult, NoteDto } from '../../types';
import { DuplicatePairCard } from './DuplicatePairCard';
import { DraftWithAiButton } from './DraftWithAiButton';
import { MergePreviewDialog } from './MergePreviewDialog';
import './DuplicateReview.css';

function pairKey(pair: DuplicateReviewPair): string {
  return `${pair.a_id}|${pair.b_id}`;
}

/** The queue without every pair naming one of `goneNoteIds` (merged away), and without `acted`. */
function queueAfterAction(
  queue: DuplicateReviewPair[],
  acted: DuplicateReviewPair,
  goneNoteIds: string[] = [],
): DuplicateReviewPair[] {
  return queue.filter((pair) =>
    pairKey(pair) !== pairKey(acted)
    && !goneNoteIds.includes(pair.a_id)
    && !goneNoteIds.includes(pair.b_id));
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName);
}

function pairTitle(pair: DuplicateReviewPair): string {
  return `${pair.a_title || '(untitled)'} · ${pair.b_title || '(untitled)'}`;
}

export const DUPLICATE_REVIEW_EMPTY_TITLE = 'No duplicate pairs to review';

export function DuplicateReview() {
  const openEditor = useStore((state) => state.openEditor);
  const setView = useStore((state) => state.setView);
  const [queue, setQueue] = useState<DuplicateReviewPair[] | null>(null);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [merge, setMerge] = useState<{ pair: DuplicateReviewPair; request: MergeNotesRequest; notes: NoteDto[] } | null>(null);
  const loadedNotesRef = useRef<{ key: string; notes: NoteDto[] } | null>(null);

  const load = useCallback(async () => {
    setLoadError(null);
    setQueue(null);
    try {
      setQueue(await api.duplicateReviewQueue());
      setSelectedIndex(0);
    } catch (error) {
      setLoadError(String(error));
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  const selected = queue && queue.length > 0 ? queue[Math.min(selectedIndex, queue.length - 1)] : null;

  const finishAction = useCallback((acted: DuplicateReviewPair, goneNoteIds: string[] = []) => {
    setQueue((current) => (current ? queueAfterAction(current, acted, goneNoteIds) : current));
  }, []);

  const runAction = useCallback(async (pair: DuplicateReviewPair, action: () => Promise<unknown>) => {
    setBusy(true);
    setActionError(null);
    try {
      await action();
      finishAction(pair);
    } catch (error) {
      setActionError(String(error));
    } finally {
      setBusy(false);
    }
  }, [finishAction]);

  const dismiss = useCallback((pair: DuplicateReviewPair) =>
    runAction(pair, () => api.dismissDuplicatePair(pair.a_id, pair.b_id)), [runAction]);

  const link = useCallback((pair: DuplicateReviewPair) => {
    const linkTargetId = pair.link_from_id === pair.a_id ? pair.b_id : pair.a_id;
    return runAction(pair, () => api.linkDuplicatePair(pair.link_from_id, linkTargetId));
  }, [runAction]);

  const openMerge = useCallback((pair: DuplicateReviewPair, notes: NoteDto[]) => {
    setActionError(null);
    setMerge({
      pair,
      notes,
      // Not `link_from_id`: the link direction can flip for publish privacy, the merge never does.
      request: {
        target_note_id: pair.merge_target_id,
        source_note_ids: [pair.merge_target_id === pair.a_id ? pair.b_id : pair.a_id],
      },
    });
  }, []);

  const onMerged = useCallback((result: MergeNotesResult) => {
    if (merge) finishAction(merge.pair, result.trashed_source_note_ids);
  }, [merge, finishAction]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (merge || busy || !queue || queue.length === 0 || !selected) return;
      if (event.metaKey || event.ctrlKey || event.altKey || isTypingTarget(event.target)) return;
      const key = event.key;
      if (key === 'ArrowDown' || key === 'j') {
        event.preventDefault();
        setSelectedIndex((index) => Math.min(index + 1, queue.length - 1));
      } else if (key === 'ArrowUp' || key === 'k') {
        event.preventDefault();
        setSelectedIndex((index) => Math.max(index - 1, 0));
      } else if (event.repeat) {
        // A held key must not dismiss, link or merge a run of pairs.
        return;
      } else if (key === 'd') {
        dismiss(selected);
      } else if (key === 'l') {
        link(selected);
      } else if (key === 'm') {
        const loaded = loadedNotesRef.current;
        if (loaded && loaded.key === pairKey(selected)) openMerge(selected, loaded.notes);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [merge, busy, queue, selected, dismiss, link, openMerge]);

  return (
    <div className="dr-root">
      <PageHeader title={viewLabel('duplicate_review')}>
        <button type="button" className="btn" onClick={load} disabled={busy}>Refresh</button>
      </PageHeader>
      {loadError && <div className="dr-state dr-error">{loadError}</div>}
      {!queue && !loadError && <div className="dr-state">Scanning for duplicates…</div>}
      {queue && queue.length === 0 && (
        <EmptyState
          title={DUPLICATE_REVIEW_EMPTY_TITLE}
          description="Pairs come from the duplicate and repeated-passage checks. A pair you dismiss stays out until either note changes; a pair you link stays out while the link remains."
          action={{ label: `Open ${viewLabel('diagnostics')}`, onClick: () => setView('diagnostics') }}
        />
      )}
      {actionError && <div className="dr-state dr-error" role="alert">{actionError}</div>}
      {queue && selected && (
        <div className="dr-layout">
          <ol className="dr-list" aria-label="Pairs to review">
            {queue.map((pair, index) => (
              <li key={pairKey(pair)}>
                <button
                  type="button"
                  className={`dr-list-item${pair === selected ? ' dr-list-item-selected' : ''}`}
                  aria-current={pair === selected ? 'true' : undefined}
                  onClick={() => setSelectedIndex(index)}
                >
                  <span className="dr-list-title">{pairTitle(pair)}</span>
                  <span className="dr-list-score">{Math.round(pair.score * 100)}%</span>
                </button>
              </li>
            ))}
          </ol>
          <DuplicatePairCard
            key={pairKey(selected)}
            pair={selected}
            busy={busy}
            onOpenNote={(noteId) => openEditor(noteId)}
            onLoaded={(notes) => { loadedNotesRef.current = { key: pairKey(selected), notes }; }}
            onMerge={(notes) => openMerge(selected, notes)}
            onLink={() => link(selected)}
            onDismiss={() => dismiss(selected)}
          />
        </div>
      )}
      {merge && (
        <MergePreviewDialog
          key={`${merge.request.target_note_id}:${merge.request.source_note_ids.join(',')}`}
          request={merge.request}
          notes={merge.notes}
          onCommitted={onMerged}
          onClose={() => setMerge(null)}
          renderBodyActions={(controls) => <DraftWithAiButton controls={controls} />}
        />
      )}
    </div>
  );
}
