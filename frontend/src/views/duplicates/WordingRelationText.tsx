// "Different values · 10° and 20°": one line saying how two notes' wording relates.

import { wordingRelationParts } from './wordingRelation';
import type { WordingDifference, WordingRelation } from '../../types';
import './WordingDifference.css';

export function WordingRelationText({ relation, difference }: {
  relation: WordingRelation | null | undefined;
  difference: WordingDifference | null | undefined;
}) {
  const parts = wordingRelationParts(relation, difference);
  return (
    <>
      {parts.label}
      {parts.difference.length > 0 && ' · '}
      {parts.difference.map((part, index) => (part.isDifference
        ? <mark key={index} className="wording-difference">{part.text}</mark>
        : <span key={index}>{part.text}</span>))}
    </>
  );
}
