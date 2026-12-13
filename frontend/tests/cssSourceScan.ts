import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// Shared reader for the stylesheet guard tests: lists source files under src/ and splits CSS
// into flat rule blocks. Media and container queries are unwrapped, so a rule inside one is
// reported like any other; comments are dropped so commented-out declarations never count.

export const SOURCE_ROOT = fileURLToPath(new URL('../src/', import.meta.url));

export interface SourceFile {
  relativePath: string;
  text: string;
}

export interface CssRuleBlock {
  selector: string;
  body: string;
}

function listFiles(directory: string, extensions: readonly string[]): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const entryPath = path.join(directory, entry.name);
    if (entry.isDirectory()) return listFiles(entryPath, extensions);
    return extensions.some((extension) => entry.name.endsWith(extension)) ? [entryPath] : [];
  });
}

export function sourceCssFiles(options: { extensions?: readonly string[] } = {}): SourceFile[] {
  const extensions = options.extensions ?? ['.css'];
  return listFiles(SOURCE_ROOT, extensions).map((file) => ({
    relativePath: path.relative(SOURCE_ROOT, file).split(path.sep).join('/'),
    text: readFileSync(file, 'utf8'),
  }));
}

export function readTokensCss(): string {
  return readFileSync(path.join(SOURCE_ROOT, 'theme', 'tokens.css'), 'utf8');
}

export function stripCssComments(text: string): string {
  return text.replace(/\/\*[\s\S]*?\*\//g, '');
}

/** Innermost `selector { body }` blocks; at-rule wrappers are skipped, their rules kept. */
export function cssRuleBlocks(cssText: string): CssRuleBlock[] {
  const text = stripCssComments(cssText);
  const blocks: CssRuleBlock[] = [];
  const openBraceStack: number[] = [];
  for (let index = 0; index < text.length; index += 1) {
    const character = text[index];
    if (character === '{') {
      openBraceStack.push(index);
    } else if (character === '}') {
      const openIndex = openBraceStack.pop();
      if (openIndex === undefined) continue;
      const body = text.slice(openIndex + 1, index);
      if (!body.includes('{')) {
        const preludeBegin = Math.max(
          text.lastIndexOf('}', openIndex),
          text.lastIndexOf('{', openIndex - 1),
          text.lastIndexOf(';', openIndex),
        ) + 1;
        const selector = text.slice(preludeBegin, openIndex).trim();
        if (!selector.startsWith('@')) blocks.push({ selector, body });
      }
    }
  }
  return blocks;
}

/** Every selector in a comma-separated selector list, trimmed. */
export function selectorList(selector: string): string[] {
  return selector.split(',').map((part) => part.trim()).filter(Boolean);
}
