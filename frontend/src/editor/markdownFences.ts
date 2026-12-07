// Backtick fence rules shared by plugin fences (pluginCodeTransformer) and the source memo's line
// mapping (noteBlockSourceMemo). They follow Lexical's CODE import: a fence of n backticks closes at
// the first later line holding only n or more backticks (indent allowed), runs to the end of the
// note when unclosed, and closes on its own line when that line ends with n or more backticks.

const FENCE_OPENING = /^([ \t]*`{3,})/;
/** A line that would close a fence of three or more backticks, as written by export. */
const FENCE_CLOSING_LIKE_LINE = /^[ \t]*(`{3,})\s*$/;
const MINIMUM_FENCE_LENGTH = 3;

/** Matches a line closing a fence opened with `fenceLength` backticks. */
export function closingFenceRegExp(fenceLength: number): RegExp {
  return new RegExp(`^[ \\t]*\`{${fenceLength},}$`);
}

/** Number of source lines taken by the fenced block opening at `startLineIndex`, or null when that
 *  line opens no fence. */
export function fencedBlockSourceLineCount(sourceLines: readonly string[], startLineIndex: number): number | null {
  const opening = FENCE_OPENING.exec(sourceLines[startLineIndex] ?? '');
  if (opening === null) return null;
  const fenceLength = opening[1].trim().length;
  const afterFence = sourceLines[startLineIndex].slice(opening[1].length);
  if (new RegExp(`\`{${fenceLength},}$`).test(afterFence)) return 1;
  const closingFence = closingFenceRegExp(fenceLength);
  for (let lineIndex = startLineIndex + 1; lineIndex < sourceLines.length; lineIndex++) {
    if (closingFence.test(sourceLines[lineIndex])) return lineIndex - startLineIndex + 1;
  }
  return sourceLines.length - startLineIndex;
}

/** The shortest fence (three or more backticks) that no line of `code` could close. */
export function fenceForCode(code: string): string {
  let longestClosingLikeRun = 0;
  for (const line of code.split('\n')) {
    const closingLike = FENCE_CLOSING_LIKE_LINE.exec(line);
    if (closingLike) longestClosingLikeRun = Math.max(longestClosingLikeRun, closingLike[1].length);
  }
  return '`'.repeat(Math.max(MINIMUM_FENCE_LENGTH, longestClosingLikeRun + 1));
}
