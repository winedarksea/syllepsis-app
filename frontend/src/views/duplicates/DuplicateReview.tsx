// The duplicate review queue: diagnostics pairs (minus dismissed and already-linked ones) worked
// through one at a time. Merge opens the same editable merge preview as the editor; Link appends a
// "See also" link to the contained note; Keep both (the core dismissal) hides the pair until either
// note changes; Skip moves it to the end for this session. Narrow widths lead with the selected
// pair and pick others through a "4 of 20" queue sheet instead of the side list.
// The Questions tab lists what the writer flagged about two notes (open-questions/).
// Keyboard: ↑/↓ or k/j move through the list, m merge, l link, d keep both, s skip.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { viewLabel } from '../../lib/viewLabels';
import { PageHeader } from '../../components/PageHeader';
import { EmptyState } from '../../components/EmptyState';
import type { DuplicateReviewPair, MergeNotesRequest, MergeNotesResult, NoteDto } from '../../types';
import { useMediaQuery } from '../../lib/useMediaQuery';
import { DuplicatePairCard } from './DuplicatePairCard';
import { DuplicateReviewTabs } from './DuplicateReviewTabs';
import { DuplicateQueuePicker, DuplicateQueueRow } from './DuplicateQueuePicker';
import {
  orderSkippedPairsLast, pairKey, queueAfterAction, queuePositionLabel, recordSkippedPair,
} from './duplicateReviewQueue';
import { DraftWithAiButton } from './DraftWithAiButton';
import { MergePreviewDialog } from './MergePreviewDialog';
import { OpenQuestionsPanel } from '../open-questions/OpenQuestionsPanel';
import { chooseDuplicateReviewTab, useDuplicateReviewTabStore } from '../open-questions/duplicateReviewTab';
import { openQuestionsMayHaveChanged, questionIsUnresolved, useOpenQuestions } from '../open-questions/useOpenQuestions';
import './DuplicateReview.css';

/** Keys typed into a field or inside a dialog over the queue (a peek, the queue sheet) are not
 * review shortcuts: "d" in a peek must not dismiss the pair behind it. */
function isOutsideShortcutScope(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest('[role="dialog"], [role="alertdialog"]')) return true;
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName);
}

export const DUPLICATE_REVIEW_EMPTY_TITLE = 'No duplicate pairs to review';

/** At or below this width the side list gives way to the queue picker. Matches the single-column
 * breakpoint in DuplicateReview.css. */
export const DUPLICATE_REVIEW_NARROW_MAX_WIDTH_PX = 760;
const DUPLICATE_REVIEW_NARROW_QUERY = `(max-width: ${DUPLICATE_REVIEW_NARROW_MAX_WIDTH_PX}px)`;

export function DuplicateReview() {
  const openEditor = useStore((state) => state.openEditor);
  const setView = useStore((state) => state.setView);
  const narrow = useMediaQuery(DUPLICATE_REVIEW_NARROW_QUERY);
  const tab = useDuplicateReviewTabStore((state) => state.tab);
  const openQuestions = useOpenQuestions();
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
      setQueue(orderSkippedPairsLast(await api.duplicateReviewQueue()));
      setSelectedIndex(0);
    } catch (error) {
      setLoadError(String(error));
    }
  }, []);

  // The queue scans the whole book, so a visit to the questions alone does not start it. A merge
  // made from a question drops the queue, which the Pairs tab then reads afresh.
  const queueRequestedRef = useRef(false);
  useEffect(() => {
    if (tab !== 'pairs' || queueRequestedRef.current) return;
    queueRequestedRef.current = true;
    void load();
  }, [tab, load]);
  const forgetQueue = useCallback(() => {
    queueRequestedRef.current = false;
    setQueue(null);
  }, []);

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

  const skip = useCallback((pair: DuplicateReviewPair) => {
    if (!queue) return;
    const wasLast = queue.indexOf(pair) === queue.length - 1;
    recordSkippedPair(pair);
    setQueue(orderSkippedPairsLast(queue));
    // The next pair slides into this index; skipping the last pair wraps to the first.
    if (wasLast) setSelectedIndex(0);
  }, [queue]);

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
    openQuestionsMayHaveChanged();
  }, [merge, finishAction]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (tab !== 'pairs' || merge || busy || !queue || queue.length === 0 || !selected) return;
      if (event.metaKey || event.ctrlKey || event.altKey || isOutsideShortcutScope(event.target)) return;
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
      } else if (key === 's') {
        skip(selected);
      } else if (key === 'l') {
        link(selected);
      } else if (key === 'm') {
        const loaded = loadedNotesRef.current;
        if (loaded && loaded.key === pairKey(selected)) openMerge(selected, loaded.notes);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tab, merge, busy, queue, selected, dismiss, skip, link, openMerge]);

  const selectedPosition = queue && selected ? queue.indexOf(selected) : 0;
  const unresolvedQuestionCount = openQuestions.questions.filter(questionIsUnresolved).length;
  // On a phone the tabs take a row from the comparison, so they wait until there is a question.
  const showsTabs = !narrow || tab === 'questions' || openQuestions.questions.length > 0;
  const showsQueuePicker = narrow && tab === 'pairs' && queue !== null && selected !== null;

  return (
    <div className="dr-root">
      <PageHeader
        title={viewLabel('duplicate_review')}
        // An overflow action, so on a phone Refresh shares the title row instead of taking its own.
        overflowActions={[{ key: 'refresh', label: 'Refresh', onSelect: tab === 'pairs' ? load : openQuestions.reload, disabled: busy }]}
        secondary={showsTabs || showsQueuePicker ? (
          <div className="dr-header-rows">
            {showsTabs && (
              <DuplicateReviewTabs
                tab={tab}
                pairCount={queue?.length ?? null}
                unresolvedQuestionCount={unresolvedQuestionCount}
                onChoose={chooseDuplicateReviewTab}
              />
            )}
            {showsQueuePicker && (
              <DuplicateQueuePicker queue={queue} selectedIndex={selectedPosition} onSelectIndex={setSelectedIndex} />
            )}
          </div>
        ) : undefined}
      />
      <div className="dr-content">
        {tab === 'questions' && (
          <OpenQuestionsPanel state={openQuestions} onRetry={openQuestions.reload} onMerged={forgetQueue} />
        )}
        {tab === 'pairs' && <>
          {loadError && (
            <div className="dr-state dr-error" role="alert">
              <p>Could not load the review queue: {loadError}</p>
              <button type="button" className="btn" onClick={load}>Retry</button>
            </div>
          )}
          {!queue && !loadError && <div className="dr-state">Scanning for duplicates…</div>}
          {queue && queue.length === 0 && (
            <EmptyState
              title={DUPLICATE_REVIEW_EMPTY_TITLE}
              description="Pairs come from the duplicate and repeated-passage checks. A pair you keep both of stays out until either note changes; a pair you link stays out while the link remains."
              action={{ label: `Open ${viewLabel('diagnostics')}`, onClick: () => setView('diagnostics') }}
            />
          )}
          {actionError && <div className="dr-state dr-error" role="alert">{actionError}</div>}
          {queue && selected && (
            <div className={`dr-layout${narrow ? ' dr-layout--narrow' : ''}`}>
              {!narrow && (
                <div className="dr-list-column">
                  <p className="dr-queue-count">{queuePositionLabel(selectedPosition, queue.length)}</p>
                  <ol className="dr-list" aria-label="Pairs to review">
                    {queue.map((pair, index) => (
                      <li key={pairKey(pair)}>
                        <DuplicateQueueRow pair={pair} selected={pair === selected} onSelect={() => setSelectedIndex(index)} />
                      </li>
                    ))}
                  </ol>
                </div>
              )}
              <DuplicatePairCard
                key={pairKey(selected)}
                pair={selected}
                busy={busy}
                compact={narrow}
                questions={openQuestions.questions}
                onShowQuestions={() => chooseDuplicateReviewTab('questions')}
                onOpenNote={(noteId) => openEditor(noteId)}
                onLoaded={(notes) => { loadedNotesRef.current = { key: pairKey(selected), notes }; }}
                onMerge={(notes) => openMerge(selected, notes)}
                onLink={() => link(selected)}
                onKeepBoth={() => dismiss(selected)}
                onSkip={() => skip(selected)}
              />
            </div>
          )}
        </>}
      </div>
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
