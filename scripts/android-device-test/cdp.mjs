// Tiny CDP driver for the app's Android WebView.
// usage: node cdp.mjs <cmd> [args]
//   shot <name>            screenshot -> shots/<name>.png (+ console errors since connect)
//   eval <js>              evaluate expression in page, print JSON
//   click <selector>       playwright selector (css, text=..., role=...)
//   type <selector> <text> fill/type text
//   mem                    performance.memory + DOM node count
//   setup                  (re)forward devtools socket for current pid
//   nav <label> [waitMs]   click the first button/link whose text or aria-label ends with label
//   overflow [statusBarPx] list interactive elements cut off at the edges or under the status bar
//   buttons                list visible buttons with their size and position
//   switch [A|B|C|all] [reps] [--json] [--dom]
//                          note-switch latency (tap -> body/list paint, from frontend performance marks)
//                          A: Next x10 in read mode. B: open list item i, Back, x5 (rep i opens item i, 0-based).
//                          C: edit mode, type 'cdp' into the note, wait for autosave, Next x5 (leaves 'cdp' in each note).
//                          Start from the Notebox list or an open note. reps overrides the per-scenario default.
//                          Also prints per-command IPC timings (needs the frontend syllepsis.ipcTiming hook).
//                          --dom: end the timing when the DOM shows the content (body/title text changed,
//                          Notebox cards present) instead of at the paint marks, so builds without the
//                          marks can be compared on equal terms.
// Debug builds only: release builds expose no WebView DevTools socket (use ua.py there).
import { chromium } from 'playwright-core';
import { execSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';

const PORT = 9222;
function forward() {
  const pid = execSync('adb shell pidof com.syllepsis.app').toString().trim();
  if (!pid) throw new Error('app not running');
  execSync(`adb forward tcp:${PORT} localabstract:webview_devtools_remote_${pid}`);
  return pid;
}

// ---- switch: note-switch latency benchmark ----
// Latency = performance mark time - tap time. The tap time is read inside the page right before
// el.click(), so the CDP round-trip is excluded. Marks come from the frontend contract.
const SWITCH_SCENARIOS = ['A', 'B', 'C'];
const SWITCH_DEFAULT_REPS = { A: 10, B: 5, C: 5 };
const SWITCH_MARK_TIMEOUT_MS = 15000;  // max wait for the paint mark after a tap
const SWITCH_SETUP_TIMEOUT_MS = 10000; // max wait for unmeasured navigation (open, back, mode switch)
const SWITCH_AUTOSAVE_WAIT_MS = 2000;  // autosave fires 1.5 s after typing; wait past it so Next does not race the save
const SWITCH_TYPED_TEXT = 'cdp';
const SWITCH_MARK = { noteBody: 'note-body-visible', listView: 'list-view-visible' };
const SWITCH_IPC_FLAG = 'syllepsis.ipcTiming';
// Selectors. Compact layout (editor narrower than 900 CSS px, i.e. phones) hides the header's
// Prev/Next buttons and puts them in the More menu; the wide layout has no More-menu Next item.
const SWITCH_SEL = {
  back: 'button[aria-label="Back"]',                      // EditorHeader.tsx: .editor-header-back, both layouts
  nextWide: 'button[aria-label="Next note"]',             // EditorHeader.tsx: neighbors, wide layout only
  more: 'button[aria-label="More editor actions"]',       // EditorHeader.tsx: More trigger
  menuItem: '[role=menuitem]',                           // EditorHeader.tsx: MenuAction items ("Next" in compact)
  modeTab: '.editor-mode-switcher [role=tab]',           // EditorHeader.tsx: wide-layout Read/Edit/Source tabs
  modeTrigger: 'button[aria-label^="Note mode:"]',       // EditorHeader.tsx: compact mode popover trigger
  modeMenuItem: '[role=menuitemradio]',                  // EditorHeader.tsx: compact mode popover items
  readBody: '.editor-read-body',                         // Editor.tsx: MarkdownRenderer in read mode
  editBody: '.lexical-content-editable',                 // Editor.tsx: Lexical ContentEditable (aria-label "Note body")
  noteboxCard: '.uq-list .uq-card',                      // UnsortedQueue.tsx: role=button cards, open on click
};

const roundMs = (value) => (value === null ? null : Math.round(value * 10) / 10);

function median(sortedAscending) {
  if (sortedAscending.length === 0) return null;
  const mid = sortedAscending.length >> 1;
  return sortedAscending.length % 2 ? sortedAscending[mid] : (sortedAscending[mid - 1] + sortedAscending[mid]) / 2;
}

async function isCompactNoteHeader(page) {
  return (await page.locator(SWITCH_SEL.nextWide).count()) === 0;
}

// Set by `switch --dom`: end timings on DOM content instead of the frontend's paint marks.
let switchUsesDomDetection = false;

function domContentVisibleInPage([markName, signatureBefore, selectors]) {
  if (markName === 'list-view-visible') {
    const card = document.querySelector(selectors.noteboxCard);
    return card && card.offsetParent !== null ? performance.now() : null;
  }
  const body = document.querySelector(selectors.readBody) ?? document.querySelector(selectors.editBody);
  const bodyText = body && body.offsetParent !== null ? (body.textContent ?? '').trim() : '';
  if (!bodyText) return null;
  const title = document.querySelector('.editor-title');
  const signature = `${title?.value ?? title?.textContent ?? ''}\u0000${bodyText}`;
  return signature !== signatureBefore ? performance.now() : null;
}

// Records the tap time in-page and clicks. Returns null when the target is disabled (Next on the last note).
function timedTap(target) {
  return target.evaluate((element, [readBodySelector, editBodySelector]) => {
    if (element.disabled) return null;
    const body = document.querySelector(readBodySelector) ?? document.querySelector(editBodySelector);
    const bodyText = body && body.offsetParent !== null ? (body.textContent ?? '').trim() : '';
    const title = document.querySelector('.editor-title');
    const signatureBefore = bodyText ? `${title?.value ?? title?.textContent ?? ''}\u0000${bodyText}` : '';
    const tapMs = performance.now();
    element.click();
    return { tapMs, signatureBefore };
  }, [SWITCH_SEL.readBody, SWITCH_SEL.editBody], { timeout: SWITCH_SETUP_TIMEOUT_MS });
}

async function measureTapToMark(page, tapTarget, markName) {
  let tap;
  try {
    tap = await timedTap(tapTarget);
  } catch (error) {
    if (error.name === 'TimeoutError') return { latencyMs: null, error: 'tap target not found' };
    throw error;
  }
  if (tap === null) return { latencyMs: null, error: 'tap target disabled' };
  const { tapMs, signatureBefore } = tap;
  try {
    const handle = switchUsesDomDetection
      ? await page.waitForFunction(domContentVisibleInPage, [markName, signatureBefore, SWITCH_SEL], { timeout: SWITCH_MARK_TIMEOUT_MS, polling: 20 })
      : await page.waitForFunction(
        ([name, afterMs]) => performance.getEntriesByName(name, 'mark').find((mark) => mark.startTime > afterMs)?.startTime ?? null,
        [markName, tapMs],
        { timeout: SWITCH_MARK_TIMEOUT_MS, polling: 20 },
      );
    const markMs = await handle.jsonValue();
    return { latencyMs: roundMs(markMs - tapMs), error: null };
  } catch (error) {
    if (error.name === 'TimeoutError') return { latencyMs: null, error: 'timeout' };
    throw error;
  }
}

// Returns the locator to tap for Next. In compact layout it opens the More menu first (unmeasured).
async function nextNoteTapTarget(page) {
  if (!(await isCompactNoteHeader(page))) return page.locator(SWITCH_SEL.nextWide);
  const nextMenuItem = page.locator(SWITCH_SEL.menuItem).filter({ hasText: 'Next' });
  if (!(await nextMenuItem.isVisible())) await page.locator(SWITCH_SEL.more).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
  await nextMenuItem.waitFor({ state: 'visible', timeout: SWITCH_SETUP_TIMEOUT_MS });
  return nextMenuItem;
}

async function ensureNoteOpen(page) {
  if (await page.locator(SWITCH_SEL.back).isVisible()) return;
  const firstCard = page.locator(SWITCH_SEL.noteboxCard).first();
  if (!(await firstCard.isVisible())) throw new Error('switch needs the Notebox list or an open note on screen');
  await firstCard.click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
  await page.locator(SWITCH_SEL.back).waitFor({ state: 'visible', timeout: SWITCH_SETUP_TIMEOUT_MS });
}

async function ensureNoteboxList(page) {
  if (await page.locator(SWITCH_SEL.noteboxCard).first().isVisible()) return;
  if (!(await page.locator(SWITCH_SEL.back).isVisible())) throw new Error('switch needs the Notebox list or an open note on screen');
  await page.locator(SWITCH_SEL.back).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
  await page.locator(SWITCH_SEL.noteboxCard).first().waitFor({ state: 'visible', timeout: SWITCH_SETUP_TIMEOUT_MS });
}

// modeLabel is 'Read' or 'Edit'. Mode is per-note in the app, so callers re-check it when needed.
async function ensureNoteMode(page, modeLabel) {
  const bodySelector = modeLabel === 'Read' ? SWITCH_SEL.readBody : SWITCH_SEL.editBody;
  if (await page.locator(bodySelector).isVisible()) return;
  if (await isCompactNoteHeader(page)) {
    await page.locator(SWITCH_SEL.modeTrigger).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
    await page.locator(SWITCH_SEL.modeMenuItem).filter({ hasText: modeLabel }).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
  } else {
    await page.locator(SWITCH_SEL.modeTab).filter({ hasText: modeLabel }).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
  }
  await page.locator(bodySelector).waitFor({ state: 'visible', timeout: SWITCH_SETUP_TIMEOUT_MS });
}

async function clearIpcLog(page) {
  // Empty the same array in place in case the frontend holds a reference to it.
  await page.evaluate(() => {
    window.__syllepsisIpcTimings = window.__syllepsisIpcTimings ?? [];
    window.__syllepsisIpcTimings.length = 0;
  });
}

// Scenario A: Next x reps in read mode.
async function runSwitchScenarioA(page, reps) {
  await ensureNoteOpen(page);
  await ensureNoteMode(page, 'Read');
  await clearIpcLog(page);
  const entries = [];
  for (let rep = 1; rep <= reps; rep++) {
    const result = await measureTapToMark(page, await nextNoteTapTarget(page), SWITCH_MARK.noteBody);
    entries.push({ rep, ...result });
    if (result.error && result.error !== 'timeout') break;
  }
  return { 'next->body-visible': entries };
}

// Scenario B: open Notebox item i (rep i, 0-based), Back, repeat.
async function runSwitchScenarioB(page, reps) {
  await ensureNoteboxList(page);
  await clearIpcLog(page);
  const openEntries = [];
  const backEntries = [];
  for (let listIndex = 0; listIndex < reps; listIndex++) {
    const cardCount = await page.locator(SWITCH_SEL.noteboxCard).count();
    if (listIndex >= cardCount) {
      openEntries.push({ rep: listIndex + 1, latencyMs: null, error: `list has only ${cardCount} notes` });
      break;
    }
    const open = await measureTapToMark(page, page.locator(SWITCH_SEL.noteboxCard).nth(listIndex), SWITCH_MARK.noteBody);
    openEntries.push({ rep: listIndex + 1, listIndex, ...open });
    if (open.error) break;
    const back = await measureTapToMark(page, page.locator(SWITCH_SEL.back), SWITCH_MARK.listView);
    backEntries.push({ rep: listIndex + 1, ...back });
    if (back.error) break;
  }
  return { 'open->body-visible': openEntries, 'back->list-visible': backEntries };
}

// Scenario C: type into the note, wait past autosave, then Next. Types SWITCH_TYPED_TEXT into each note visited.
async function runSwitchScenarioC(page, reps) {
  await ensureNoteOpen(page);
  await clearIpcLog(page);
  const entries = [];
  for (let rep = 1; rep <= reps; rep++) {
    await ensureNoteMode(page, 'Edit');
    await page.locator(SWITCH_SEL.editBody).click({ timeout: SWITCH_SETUP_TIMEOUT_MS });
    await page.keyboard.type(SWITCH_TYPED_TEXT, { delay: 20 });
    await page.waitForTimeout(SWITCH_AUTOSAVE_WAIT_MS);
    const result = await measureTapToMark(page, await nextNoteTapTarget(page), SWITCH_MARK.noteBody);
    entries.push({ rep, ...result });
    if (result.error && result.error !== 'timeout') break;
  }
  return { 'edited-next->body-visible': entries };
}

const SWITCH_RUNNERS = { A: runSwitchScenarioA, B: runSwitchScenarioB, C: runSwitchScenarioC };

function summarizeLatencySeries(entries) {
  const samples = entries.map((entry) => entry.latencyMs).filter((value) => value !== null).sort((a, b) => a - b);
  return {
    reps: entries.length,
    ok: samples.length,
    timeouts: entries.filter((entry) => entry.error === 'timeout').length,
    medianMs: roundMs(median(samples)),
    maxMs: samples.length ? roundMs(samples[samples.length - 1]) : null,
    otherErrors: [...new Set(entries.map((entry) => entry.error).filter((error) => error && error !== 'timeout'))],
  };
}

function summarizeIpcTimings(timings) {
  const byCommand = new Map();
  for (const timing of timings) {
    const entry = byCommand.get(timing.cmd) ?? { cmd: timing.cmd, failed: 0, durations: [] };
    entry.durations.push(timing.durationMs);
    if (!timing.ok) entry.failed += 1;
    byCommand.set(timing.cmd, entry);
  }
  return [...byCommand.values()]
    .map(({ cmd, failed, durations }) => {
      const sorted = [...durations].sort((a, b) => a - b);
      const totalMs = durations.reduce((sum, value) => sum + value, 0);
      return { cmd, count: sorted.length, failed, medianMs: roundMs(median(sorted)), maxMs: roundMs(sorted[sorted.length - 1]), totalMs: roundMs(totalMs) };
    })
    .sort((a, b) => b.totalMs - a.totalMs);
}

function printSwitchResult(result) {
  const formatMs = (value) => (value === null ? 'n/a' : `${value} ms`);
  console.log(`\n== Scenario ${result.scenario} (${result.reps} reps requested) ==`);
  for (const [seriesName, { summary }] of Object.entries(result.series)) {
    const errorNote = summary.otherErrors.length ? `, errors: ${summary.otherErrors.join('; ')}` : '';
    console.log(`${seriesName}: median ${formatMs(summary.medianMs)}, max ${formatMs(summary.maxMs)}, ok ${summary.ok}/${summary.reps}, timeouts ${summary.timeouts}${errorNote}`);
  }
  if (result.ipcTimings.length === 0) {
    console.log('IPC: no timings recorded (is syllepsis.ipcTiming honoured by this build?)');
  } else {
    console.log(`IPC: ${result.ipcTimings.length} calls, by total time:`);
    console.table(result.ipc);
  }
}

async function runSwitchCommand(page, rawArgs) {
  const jsonOutput = rawArgs.includes('--json');
  switchUsesDomDetection = rawArgs.includes('--dom');
  const positional = rawArgs.filter((arg) => !arg.startsWith('--'));
  const requested = (positional[0] ?? 'all').toUpperCase();
  const scenarios = requested === 'ALL' ? SWITCH_SCENARIOS : [requested];
  if (!scenarios.every((scenario) => SWITCH_SCENARIOS.includes(scenario))) throw new Error(`scenario must be A, B, C or all (got ${positional[0]})`);
  const repsOverride = positional[1] === undefined ? null : Number(positional[1]);
  if (repsOverride !== null && !(Number.isInteger(repsOverride) && repsOverride > 0)) throw new Error(`reps must be a positive integer (got ${positional[1]})`);

  const results = [];
  await page.evaluate((flag) => localStorage.setItem(flag, '1'), SWITCH_IPC_FLAG);
  try {
    for (const scenario of scenarios) {
      const reps = repsOverride ?? SWITCH_DEFAULT_REPS[scenario];
      const rawSeries = await SWITCH_RUNNERS[scenario](page, reps);
      const ipcTimings = await page.evaluate(() => window.__syllepsisIpcTimings ?? []);
      const series = Object.fromEntries(Object.entries(rawSeries).map(([name, entries]) => [name, { entries, summary: summarizeLatencySeries(entries) }]));
      const result = { scenario, reps, series, ipc: summarizeIpcTimings(ipcTimings), ipcTimings };
      results.push(result);
      printSwitchResult(result);
    }
  } finally {
    await page.evaluate((flag) => localStorage.removeItem(flag), SWITCH_IPC_FLAG).catch(() => {});
  }
  if (jsonOutput) console.log(JSON.stringify(results, null, 1));
}

const [cmd, ...args] = process.argv.slice(2);
if (cmd === 'setup') { console.log('pid', forward()); process.exit(0); }
forward();
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
const ctx = browser.contexts()[0];
const page = ctx.pages().find(p => !p.url().startsWith('devtools')) ?? ctx.pages()[0];
const errors = [];
page.on('console', m => { if (m.type() === 'error' || m.type() === 'warning') errors.push(`${m.type()}: ${m.text()}`); });
page.on('pageerror', e => errors.push(`pageerror: ${e.message}`));

try {
  if (cmd === 'shot') {
    mkdirSync('shots', { recursive: true });
    await page.waitForTimeout(Number(args[1] ?? 500));
    await page.screenshot({ path: `shots/${args[0]}.png` });
    console.log('saved', `shots/${args[0]}.png`, page.url());
  } else if (cmd === 'eval') {
    const r = await page.evaluate(args[0]);
    console.log(JSON.stringify(r, null, 1));
  } else if (cmd === 'click') {
    try { await page.locator(args[0]).first().click({ timeout: 3000 }); }
    catch { await page.locator(args[0]).first().click({ timeout: 3000, force: true }); console.log('(forced)'); }
    await page.waitForTimeout(600);
    console.log('clicked');
  } else if (cmd === 'type') {
    const loc = page.locator(args[0]).first();
    await loc.click({ timeout: 5000 });
    await page.keyboard.type(args[1], { delay: 20 });
    console.log('typed');
  } else if (cmd === 'nav') {
    const ok = await page.evaluate((t) => {
      const el = [...document.querySelectorAll('button,a,[role=button],[role=tab]')].find(e => (e.textContent || '').trim().replace(/[\d,+]+$/, '').endsWith(t) || e.getAttribute('aria-label') === t);
      if (el) { el.click(); return true; } return false;
    }, args[0]);
    await page.waitForTimeout(Number(args[1] ?? 1500));
    console.log(ok ? 'nav ok' : 'NAV TARGET NOT FOUND');
  } else if (cmd === 'overflow') {
    // Interactive elements cut off by the right/left edge, or drawn in the status-bar band.
    const r = await page.evaluate((statusBarCssPx) => {
      const out = [];
      for (const e of document.querySelectorAll('button,a,input,select,textarea,[role=button],[role=tab]')) {
        if (e.offsetParent === null) continue;
        const b = e.getBoundingClientRect();
        if (b.width === 0 || b.height === 0) continue;
        // skip elements inside a horizontally scrolling container that is itself on-screen
        let scroller = e.parentElement, inScroller = false;
        while (scroller) { const cs = getComputedStyle(scroller); if (/(auto|scroll)/.test(cs.overflowX) && scroller.scrollWidth > scroller.clientWidth) { inScroller = true; break; } scroller = scroller.parentElement; }
        const sidebarClosed = e.closest('.sidebar') && !e.closest('.sidebar.mobile-open');
        if (sidebarClosed) continue;
        const label = (e.getAttribute('aria-label') || e.textContent || e.placeholder || e.tagName).trim().slice(0, 30);
        const issues = [];
        if (b.right > innerWidth + 1) issues.push(`right+${Math.round(b.right - innerWidth)}`);
        if (b.left < -1) issues.push(`left${Math.round(b.left)}`);
        if (b.top < statusBarCssPx && b.bottom > 0) issues.push(`statusbar(top=${Math.round(b.top)})`);
        if (issues.length) out.push(`${label} [${issues.join(',')}]${inScroller ? ' (in h-scroller)' : ''}`);
      }
      return out;
    }, Number(args[0] ?? 24));
    console.log(r.join('\n') || '(none)');
  } else if (cmd === 'mem') {
    const r = await page.evaluate(() => ({
      jsHeapUsedMB: performance.memory ? +(performance.memory.usedJSHeapSize / 1048576).toFixed(1) : null,
      jsHeapTotalMB: performance.memory ? +(performance.memory.totalJSHeapSize / 1048576).toFixed(1) : null,
      domNodes: document.getElementsByTagName('*').length,
      viewport: [innerWidth, innerHeight, devicePixelRatio],
    }));
    console.log(JSON.stringify(r));
  } else if (cmd === 'buttons') {
    const r = await page.evaluate(() => [...document.querySelectorAll('button,a,[role=button],[role=tab]')]
      .filter(e => e.offsetParent !== null)
      .map(e => { const b = e.getBoundingClientRect(); return `${(e.getAttribute('aria-label') || e.textContent || '').trim().slice(0, 40)} | ${Math.round(b.width)}x${Math.round(b.height)} @${Math.round(b.x)},${Math.round(b.y)}`; }));
    console.log(r.join('\n'));
  } else if (cmd === 'switch') {
    await runSwitchCommand(page, args);
  }
  await page.waitForTimeout(200);
  if (errors.length) console.log('CONSOLE:\n' + errors.join('\n'));
} finally {
  await browser.close().catch(() => {});
}
