import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

// Guards against `var(--x)` references to custom properties nothing defines. An undefined
// variable silently resolves to its fallback or to `initial`, which is how --color-danger and
// --surface-2 shipped unnoticed. A name counts as declared when it is:
//   - a `--x:` declaration in any CSS file under src/,
//   - a quoted '--x' in theme/themes.ts (theme map keys and TOKEN_KEYS), or
//   - a quoted '--x' used as a style-object key or passed to setProperty() in TS/TSX.

const SOURCE_ROOT = fileURLToPath(new URL('../src/', import.meta.url));
const THEMES_FILE = path.join(SOURCE_ROOT, 'theme', 'themes.ts');

// Names that are only ever set with a computed key (e.g. `setProperty(\`--${name}\`)`) cannot be
// found by a literal scan. The list is empty today: every runtime-set variable uses a literal name.
const DYNAMICALLY_SET_VARIABLE_ALLOWLIST: ReadonlySet<string> = new Set<string>([]);

const CUSTOM_PROPERTY_NAME_PATTERN = '--[A-Za-z0-9_-]+';

function listSourceFilesWithExtensions(directory: string, extensions: readonly string[]): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const entryPath = path.join(directory, entry.name);
    if (entry.isDirectory()) return listSourceFilesWithExtensions(entryPath, extensions);
    return extensions.some((extension) => entry.name.endsWith(extension)) ? [entryPath] : [];
  });
}

function collectMatches(text: string, pattern: RegExp, captureGroupIndex = 1): string[] {
  return [...text.matchAll(pattern)].map((match) => match[captureGroupIndex]);
}

function collectDeclaredCustomProperties(sourceFiles: readonly string[]): Set<string> {
  const declared = new Set<string>();
  const cssDeclarationPattern = new RegExp(`(?:^|[\\s;{}])(${CUSTOM_PROPERTY_NAME_PATTERN})\\s*:`, 'gm');
  const quotedLiteralPattern = new RegExp(`['"\`](${CUSTOM_PROPERTY_NAME_PATTERN})['"\`]`, 'g');
  const styleKeyOrSetPropertyPattern = new RegExp(
    `['"\`](${CUSTOM_PROPERTY_NAME_PATTERN})['"\`]\\s*:|setProperty\\(\\s*['"\`](${CUSTOM_PROPERTY_NAME_PATTERN})['"\`]`,
    'g',
  );

  for (const file of sourceFiles) {
    const text = readFileSync(file, 'utf8');
    if (file.endsWith('.css')) {
      collectMatches(text, cssDeclarationPattern).forEach((name) => declared.add(name));
    } else if (file === THEMES_FILE) {
      collectMatches(text, quotedLiteralPattern).forEach((name) => declared.add(name));
    } else {
      for (const match of text.matchAll(styleKeyOrSetPropertyPattern)) {
        declared.add(match[1] ?? match[2]);
      }
    }
  }
  return declared;
}

test('every var(--x) under src/ refers to a custom property that is declared', () => {
  const sourceFiles = listSourceFilesWithExtensions(SOURCE_ROOT, ['.css', '.ts', '.tsx']);
  const declared = collectDeclaredCustomProperties(sourceFiles);
  const usagePattern = new RegExp(`var\\(\\s*(${CUSTOM_PROPERTY_NAME_PATTERN})`, 'g');

  const undeclaredUsages: string[] = [];
  let usageCount = 0;
  for (const file of sourceFiles) {
    const text = readFileSync(file, 'utf8');
    for (const name of collectMatches(text, usagePattern)) {
      usageCount += 1;
      if (!declared.has(name) && !DYNAMICALLY_SET_VARIABLE_ALLOWLIST.has(name)) {
        undeclaredUsages.push(`${path.relative(SOURCE_ROOT, file)}: var(${name})`);
      }
    }
  }

  // Guard against the scan silently matching nothing (e.g. a path change), which would pass vacuously.
  assert.ok(declared.has('--color-error'), 'expected --color-error to be found as declared');
  assert.ok(usageCount > 100, `expected many var() usages, found ${usageCount}`);
  assert.deepEqual([...new Set(undeclaredUsages)].sort(), []);
});
