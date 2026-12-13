// `npm run e2e:mock`: runs the mocked-IPC scenarios against the real frontend in headless
// Chromium and writes screenshots plus report.txt into e2e-mock/output/. Exits non-zero when a
// check fails, a command is unmocked, or the page logs an error or throws (see
// runner/consoleProblemAllowlist.mjs), so it can gate a merge by hand; it is not part of CI.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { openRunSession, warmUpViteModuleGraph } from './runner/browserSession.mjs';
import { expandRunMatrix, parseRunOptions } from './runner/runOptions.mjs';
import { formatRunReport, runFailed } from './runner/runReport.mjs';
import { createScenarioContext } from './runner/scenarioContext.mjs';
import { startViteServer } from './runner/viteServer.mjs';
import { SCENARIOS } from './scenarios/index.mjs';

const OUTPUT_DIRECTORY = fileURLToPath(new URL('./output', import.meta.url));
const MISSING_BROWSER_HINT = 'Chromium for playwright-core is not installed. Run: npx playwright-core install chromium-headless-shell';

async function runOne(browser, baseUrl, { scenarioName, profileName, colorScheme }) {
  const scenario = SCENARIOS.find((candidate) => candidate.name === scenarioName);
  const session = await openRunSession(browser, {
    baseUrl, profileName, colorScheme, scenarioOutputDirectory: join(OUTPUT_DIRECTORY, scenarioName),
    androidWebView: scenario.androidWebView === true,
  });
  const context = createScenarioContext({ page: session.page, shot: session.shot, profileName, colorScheme });
  try {
    await scenario.run(context);
  } catch (error) {
    context.check('scenario finished', false, String(error).split('\n')[0]);
    await session.shot('fail-unhandled').catch(() => {});
  } finally {
    await session.close();
  }
  return {
    scenarioName, profileName, colorScheme,
    checks: context.checkResults,
    consoleProblems: [...session.consoleProblems],
    screenshotCount: session.screenshotPaths.length,
  };
}

/** Runs the matrix with at most `parallelRuns` browser contexts open at once. */
async function runMatrix(browser, baseUrl, matrix, parallelRuns) {
  const results = new Array(matrix.length);
  let nextIndex = 0;
  const worker = async () => {
    while (nextIndex < matrix.length) {
      const index = nextIndex++;
      results[index] = await runOne(browser, baseUrl, matrix[index]);
      const { scenarioName, profileName, colorScheme } = matrix[index];
      console.log(`${runFailed([results[index]]) ? 'FAIL' : 'ok  '} ${scenarioName} ${profileName} ${colorScheme}`);
    }
  };
  await Promise.all(Array.from({ length: Math.min(parallelRuns, matrix.length) }, worker));
  return results;
}

async function main() {
  const options = parseRunOptions(process.argv.slice(2), SCENARIOS.map((scenario) => scenario.name));
  if (options.listOnly) {
    for (const scenario of SCENARIOS) console.log(`${scenario.name.padEnd(24)} ${scenario.description}`);
    return 0;
  }
  // Only the selected scenarios' folders: a partial run keeps the other screenshots.
  for (const scenarioName of options.scenarioNames) rmSync(join(OUTPUT_DIRECTORY, scenarioName), { recursive: true, force: true });
  const scenarioProfileLimits = Object.fromEntries(
    SCENARIOS.filter((scenario) => scenario.profiles).map((scenario) => [scenario.name, scenario.profiles]),
  );
  const matrix = expandRunMatrix(options, scenarioProfileLimits);
  const vite = await startViteServer(options.preferredPort);
  let browser;
  try {
    console.log(`vite: ${vite.baseUrl} · ${matrix.length} run(s)`);
    try {
      browser = await chromium.launch();
    } catch (error) {
      if (String(error).includes("Executable doesn't exist")) throw new Error(MISSING_BROWSER_HINT, { cause: error });
      throw error;
    }
    await warmUpViteModuleGraph(browser, vite.baseUrl);
    const results = await runMatrix(browser, vite.baseUrl, matrix, options.parallelRuns);
    const report = formatRunReport(results);
    mkdirSync(OUTPUT_DIRECTORY, { recursive: true });
    writeFileSync(join(OUTPUT_DIRECTORY, 'report.txt'), report);
    console.log(`\n${report}\nscreenshots: ${OUTPUT_DIRECTORY}`);
    return runFailed(results) ? 1 : 0;
  } finally {
    await browser?.close();
    await vite.close();
  }
}

main().then(
  (exitCode) => process.exit(exitCode),
  (error) => {
    console.error(String(error.stack || error));
    process.exit(2);
  },
);
