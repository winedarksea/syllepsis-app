import assert from 'node:assert/strict';
import test from 'node:test';
import { readTokensCss, sourceCssFiles } from './cssSourceScan.ts';

// One stacking ladder lives in theme/tokens.css. A raw z-index number elsewhere is how floating
// chrome (the phone menu toggle, the LLM job tray) once ended up above modal dialogs.

const Z_INDEX_DECLARATION = /z-index\s*:\s*([^;]+);/g;
const LADDER_TOKEN_DECLARATION = /(--z-[a-z0-9-]+)\s*:\s*(-?\d+)\s*;/g;
// Keywords are not positions on the ladder; `auto` lets a docked panel drop its floating layer.
const NON_LADDER_KEYWORDS = new Set(['auto', 'inherit', 'initial', 'unset']);

function ladderTokens(): Map<string, number> {
  return new Map([...readTokensCss().matchAll(LADDER_TOKEN_DECLARATION)].map((m) => [m[1], Number(m[2])]));
}

test('every z-index in the app CSS uses a --z-* token from the ladder', () => {
  const ladder = ladderTokens();
  const offenders: string[] = [];
  let declarationCount = 0;
  for (const file of sourceCssFiles()) {
    if (file.relativePath === 'theme/tokens.css') continue;
    for (const match of file.text.matchAll(Z_INDEX_DECLARATION)) {
      declarationCount += 1;
      const value = match[1].trim();
      if (NON_LADDER_KEYWORDS.has(value)) continue;
      const token = /^var\((--z-[a-z0-9-]+)\)$/.exec(value)?.[1];
      if (!token || !ladder.has(token)) offenders.push(`${file.relativePath}: z-index: ${value}`);
    }
  }
  assert.ok(declarationCount > 10, `expected many z-index declarations, found ${declarationCount}`);
  assert.deepEqual(offenders, []);
});

test('no inline zIndex number in TS/TSX bypasses the ladder', () => {
  const offenders = sourceCssFiles({ extensions: ['.ts', '.tsx'] })
    .filter((file) => !file.relativePath.includes('.test.'))
    .filter((file) => /zIndex\s*:\s*-?\d/.test(file.text))
    .map((file) => file.relativePath);
  assert.deepEqual(offenders, []);
});

test('the ladder is declared lowest first so it reads as one ordered list', () => {
  const values = [...ladderTokens().values()];
  const sorted = [...values].sort((a, b) => a - b);
  assert.deepEqual(values, sorted);
});

test('modal layers keep their order and floating chrome stays under every dialog', () => {
  const ladder = ladderTokens();
  const layer = (name: string): number => {
    const value = ladder.get(name);
    assert.notEqual(value, undefined, `${name} is not on the ladder`);
    return value as number;
  };
  assert.ok(layer('--z-dialog') < layer('--z-confirm-dialog'));
  assert.ok(layer('--z-confirm-dialog') < layer('--z-toast'));
  assert.ok(layer('--z-toast') < layer('--z-pin-unlock-dialog'));
  assert.equal(layer('--z-mass-deletion-dialog'), layer('--z-pin-unlock-dialog'));

  const modalLayers = new Set([
    '--z-dialog', '--z-confirm-dialog', '--z-toast', '--z-pin-unlock-dialog', '--z-mass-deletion-dialog',
  ]);
  const chromeAboveDialogs = [...ladder]
    .filter(([name, value]) => !modalLayers.has(name) && value >= layer('--z-dialog'))
    .map(([name]) => name);
  assert.deepEqual(chromeAboveDialogs, []);
});

test('the phone drawer covers its backdrop, which covers the unsaved-edit notice', () => {
  const ladder = ladderTokens();
  assert.ok((ladder.get('--z-mobile-sidebar') ?? 0) > (ladder.get('--z-mobile-sidebar-backdrop') ?? 0));
  assert.ok((ladder.get('--z-mobile-sidebar-backdrop') ?? 0) > (ladder.get('--z-unsaved-edit-notice') ?? 0));
});
