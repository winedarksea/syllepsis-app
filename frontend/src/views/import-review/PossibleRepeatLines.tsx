// What a Notebox row says about a possible repeat: how the two wordings relate, and which note the
// other one is. One row stands for the pair.

import type { PossibleRepeat } from '../../types';
import { WordingRelationText } from '../duplicates/WordingRelationText';

const UNTITLED_MATCH_TITLE = 'Untitled note';

function matchOrigin(repeat: PossibleRepeat): string {
  if (repeat.match_is_same_pair) return 'this import';
  if (repeat.match_import_label === null) return 'already in this book';
  return repeat.match_import_label || 'another import';
}

export function PossibleRepeatLines({ repeat, id }: { repeat: PossibleRepeat; id: string }) {
  return (
    <span className="possible-repeat" id={id}>
      <span className="possible-repeat__relation">
        <WordingRelationText relation={repeat.relation} difference={repeat.difference} />
      </span>
      <span className="possible-repeat__origin">
        With “{repeat.match_title.trim() || UNTITLED_MATCH_TITLE}” · {matchOrigin(repeat)}
      </span>
    </span>
  );
}
