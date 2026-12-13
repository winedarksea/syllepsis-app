import { useState } from 'react';
import { NotePeek } from '../../components/NotePeek';
import type { ImportDuplicateMatch } from '../../types';

/** Where a matched note lives, as the hint and the peek name it. */
const DUPLICATE_MATCH_PLACE_LABELS = {
  /** Saved by an earlier attempt of this same import (a retry after a part-way failure). */
  thisImport: 'In this import',
  book: 'Already in the book',
} as const;

interface DuplicateHintProps {
  matches: ImportDuplicateMatch[];
  /** Notes this import already saved; a match among them is "In this import". */
  savedNoteIdsThisImport: ReadonlySet<string>;
  accepted: boolean;
  onUntick: () => void;
}

interface PeekedMatch {
  noteId: string;
  title: string;
  placeLabel: string;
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

function matchTitle(match: ImportDuplicateMatch): string {
  return match.title.trim() || 'Untitled note';
}

/**
 * "Already in the book: X" / "In this import: Y" with a peek per match and a one-click untick.
 * The peek reads the note in a dialog, so the preview and its edits stay on screen.
 */
export function DuplicateHint({ matches, savedNoteIdsThisImport, accepted, onUntick }: DuplicateHintProps) {
  const [peekedMatch, setPeekedMatch] = useState<PeekedMatch | null>(null);
  if (matches.length === 0) return null;

  const matchGroups = [
    { placeLabel: DUPLICATE_MATCH_PLACE_LABELS.thisImport, matches: matches.filter((match) => savedNoteIdsThisImport.has(match.note_id)) },
    { placeLabel: DUPLICATE_MATCH_PLACE_LABELS.book, matches: matches.filter((match) => !savedNoteIdsThisImport.has(match.note_id)) },
  ].filter((group) => group.matches.length > 0);

  return (
    <div className="ti-duplicate-hint" role="note">
      {matchGroups.map((group) => (
        <span key={group.placeLabel} className="ti-duplicate-hint-group">
          <span>Possible repeat · {group.placeLabel}: </span>
          {group.matches.map((match, position) => (
            <span key={match.note_id}>
              {position > 0 && ', '}
              <button
                type="button"
                className="ti-link-btn"
                title={matchExplanation(match)}
                onClick={() => setPeekedMatch({ noteId: match.note_id, title: matchTitle(match), placeLabel: group.placeLabel })}
              >
                {matchTitle(match)}
              </button>
            </span>
          ))}
        </span>
      ))}
      {accepted && (
        <button type="button" className="btn btn--sm ti-duplicate-untick" onClick={onUntick}>
          Don't import this one
        </button>
      )}
      {peekedMatch && (
        <NotePeek
          noteId={peekedMatch.noteId}
          fallbackTitle={peekedMatch.title}
          contextLabel={peekedMatch.placeLabel}
          onClose={() => setPeekedMatch(null)}
        />
      )}
    </div>
  );
}
