import { useStore } from '../../lib/store';
import type { ImportDuplicateMatch } from '../../types';

interface DuplicateHintProps {
  matches: ImportDuplicateMatch[];
  accepted: boolean;
  onUntick: () => void;
  /** Opening a note leaves the view and drops the preview: true when nothing is lost or the
   * user agreed (the view's discard-edits guard). */
  confirmLeavePreview: () => Promise<boolean>;
}

function matchExplanation(match: ImportDuplicateMatch): string {
  const reasons: string[] = [];
  if (match.lexical_containment != null) {
    reasons.push(`${Math.round(match.lexical_containment * 100)}% of this text appears in it`);
  }
  if (match.semantic_similarity != null) {
    reasons.push(`close in meaning (${match.semantic_similarity.toFixed(2)})`);
  }
  return reasons.join('; ');
}

/** "Possibly already in the book: X" with an open link per match and a one-click untick. */
export function DuplicateHint({ matches, accepted, onUntick, confirmLeavePreview }: DuplicateHintProps) {
  const openEditor = useStore((state) => state.openEditor);
  if (matches.length === 0) return null;

  const openMatch = async (noteId: string) => {
    if (!(await confirmLeavePreview())) return;
    openEditor(noteId);
  };

  return (
    <div className="ti-duplicate-hint" role="note">
      <span>Possibly already in the book: </span>
      {matches.map((match, position) => (
        <span key={match.note_id}>
          {position > 0 && ', '}
          <button
            type="button"
            className="ti-link-btn"
            title={matchExplanation(match)}
            onClick={() => openMatch(match.note_id)}
          >
            {match.title.trim() || 'Untitled note'}
          </button>
        </span>
      ))}
      {accepted && (
        <button type="button" className="btn btn--sm ti-duplicate-untick" onClick={onUntick}>
          Don't import this one
        </button>
      )}
    </div>
  );
}
