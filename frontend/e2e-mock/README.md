# Mocked-IPC end-to-end scenarios

Runs the real frontend in headless Chromium against a fake Tauri backend. No Rust build is
needed. Use it to check layouts and flows at desktop (1280×820), phone (390×844), A03s (384×601) and small-phone (360×640) sizes, in
light and dark. It does not check native file writes, search quality or the Android WebView.
It is not part of CI.

## Run

```sh
cd frontend
npx playwright-core install chromium-headless-shell   # once per playwright-core version
npm run e2e:mock                                      # every scenario × profile × scheme
npm run e2e:mock -- --scenario sound-journal --profile phone --scheme dark
npm run e2e:mock -- --list                            # scenario names
```

The runner starts Vite on the first free port from 5199 (`--port`), runs up to 4 browser
contexts at once (`--parallel`), and writes to `e2e-mock/output/` (gitignored):

- `<scenario>/<profile>-<scheme>-<shot>.png`: the screenshots.
- `report.txt`: failed checks, page errors, and **unmocked commands**. An unmocked command is
  the usual cause of a blank view.

The exit code is non-zero if any check fails, any command is unmocked, the page throws, or it
logs a console error. Known-harmless console noise can be listed, with a reason, in
`runner/consoleProblemAllowlist.mjs`; it is empty today. A run that selects no scenarios is an
error, not a pass.

## Layout

| Path | Role |
|---|---|
| `browser/tauriIpcMock.js` | Init script that replaces `window.__TAURI_INTERNALS__`. It loads the handlers below through Vite. |
| `fixtures/books/*.js` | Fixture books: **House Notes** and **Sound localization** (the external reviewer's sample: a 20-trial journal with "mounting angle" in Trials 14 and 17, a reference, and to-dos in each status). |
| `fixtures/handlers/*.js` | Command handlers, one file per domain (library, notes, search, placement, graph, insights, tasks, tables). |
| `fixtures/mockBackendState.js` | The open book and its notes. Writes change it, so later reads show them. |
| `runner/*.mjs` | Command-line options, the Vite server, browser sessions, scenario helpers and the report. |
| `scenarios/*.mjs` | The scenarios, registered in `scenarios/index.mjs`. |

`tests/e2eMockBackend.test.ts`, `tests/e2eMockPlacement.test.ts` and
`tests/e2eMockRunner.test.ts` unit-test the fixtures and runner as part of `npm test`.

## Add a scenario

1. Create `scenarios/myFlow.mjs`:

   ```js
   export default {
     name: 'my-flow',
     description: 'One line for --list',
     async run({ page, shot, step, check, expectViewRendered, openBookFromPicker, runSearch }) {
       await openBookFromPicker('House Notes');
       await step('search', async () => {
         await runSearch('insulation');
         await expectViewRendered('Search', page.locator('input.search-input'));
         check('search: hits listed', await page.locator('.list-row').count() > 0);
         await shot('search');
       });
     },
   };
   ```

   `step` turns a throw into a failed check and takes a `fail-<name>` screenshot. Every step
   that shows a view should call `expectViewRendered` with a marker (`pageHeaderTitled(title)`
   or a known element), so a blank or crashed view fails instead of only being screenshotted.
   Waits use the named values in `runner/settleTimings.mjs`. The
   context in `runner/scenarioContext.mjs` handles desktop and phone differences, such as
   the drawer, the editor's More menu, the note mode menu and the Graph mode select. Put new
   selectors there, not in each scenario.
2. Add it to `SCENARIOS` in `scenarios/index.mjs`.
3. When a view calls a command that has no mock, add a handler in the matching
   `fixtures/handlers/*.js` file. Shape its return value like the type in `src/generated/`.
   Writes should change `state`, so later reads show them. Data for a new book goes in
   `fixtures/books/` and is registered in `mockBackendState.js`.

A scenario may also export `profiles` (the only profiles it runs on, e.g. `PHONE_PROFILE_NAMES`
from `runner/runOptions.mjs`) and `androidWebView: true`, which gives the page an Android WebView
user agent and `window.isTauri`, so the app routes system Back through Tauri's AppPlugin. The IPC
mock answers `plugin:app|register_listener` / `remove_listener`; `context.triggerAndroidBack()`
sends a press to every registered `back-button` channel the way native does, or, with none
registered, records `"app exited"` (the AppPlugin's default leaves the app). It returns which
happened; `context.androidEvents()` lists every outcome. See `scenarios/androidBack.mjs`.

Scenarios read the backend's counters through `window.__E2E_MOCK_STATE`, using
`context.mockState()`. The counters are `saveCount`, `trashedNoteIds` and `createdNoteIds`.
