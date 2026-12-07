import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { BUNDLED_MODEL_IDS } from '../../scripts/bundled-model-ids.mjs';

// The installer bundles exactly the models the app provisions at startup: the id list the
// bundling scripts use must name the Rust constants' ids, and nothing else.
const MANIFEST_SOURCE = new URL('../../crates/syllepsis-core/src/onnx/manifest.rs', import.meta.url);

function rustStringConstant(source: string, name: string): string {
  const match = source.match(new RegExp(`pub const ${name}: &str = "([^"]+)";`));
  assert.ok(match, `${name} not found in manifest.rs`);
  return match[1];
}

test('bundled model ids match the embedder and LLM ids in the Rust manifest', () => {
  const source = readFileSync(MANIFEST_SOURCE, 'utf8');
  const expected = [
    rustStringConstant(source, 'EMBEDDINGGEMMA_ID'),
    rustStringConstant(source, 'BUNDLED_LLM_ID'),
  ];
  assert.deepEqual([...BUNDLED_MODEL_IDS].sort(), expected.sort());
});
