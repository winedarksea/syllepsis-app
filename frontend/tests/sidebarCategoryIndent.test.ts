import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// jsdom maps neither logical longhands against shorthands nor calc()/var(), so a component test
// can't show this cascade; check the stylesheet instead. The category indent rule must
// out-specify `.sidebar-item` (one class), whose `padding` shorthand would otherwise reset
// padding-inline-start and flatten the tree.
test('sidebar category indent rule outranks the .sidebar-item padding shorthand', () => {
  const sidebarCss = readFileSync(new URL('../src/components/Sidebar.css', import.meta.url), 'utf8');
  const indentRule = /([^{}]+)\{[^}]*padding-inline-start:\s*calc\([^}]*--sidebar-category-depth/.exec(sidebarCss);
  assert.ok(indentRule, 'no padding-inline-start rule uses --sidebar-category-depth');
  const indentSelector = indentRule[1].replace(/\/\*[\s\S]*?\*\//g, '').trim();
  assert.ok(indentSelector.includes('.sidebar-category-item'), indentSelector);
  assert.ok((indentSelector.match(/\.[\w-]+/g) ?? []).length > 1, `selector too weak: ${indentSelector}`);
});
