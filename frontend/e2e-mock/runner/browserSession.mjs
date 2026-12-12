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

export async function openRunSession(browser, { baseUrl, profileName, colorScheme, scenarioOutputDirectory }) {
  const context = await browser.newContext({ ...VIEWPORT_PROFILES[profileName], colorScheme });
  await context.addInitScript({ content: TAURI_IPC_MOCK_SOURCE });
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
