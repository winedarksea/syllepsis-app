import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import {
  SOURCE_ROOT, cssRuleBlocks, readTokensCss, selectorList, sourceCssFiles, type CssRuleBlock,
} from './cssSourceScan.ts';
import { resolveThemeVars } from '../src/theme/themes.ts';

// Guards for the visual token pass: quiet dividers for structure, the border colour for controls,
// mono only for code and ids, a readable meta size, and one shared text-input / select style.

interface LocatedRule extends CssRuleBlock {
  file: string;
}

function allRules(): LocatedRule[] {
  return sourceCssFiles().flatMap((file) =>
    cssRuleBlocks(file.text).map((rule) => ({ ...rule, file: file.relativePath })));
}

function rulesForSelector(selector: string): LocatedRule[] {
  return allRules().filter((rule) => selectorList(rule.selector).includes(selector));
}

function tokenValue(name: string): string | undefined {
  return new RegExp(`${name}\\s*:\\s*([^;]+);`).exec(readTokensCss())?.[1].trim();
}

// Controls keep --color-border so an input or button still reads as something to act on.
const CONTROL_SELECTOR_PATTERN = /(^|[\s>(,])(input|select|textarea)\b|\.btn\b|\.segmented\b|\.sv-input\b/;

test('controls keep the border colour; only rules and containers use the divider', () => {
  const controlsOnDivider = allRules()
    .filter((rule) => selectorList(rule.selector).some((selector) => CONTROL_SELECTOR_PATTERN.test(selector)))
    .filter((rule) => rule.body.includes('var(--color-divider)'))
    .map((rule) => `${rule.file}: ${rule.selector}`);
  assert.deepEqual(controlsOnDivider, []);
});

test('rows, page headers and cards draw their rules with the divider', () => {
  const dividerRuleSelectors = ['.list-row + .list-row', '.page-header', '.rc-card', '.sidebar-footer', '.editor-header'];
  for (const selector of dividerRuleSelectors) {
    const rules = rulesForSelector(selector);
    assert.ok(rules.length > 0, `no rule found for ${selector}`);
    assert.ok(
      rules.some((rule) => /border[a-z-]*:[^;]*var\(--color-divider\)/.test(rule.body)),
      `${selector} should draw its rule with --color-divider`,
    );
  }
  const dividerUsageCount = allRules().filter((rule) => rule.body.includes('var(--color-divider)')).length;
  assert.ok(dividerUsageCount > 50, `expected the divider on many rules, found ${dividerUsageCount}`);
});

test('numeric readouts use tabular sans figures, not the mono voice', () => {
  const readoutSelectors = [
    '.stats-card-value', '.stats-cov-count', '.stats-bar-count', '.dr-list-score', '.dg-sim',
    '.overlap-banner-score', '.gv-threshold-control output', '.tl-tick-label', '.tl-hover-date',
    '.wv-coordinate-grid text', '.sv-about-meta', '.sv-input-num',
  ];
  for (const selector of readoutSelectors) {
    const rules = rulesForSelector(selector);
    assert.ok(rules.length > 0, `no rule found for ${selector}`);
    assert.ok(rules.every((rule) => !rule.body.includes('--font-mono')), `${selector} still uses the mono font`);
    assert.ok(
      rules.some((rule) => /font-variant-numeric:\s*tabular-nums/.test(rule.body)),
      `${selector} should use tabular-nums`,
    );
  }
});

test('meta text is 12px on desktop, keeps 11px on phone, and the plain row meta line uses it', () => {
  assert.equal(tokenValue('--font-size-meta'), '12px');
  assert.match(readTokensCss(), /@media \(max-width: 640px\)\s*\{\s*:root\s*\{\s*--font-size-meta:\s*11px;/);
  // xs stays for compact shapes (badges, chips, eyebrow labels), so it must stay smaller.
  assert.equal(tokenValue('--font-size-xs'), '11px');
  for (const selector of ['.list-row__meta-line', '.list-row__meta', '.save-status', '.editor-rail-row-meta']) {
    const rules = rulesForSelector(selector);
    assert.ok(
      rules.some((rule) => rule.body.includes('font-size: var(--font-size-meta)')),
      `${selector} should use --font-size-meta`,
    );
  }
});

test('list rows read as title 16px, preview 14px, and 13px on the facts line at every width', () => {
  const listRowCss = readFileSync(path.join(SOURCE_ROOT, 'styles', 'list-row.css'), 'utf8');
  assert.match(listRowCss, /--list-row-title-size:\s*16px;/);
  assert.match(listRowCss, /--list-row-preview-size:\s*14px;/);
  assert.match(listRowCss, /--list-row-facts-size:\s*var\(--font-size-sm\);/);
  assert.equal(tokenValue('--font-size-sm'), '13px');
  for (const [selector, token] of [
    ['.list-row__title', '--list-row-title-size'], ['.list-row__preview', '--list-row-preview-size'],
    ['.list-row__meta-line--facts', '--list-row-facts-size'],
  ]) {
    assert.ok(
      rulesForSelector(selector).some((rule) => rule.body.includes(`font-size: var(${token})`)),
      `${selector} should use ${token}`,
    );
  }
});

test('the shared text-input and select style has zero specificity and loads before view CSS', () => {
  const formControlsCss = readFileSync(path.join(SOURCE_ROOT, 'styles', 'form-controls.css'), 'utf8');
  const rules = cssRuleBlocks(formControlsCss);
  assert.ok(rules.length > 0);
  // :where() keeps specificity at zero so a borderless title field or a dashed chip input wins.
  assert.deepEqual(rules.filter((rule) => !rule.selector.startsWith(':where(')).map((rule) => rule.selector), []);
  const baseRule = rules.find((rule) => rule.selector.includes('textarea'));
  assert.ok(baseRule?.body.includes('border: var(--stroke-hairline) solid var(--color-border)'));
  assert.ok(baseRule?.body.includes('background: var(--color-bg)'));
  // A visual pass only: the shared style must not change pointer feedback on any control.
  assert.doesNotMatch(formControlsCss, /cursor\s*:/);

  const mainSource = readFileSync(path.join(SOURCE_ROOT, 'main.tsx'), 'utf8');
  const formControlsImport = mainSource.indexOf("import './styles/form-controls.css'");
  assert.ok(formControlsImport > mainSource.indexOf("import './index.css'"), 'loads after the theme');
  assert.ok(formControlsImport < mainSource.indexOf("import App from"), 'loads before view CSS');
});

test('view rules for text inputs and selects no longer copy the shared outline', () => {
  // A field styled differently on purpose (the dashed chip input) uses another border and passes.
  const copies = allRules()
    .filter((rule) => !rule.file.startsWith('styles/form-controls'))
    .filter((rule) => selectorList(rule.selector).some((selector) => /(^|[\s>])(input|select|textarea)\b/.test(selector)))
    .filter((rule) => /border:\s*(1px|var\(--stroke-hairline\)) solid var\(--color-border\)/.test(rule.body))
    .map((rule) => `${rule.file}: ${rule.selector}`);
  assert.deepEqual(copies, []);
});

test('the base light and dark stylesheets match the Nordic theme map for border and divider', () => {
  for (const mode of ['light', 'dark'] as const) {
    const stylesheet = readFileSync(path.join(SOURCE_ROOT, 'theme', `${mode}.css`), 'utf8');
    const nordicTokens = resolveThemeVars('nordic', mode, []);
    for (const name of ['--color-border', '--color-divider']) {
      const declared = new RegExp(`${name}\\s*:\\s*([^;]+);`).exec(stylesheet)?.[1].trim();
      assert.equal(declared, nordicTokens[name], `${mode}.css ${name}`);
    }
  }
});
