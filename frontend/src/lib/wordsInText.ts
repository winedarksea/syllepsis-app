/** The words of `text` (runs of letters and digits, in any script), in order and case as written.
 * One splitting rule for query highlighting, passage landing and table previews. */
export function wordsInText(text: string): string[] {
  return text.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}
