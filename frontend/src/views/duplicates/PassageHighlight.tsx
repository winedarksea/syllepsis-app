// A note body as plain text with its matched passages marked (see passageHighlightSegments.ts).

import { highlightSegments, type HighlightedPassage } from './passageHighlightSegments';

export function PassageHighlight({ body, passages }: { body: string; passages: HighlightedPassage[] }) {
  if (body.trim() === '') return <p className="dr-body dr-body-empty">(no text)</p>;
  return (
    <pre className="dr-body">
      {highlightSegments(body, passages).map((segment, index) =>
        segment.isMatch ? (
          <mark key={index} className="dr-match">{segment.text}</mark>
        ) : (
          <span key={index}>{segment.text}</span>
        ),
      )}
    </pre>
  );
}
