// The rail reads a note body with a real CommonMark lexer (marked), not line regexes: core reads
// headings and links with pulldown-cmark and Read mode shows what it renders, so setext headings,
// headings inside quotes and list items, indented code, autolinks and reference links must all
// count exactly as they do there. Shared by the Outline and the "Links to" list.

import { Lexer, type Token, type Tokens } from 'marked';

/** The body's block tokens. Their `raw`s join to the lexed text (line endings normalised). */
export function lexNoteMarkdown(markdown: string): Token[] {
  return new Lexer().lex(markdown);
}

/** Tokens nested in `token`: inline content, list items and table cells. */
export function childTokens(token: Token): Token[] {
  switch (token.type) {
    case 'list':
      return (token as Tokens.List).items;
    case 'table': {
      const table = token as Tokens.Table;
      return [...table.header, ...table.rows.flat()].flatMap((cell) => cell.tokens);
    }
    default:
      return 'tokens' in token && Array.isArray(token.tokens) ? token.tokens : [];
  }
}

let entityDecoder: HTMLTextAreaElement | null = null;

/** `&amp;`, `&#35;` and friends as the rendered page shows them. A textarea parses its content as
 * text only (no elements), so this decodes entities and nothing else. */
export function decodeHtmlEntities(text: string): string {
  if (!text.includes('&')) return text;
  entityDecoder ??= document.createElement('textarea');
  entityDecoder.innerHTML = text;
  return entityDecoder.value;
}

/** The words inline `tokens` show on screen: text, code and link text. Images and HTML tags add
 * none (an image's alt is not part of the heading's textContent). */
export function visibleInlineText(tokens: readonly Token[]): string {
  return tokens.map((token) => {
    switch (token.type) {
      case 'text':
        return 'tokens' in token && Array.isArray(token.tokens)
          ? visibleInlineText(token.tokens)
          : decodeHtmlEntities((token as Tokens.Text).text);
      case 'escape':
      case 'codespan':
        return (token as Tokens.Escape | Tokens.Codespan).text;
      case 'image':
      case 'html':
      case 'br':
        return '';
      default:
        return visibleInlineText(childTokens(token));
    }
  }).join('');
}
