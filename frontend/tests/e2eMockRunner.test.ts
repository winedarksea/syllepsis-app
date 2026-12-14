import assert from 'node:assert/strict';
import test from 'node:test';
import { ALLOWED_CONSOLE_PROBLEMS } from '../e2e-mock/runner/consoleProblemAllowlist.mjs';
import { formatRunReport, runFailed } from '../e2e-mock/runner/runReport.mjs';
import { expandRunMatrix, parseRunOptions, PHONE_PROFILE_NAMES, VIEWPORT_PROFILES } from '../e2e-mock/runner/runOptions.mjs';
import { createScenarioContext } from '../e2e-mock/runner/scenarioContext.mjs';

const SCENARIO_NAMES = ['view-tour', 'sound-journal'];

test('e2e:mock options default to every scenario, profile and scheme', () => {
  const options = parseRunOptions([], SCENARIO_NAMES);
  assert.deepEqual(options.scenarioNames, SCENARIO_NAMES);
  assert.deepEqual(options.profileNames, ['desktop', 'phone', 'phoneA03s', 'phoneSmall']);
  assert.deepEqual(options.colorSchemes, ['light', 'dark']);
  assert.equal(expandRunMatrix(options).length, SCENARIO_NAMES.length * 4 * 2);
});

test('e2e:mock runs a phone-only scenario on the phone profiles alone', () => {
  const options = parseRunOptions(['--scheme', 'light'], SCENARIO_NAMES);
  const matrix = expandRunMatrix(options, { 'sound-journal': PHONE_PROFILE_NAMES });
  assert.deepEqual(PHONE_PROFILE_NAMES, ['phone', 'phoneA03s', 'phoneSmall']);
  assert.deepEqual(matrix.filter((run) => run.scenarioName === 'sound-journal').map((run) => run.profileName), PHONE_PROFILE_NAMES);
  assert.equal(matrix.filter((run) => run.scenarioName === 'view-tour').length, 4);
});

test('e2e:mock options narrow the matrix and reject unknown values', () => {
  const options = parseRunOptions(['--scenario', 'sound-journal', '--profile', 'phone', '--scheme', 'dark', '--port', '6001'], SCENARIO_NAMES);
  assert.deepEqual(expandRunMatrix(options), [{ scenarioName: 'sound-journal', profileName: 'phone', colorScheme: 'dark' }]);
  assert.equal(options.preferredPort, 6001);
  assert.throws(() => parseRunOptions(['--scenario', 'nope'], SCENARIO_NAMES), /unknown --scenario value/);
  assert.throws(() => parseRunOptions(['--parallel', '0'], SCENARIO_NAMES), /positive integer/);
  assert.throws(() => parseRunOptions(['--bogus'], SCENARIO_NAMES), /unknown option --bogus/);
});

test('e2e:mock report lists failed checks and collects unmocked commands', () => {
  const results = [{
    scenarioName: 'sound-journal', profileName: 'phone', colorScheme: 'dark', screenshotCount: 3,
    checks: [{ name: 'search: one note matches', passed: true, detail: '' }, { name: 'board: active', passed: false, detail: '0 cards' }],
    consoleProblems: ['warning: MOCK_MISSING note_backlinks {"id":"x"}', 'pageerror: boom'],
  }];
  const report = formatRunReport(results);
  assert.match(report, /FAIL sound-journal · phone · dark \(1\/2 checks, 3 screenshots\)/);
  assert.match(report, /✗ board: active — 0 cards/);
  assert.match(report, /! pageerror: boom/);
  assert.match(report, /unmocked commands \(fail the run\): note_backlinks/);
  assert.equal(runFailed(results), true);
});

test('e2e:mock refuses a list flag that names nothing', () => {
  for (const emptyValue of [',', ' ', ' , '])
    assert.throws(() => parseRunOptions(['--scenario', emptyValue], SCENARIO_NAMES), /--scenario needs at least one name/);
  assert.throws(() => parseRunOptions(['--profile', ','], SCENARIO_NAMES), /--profile needs at least one name/);
});

function passingRun(consoleProblems: string[]) {
  return {
    scenarioName: 'view-tour', profileName: 'desktop', colorScheme: 'light', screenshotCount: 1,
    checks: [{ name: 'view: Notebox rendered', passed: true, detail: '' }], consoleProblems,
  };
}

test('e2e:mock fails a run on unmocked commands, page errors and console errors', () => {
  assert.equal(runFailed([passingRun([])]), false);
  for (const problem of ['warning: MOCK_MISSING note_backlinks {}', 'pageerror: TypeError: x is undefined', 'error: Failed to load'])
    assert.equal(runFailed([passingRun([problem])]), true, problem);
  assert.match(formatRunReport([passingRun(['error: Failed to load'])]), /^FAIL view-tour/);
});

test('e2e:mock fails a run of nothing', () => {
  assert.equal(runFailed([]), true);
  assert.match(formatRunReport([]), /no runs/);
});

test('e2e:mock console allowlist entries each carry a pattern and a reason', () => {
  for (const entry of ALLOWED_CONSOLE_PROBLEMS) {
    assert.ok(entry.pattern instanceof RegExp);
    assert.ok(typeof entry.reason === 'string' && entry.reason.length > 0);
  }
});

test('scenario context treats every mobile profile as a phone, so the drawer opens', () => {
  for (const profileName of Object.keys(VIEWPORT_PROFILES)) {
    const context = createScenarioContext({ page: {}, shot: async () => {}, profileName, colorScheme: 'light' });
    assert.equal(context.isPhone, VIEWPORT_PROFILES[profileName].isMobile === true, profileName);
  }
  assert.equal(createScenarioContext({ page: {}, shot: async () => {}, profileName: 'phoneA03s', colorScheme: 'light' }).isPhone, true);
  assert.equal(createScenarioContext({ page: {}, shot: async () => {}, profileName: 'desktop', colorScheme: 'light' }).isPhone, false);
});
