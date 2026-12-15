// The import review line under the Notebox header. In This import: "journal.md · Dec 12 — 8 of 23
// sorted · 3 uncategorized" with a switcher when there are several imports and "Resume later".
// Unresolved questions about the import's notes are a count of their own, which opens them.
// In any other scope, when an import still has notes to review: that import with "Resume review".

import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuRadioItem } from '../../components/OverflowMenu';
import type { ImportBatchSummary } from '../../types';
import type { NoteboxScope } from '../noteboxOptions';
import { showOpenQuestions } from '../open-questions/duplicateReviewTab';
import { unresolvedQuestionsText } from '../open-questions/useOpenQuestions';
import {
  importBatchDisplayName, importBatchToResume, importReviewAttentionParts, importReviewProgressText,
} from './importReviewProgress';
import './ImportReview.css';

const SWITCHER_ICON_SIZE = 18;

interface NoteboxImportReviewBarProps {
  scope: NoteboxScope;
  batches: readonly ImportBatchSummary[];
  /** The import This import shows (see importBatchShown). */
  shownBatch: ImportBatchSummary | null;
  onChooseBatch: (batchId: string) => void;
  /** Enter This import on `batchId`. */
  onResumeReview: (batchId: string) => void;
  /** Unresolved questions about notes of the import this line names. */
  unresolvedQuestionCount: number;
  /** Leave This import; progress needs no saving (it is read from the notes). */
  onResumeLater: () => void;
}

function ImportBatchSwitcher({ batches, shownBatch, onChooseBatch }: {
  batches: readonly ImportBatchSummary[];
  shownBatch: ImportBatchSummary;
  onChooseBatch: (batchId: string) => void;
}) {
  const shownName = importBatchDisplayName(shownBatch);
  if (batches.length < 2) return <span className="import-review-bar__name">{shownName}</span>;
  const items: OverflowMenuRadioItem[] = batches.map((batch) => ({
    type: 'radio',
    key: batch.id,
    label: `${importBatchDisplayName(batch)} — ${importReviewProgressText(batch)}`,
    checked: batch.id === shownBatch.id,
    onSelect: () => { if (batch.id !== shownBatch.id) onChooseBatch(batch.id); },
  }));
  return (
    <OverflowMenu
      items={items}
      className="import-review-bar__switcher"
      triggerClassName="btn btn--ghost btn--sm import-review-bar__switcher-trigger"
      triggerAriaLabel={`Import: ${shownName}. Choose another import`}
      triggerContent={<>
        <span className="import-review-bar__name">{shownName}</span>
        <Icon name="expand_more" size={SWITCHER_ICON_SIZE} />
      </>}
      menuAriaLabel="Which import to review"
      align="start"
    />
  );
}

function ProgressSummary({ batch }: { batch: ImportBatchSummary }) {
  const parts = [importReviewProgressText(batch), ...importReviewAttentionParts(batch)];
  return <span className="import-review-bar__progress">{parts.join(' · ')}</span>;
}

function UnresolvedQuestionsButton({ count }: { count: number }) {
  if (count === 0) return null;
  return (
    <button type="button" className="btn btn--sm" onClick={showOpenQuestions}>
      {unresolvedQuestionsText(count)}
    </button>
  );
}

export function NoteboxImportReviewBar({
  scope, batches, shownBatch, unresolvedQuestionCount, onChooseBatch, onResumeReview, onResumeLater,
}: NoteboxImportReviewBarProps) {
  if (scope === 'this_import') {
    if (!shownBatch) return null;
    return (
      <div className="import-review-bar list-row-column" role="status" aria-label="Import review progress">
        <ImportBatchSwitcher batches={batches} shownBatch={shownBatch} onChooseBatch={onChooseBatch} />
        <ProgressSummary batch={shownBatch} />
        <UnresolvedQuestionsButton count={unresolvedQuestionCount} />
        <button type="button" className="btn btn--ghost btn--sm import-review-bar__action" onClick={onResumeLater}>
          Resume later
        </button>
      </div>
    );
  }
  const batchToResume = importBatchToResume(batches);
  if (!batchToResume) return null;
  return (
    <div className="import-review-bar list-row-column" role="group" aria-label="Import to review">
      <span className="import-review-bar__name">{importBatchDisplayName(batchToResume)}</span>
      <ProgressSummary batch={batchToResume} />
      <UnresolvedQuestionsButton count={unresolvedQuestionCount} />
      <button
        type="button"
        className="btn btn--sm import-review-bar__action"
        onClick={() => onResumeReview(batchToResume.id)}
      >
        Resume review
      </button>
    </div>
  );
}
