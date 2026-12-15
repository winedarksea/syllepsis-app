// Text the rendered note hides: `%%author comments%%`, HTML comments and `||cloze||` answers. Any
// title, preview or excerpt taken from raw markdown must drop them first. The twin of core's
// `strip_comments` and `mask_clozes` (markdown/dialect.rs), which its own first-line labels use.

const CLOSED_COMMENTS = /%%[\s\S]*?%%|<!--[\s\S]*?-->/g;
// List bodies arrive cut to a preview, sometimes inside a comment. Only after whitespace, so
// "50%% off" stays text.
const COMMENT_CUT_SHORT = /(^|\s)(%%|<!--)[\s\S]*$/;
const CLOZE_SPANS = /\|\|.+?\|\|/g;
export const MASKED_CLOZE_TEXT = '…';

/** core `mask_clozes`. On whole text only: a cut can lose the closing `||`. */
export function maskClozes(text: string): string {
  return text.replace(CLOZE_SPANS, MASKED_CLOZE_TEXT);
}

/** `markdown` without its comments, the one a list preview was cut inside included. */
export function withoutComments(markdown: string): string {
  return markdown.replace(CLOSED_COMMENTS, '').replace(COMMENT_CUT_SHORT, '$1');
}

export function withoutHiddenMarkup(markdown: string): string {
  return maskClozes(withoutComments(markdown));
}
