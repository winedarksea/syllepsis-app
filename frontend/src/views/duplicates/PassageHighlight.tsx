// A note body as plain text with its matched passages marked, and within them the words the other
// note does not have (see passageHighlightSegments.ts).

import { highlightSegments, type BodySegment, type HighlightedPassage } from './passageHighlightSegments';
import './WordingDifference.css';

export function HighlightedSegments({ segments }: { segments: readonly BodySegment[] }) {
  return segments.map((segment, index) => {
    const classNames = [segment.isMatch && 'dr-match', segment.isDifference && 'wording-difference'].filter(Boolean);
    return classNames.length > 0
      ? <mark key={index} className={classNames.join(' ')}>{segment.text}</mark>
      : <span key={index}>{segment.text}</span>;
  });
}

export function PassageHighlight({ body, passages, differences }: {
  body: string;
  passages: HighlightedPassage[];
  differences: HighlightedPassage[];
}) {
  if (body.trim() === '') return <p className="dr-body dr-body-empty">(no text)</p>;
  return (
    <pre className="dr-body"><HighlightedSegments segments={highlightSegments(body, passages, differences)} /></pre>
  );
}
