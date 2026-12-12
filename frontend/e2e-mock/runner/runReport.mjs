// Plain-text summary of a run: per run, the failed checks and console problems; then totals and
// the commands the frontend invoked that no fixture answers (the usual cause of a blank view).

const MISSING_COMMAND_PATTERN = /MOCK_MISSING (\S+)/;

export function runFailed(results) {
  return results.some((result) => result.checks.some((check) => !check.passed));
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
    lines.push(`${failures.length ? 'FAIL' : 'ok  '} ${result.scenarioName} · ${result.profileName} · ${result.colorScheme}`
      + ` (${result.checks.length - failures.length}/${result.checks.length} checks, ${result.screenshotCount} screenshots)`);
    for (const failure of failures) lines.push(`       ✗ ${failure.name}${failure.detail ? ` — ${failure.detail}` : ''}`);
    for (const problem of result.consoleProblems) {
      const missing = MISSING_COMMAND_PATTERN.exec(problem);
      if (missing) missingCommands.add(missing[1]);
      else lines.push(`       ! ${problem}`);
    }
  }
  lines.push('', `checks: ${passedChecks} passed, ${failedChecks} failed across ${results.length} run(s)`);
  if (missingCommands.size) lines.push(`unmocked commands: ${[...missingCommands].sort().join(', ')}`);
  return lines.join('\n');
}
