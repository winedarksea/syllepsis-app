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
  }
  await page.waitForTimeout(200);
  if (errors.length) console.log('CONSOLE:\n' + errors.join('\n'));
} finally {
  await browser.close().catch(() => {});
}
