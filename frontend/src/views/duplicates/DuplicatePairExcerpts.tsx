// The narrow-width comparison: both sides' matched excerpts in one scroll area, each with its
// updated date and book position, and "Show context" to read the whole note in a peek (read-only,
// so the review stays where it is).

import { formatListDate } from '../../lib/formatDate';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { BookPosition, NoteDto } from '../../types';
import { sideExcerpts, type BodyExcerpt } from './duplicateExcerpts';
import { noteTitleOf } from './duplicateReviewQueue';
import type { HighlightedPassage } from './passageHighlightSegments';

export interface ComparedSide {
  note: NoteDto;
  position: BookPosition | null;
  passages: HighlightedPassage[];
}

const EXCERPT_ELLIPSIS = '…';

function ExcerptText({ excerpt }: { excerpt: BodyExcerpt }) {
  return (
    <p className="dr-excerpt">
      {excerpt.startsMidBody && EXCERPT_ELLIPSIS}
      {excerpt.segments.map((segment, index) =>
        segment.isMatch
          ? <mark key={index} className="dr-match">{segment.text}</mark>
          : <span key={index}>{segment.text}</span>)}
      {excerpt.endsMidBody && EXCERPT_ELLIPSIS}
    </p>
  );
}

function ExcerptSide({ side, onShowContext }: { side: ComparedSide; onShowContext: () => void }) {
  const { excerpts, showsMatches, omittedMatchCount } = sideExcerpts(side.note.body, side.passages);
  const updated = formatListDate(side.note.metadata.dates.updated);
  const title = noteTitleOf(side.note);
  return (
    <section className="dr-excerpt-side" aria-label={title}>
      <header className="dr-excerpt-header">
        <h3 className="dr-excerpt-title">{title}</h3>
        <span className="dr-chapter">
          {bookPositionLabel(side.position)}
          {updated && ` · Updated ${updated}`}
        </span>
      </header>
      {excerpts.length === 0 && <p className="dr-excerpt dr-body-empty">(no text)</p>}
      {excerpts.length > 0 && !showsMatches && <p className="dr-excerpt-note">Opening of the note (no matched passage)</p>}
      {excerpts.map((excerpt, index) => <ExcerptText key={index} excerpt={excerpt} />)}
      {omittedMatchCount > 0 && (
        <p className="dr-excerpt-note">{omittedMatchCount} more matched {omittedMatchCount === 1 ? 'passage' : 'passages'}</p>
      )}
      <button
        type="button"
        className="btn btn--ghost dr-show-context"
        aria-label={`Show context: ${title}`}
        onClick={onShowContext}
      >
        Show context
      </button>
    </section>
  );
}

export function DuplicatePairExcerpts({ sides, onShowContext }: {
  sides: ComparedSide[];
  onShowContext: (note: NoteDto) => void;
}) {
  return (
    <div className="dr-excerpts" role="region" tabIndex={0} aria-label="Matched passages">
      {sides.map((side) => (
        <ExcerptSide key={side.note.id} side={side} onShowContext={() => onShowContext(side.note)} />
      ))}
    </div>
  );
}
