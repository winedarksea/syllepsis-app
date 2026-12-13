// Plain-text summary of a run: per run, the failed checks and console problems; then totals and
// the commands the frontend invoked that no fixture answers (the usual cause of a blank view).
import { isAllowedConsoleProblem } from './consoleProblemAllowlist.mjs';

const MISSING_COMMAND_PATTERN = /MOCK_MISSING (\S+)/;

/** Console problems that fail a run: unmocked commands, page errors and console errors. */
export function blockingConsoleProblems(result) {
  return result.consoleProblems.filter((problem) => !isAllowedConsoleProblem(problem));
}

/** True when anything should block a merge, including a run of nothing at all. */
export function runFailed(results) {
  if (!results.length) return true;
  return results.some((result) => result.checks.some((check) => !check.passed) || blockingConsoleProblems(result).length > 0);
}

export function formatRunReport(results) {
  const lines = [];
  const missingCommands = new Set();
  let passedChecks = 0;
  let failedChecks = 0;
  for (const result of results) {
    const failures = result.checks.filter((check) => !check.passed);
    passedChecks += result.checks.length - failures.length;
    failedChecks += failures.length;
    const runIsFailing = failures.length > 0 || blockingConsoleProblems(result).length > 0;
    lines.push(`${runIsFailing ? 'FAIL' : 'ok  '} ${result.scenarioName} · ${result.profileName} · ${result.colorScheme}`
      + ` (${result.checks.length - failures.length}/${result.checks.length} checks, ${result.screenshotCount} screenshots)`);
    for (const failure of failures) lines.push(`       ✗ ${failure.name}${failure.detail ? ` — ${failure.detail}` : ''}`);
    for (const problem of result.consoleProblems) {
      const missing = MISSING_COMMAND_PATTERN.exec(problem);
      if (missing) missingCommands.add(missing[1]);
      else lines.push(`       ${isAllowedConsoleProblem(problem) ? '~ (allowed)' : '!'} ${problem}`);
    }
  }
  lines.push('', `checks: ${passedChecks} passed, ${failedChecks} failed across ${results.length} run(s)`);
  if (missingCommands.size) lines.push(`unmocked commands (fail the run): ${[...missingCommands].sort().join(', ')}`);
  if (!results.length) lines.push('no runs: nothing was checked, so the run fails');
  return lines.join('\n');
}
