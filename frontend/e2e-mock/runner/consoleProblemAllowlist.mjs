// Console output that is known to be harmless in the mocked browser and so does not fail a run.
// Every entry needs a reason; anything else (an unmocked command, a page error, a console error)
// fails the run, because a blank or crashed view otherwise passes a screenshot-only step.
// Matched against the recorded problem text ("<type>: <message>" or "pageerror: <stack>").

export const ALLOWED_CONSOLE_PROBLEMS = Object.freeze([
]);

export function isAllowedConsoleProblem(problem) {
  return ALLOWED_CONSOLE_PROBLEMS.some(({ pattern }) => pattern.test(problem));
}
