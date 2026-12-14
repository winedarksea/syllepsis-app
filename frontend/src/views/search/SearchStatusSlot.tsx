// The fixed-height line under the query that says what the search is doing ("Searching…", or text
// matches shown while related notes load) and offers held results ("Updated results"). It keeps
// its height when empty, so progress appearing or clearing never moves the result rows.

import type { SearchProgress } from './useSearchRequests';

export const SEARCHING_STATUS_TEXT = 'Searching…';
export const TEXT_MATCHES_STATUS_TEXT = 'Text matches · Looking for related notes…';
export const UPDATED_RESULTS_PILL_LABEL = 'Updated results';

const PROGRESS_STATUS_TEXT: Record<SearchProgress, string> = {
  idle: '',
  searching: SEARCHING_STATUS_TEXT,
  'text-matches-shown': TEXT_MATCHES_STATUS_TEXT,
};

interface SearchStatusSlotProps {
  progress: SearchProgress;
  hasHeldUpdatedResults: boolean;
  onApplyHeldResults: () => void;
}

export function SearchStatusSlot({ progress, hasHeldUpdatedResults, onApplyHeldResults }: SearchStatusSlotProps) {
  return (
    <div className="sv-status-slot">
      <span className="sv-status-slot__text" role="status">{PROGRESS_STATUS_TEXT[progress]}</span>
      {hasHeldUpdatedResults && (
        <button type="button" className="btn btn--sm sv-status-slot__pill" onClick={onApplyHeldResults}>
          {UPDATED_RESULTS_PILL_LABEL}
        </button>
      )}
    </div>
  );
}
