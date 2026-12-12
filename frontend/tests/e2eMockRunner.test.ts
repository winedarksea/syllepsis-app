import assert from 'node:assert/strict';
import test from 'node:test';
import { formatRunReport, runFailed } from '../e2e-mock/runner/runReport.mjs';
import { expandRunMatrix, parseRunOptions } from '../e2e-mock/runner/runOptions.mjs';

const SCENARIO_NAMES = ['view-tour', 'sound-journal'];

test('e2e:mock options default to every scenario, profile and scheme', () => {
  const options = parseRunOptions([], SCENARIO_NAMES);
  assert.deepEqual(options.scenarioNames, SCENARIO_NAMES);
  assert.deepEqual(options.profileNames, ['desktop', 'phone']);
  assert.deepEqual(options.colorSchemes, ['light', 'dark']);
  assert.equal(expandRunMatrix(options).length, SCENARIO_NAMES.length * 2 * 2);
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
  assert.match(report, /unmocked commands: note_backlinks/);
  assert.equal(runFailed(results), true);
});
