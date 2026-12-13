// "Resume review" on Note Import: the newest import that still has notes to review, with its
// progress, one click from Notebox ▸ This import.

import {
  importBatchDisplayName, importBatchToResume, importReviewAttentionParts, importReviewProgressText,
} from './importReviewProgress';
import { openImportReview } from './openImportReview';
import { useImportBatchSummaries } from './useImportBatchSummaries';
import './ImportReview.css';

/** Reads the progress as it mounts; Import shows it only while no commit result is on screen. */
const READ_ONCE_PER_MOUNT = 'mount';

export function ImportReviewResumeCard() {
  const { batches } = useImportBatchSummaries(READ_ONCE_PER_MOUNT);
  const batch = importBatchToResume(batches);
  if (!batch) return null;
  const details = [importReviewProgressText(batch), ...importReviewAttentionParts(batch)].join(' · ');
  return (
    <section className="import-review-resume" aria-label="Import to review">
      <div className="import-review-resume__text">
        <span className="import-review-bar__name">{importBatchDisplayName(batch)}</span>
        <span className="import-review-bar__progress">{details}</span>
      </div>
      <button type="button" className="btn btn--sm" onClick={() => openImportReview(batch.id)}>
        Resume review
      </button>
    </section>
  );
}
