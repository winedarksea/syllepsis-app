// One browser context per run: injects the IPC mock, pins the theme, collects console problems
// and writes screenshots as <output>/<scenario>/<profile>-<scheme>-<name>.png.
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { VIEWPORT_PROFILES } from './runOptions.mjs';

const TAURI_IPC_MOCK_SOURCE = readFileSync(new URL('../browser/tauriIpcMock.js', import.meta.url), 'utf8');
// Must match THEME_PREF_KEY in src/lib/store.ts (the app reads it on boot).
const THEME_PREFERENCE_STORAGE_KEY = 'syllepsis.themePref';
// Generous: up to four contexts share one Vite server and CPU, so a busy render can lag.
const DEFAULT_ACTION_TIMEOUT_MILLISECONDS = 15000;
const LOGGED_MESSAGE_MAX_CHARS = 500;
// Vite transforms the app on first request; a cold load of the whole module graph is slow.
const APP_LOAD_TIMEOUT_MILLISECONDS = 60000;

// A Galaxy A03s System WebView user agent: the app routes Android Back through Tauri only when
// it runs inside Tauri (`window.isTauri`) and the user agent says Android.
const ANDROID_WEBVIEW_USER_AGENT = 'Mozilla/5.0 (Linux; Android 13; SM-A037U Build/TP1A.220624.014; wv) '
  + 'AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0.0.0 Mobile Safari/537.36';

/** `androidWebView` (a scenario's opt-in) makes the page look like the app's Android WebView, so
 * system Back goes through the mocked AppPlugin channel (browser/tauriIpcMock.js). */
export async function openRunSession(browser, { baseUrl, profileName, colorScheme, scenarioOutputDirectory, androidWebView = false }) {
  const context = await browser.newContext({
    ...VIEWPORT_PROFILES[profileName], colorScheme, ...(androidWebView ? { userAgent: ANDROID_WEBVIEW_USER_AGENT } : {}),
  });
  await context.addInitScript({ content: TAURI_IPC_MOCK_SOURCE });
  if (androidWebView) await context.addInitScript({ content: 'window.isTauri = true;' });
  await context.addInitScript({
    content: `try { localStorage.setItem(${JSON.stringify(THEME_PREFERENCE_STORAGE_KEY)}, ${JSON.stringify(colorScheme)}); } catch {}`,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(DEFAULT_ACTION_TIMEOUT_MILLISECONDS);

  const consoleProblems = new Set();
  page.on('console', (message) => {
    const text = message.text();
    if (text.startsWith('MOCK_MISSING') || message.type() === 'error')
      consoleProblems.add(`${message.type()}: ${text.slice(0, LOGGED_MESSAGE_MAX_CHARS)}`);
  });
  page.on('pageerror', (error) => consoleProblems.add(`pageerror: ${String(error.stack || error).slice(0, LOGGED_MESSAGE_MAX_CHARS)}`));

  mkdirSync(scenarioOutputDirectory, { recursive: true });
  const screenshotPaths = [];
  const shot = async (name, screenshotOptions = {}) => {
    const path = join(scenarioOutputDirectory, `${profileName}-${colorScheme}-${name}.png`);
    await page.screenshot({ path, ...screenshotOptions });
    screenshotPaths.push(path);
  };

  await page.goto(baseUrl, { timeout: APP_LOAD_TIMEOUT_MILLISECONDS });
  return { page, shot, consoleProblems, screenshotPaths, close: () => context.close() };
}

/** Loads the app once so Vite has transformed every module before parallel runs start. */
export async function warmUpViteModuleGraph(browser, baseUrl) {
  const context = await browser.newContext();
  try {
    await context.addInitScript({ content: TAURI_IPC_MOCK_SOURCE });
    const page = await context.newPage();
    await page.goto(baseUrl, { timeout: APP_LOAD_TIMEOUT_MILLISECONDS, waitUntil: 'networkidle' });
  } finally {
    await context.close();
  }
}
