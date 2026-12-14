// Command-line options for run.mjs. Every axis defaults to "all", so a bare `npm run e2e:mock`
// runs the full matrix the wave plan asks for (desktop and phone, light and dark).

// Viewports match the external reviewer's checks (UX review 2026-12-12).
export const VIEWPORT_PROFILES = Object.freeze({
  desktop: { viewport: { width: 1280, height: 820 }, deviceScaleFactor: 1 },
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true },
  // Galaxy A03s WebView as measured by the 2026-12-12 Android review (font scale 1.15 not emulated).
  phoneA03s: { viewport: { width: 384, height: 601 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true },
  phoneSmall: { viewport: { width: 360, height: 640 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true },
});
export const COLOR_SCHEMES = Object.freeze(['light', 'dark']);
export const DEFAULT_PREFERRED_VITE_PORT = 5199;
export const DEFAULT_PARALLEL_RUNS = 4;

const USAGE = `usage: npm run e2e:mock -- [--scenario a,b] [--profile desktop,phone] [--scheme light,dark]
                         [--port 5199] [--parallel 4] [--list]`;

function splitList(value, flag) {
  if (!value) throw new Error(`${flag} needs a value\n${USAGE}`);
  const items = value.split(',').map((item) => item.trim()).filter(Boolean);
  // A value of only separators would select nothing and let a scripted gate "pass" with 0 runs.
  if (!items.length) throw new Error(`${flag} needs at least one name, got "${value}"\n${USAGE}`);
  return items;
}

function requireKnown(values, known, flag) {
  const unknown = values.filter((value) => !known.includes(value));
  if (unknown.length) throw new Error(`unknown ${flag} value(s): ${unknown.join(', ')} (known: ${known.join(', ')})`);
  return values;
}

function positiveInteger(value, flag) {
  const parsed = Number(value);
  if (!Number.isInteger(parsed) || parsed <= 0) throw new Error(`${flag} needs a positive integer, got "${value}"`);
  return parsed;
}

/** Parses argv (without node and script) against the available scenario names. */
export function parseRunOptions(argv, availableScenarioNames) {
  const options = {
    scenarioNames: [...availableScenarioNames],
    profileNames: Object.keys(VIEWPORT_PROFILES),
    colorSchemes: [...COLOR_SCHEMES],
    preferredPort: DEFAULT_PREFERRED_VITE_PORT,
    parallelRuns: DEFAULT_PARALLEL_RUNS,
    listOnly: false,
  };
  for (let index = 0; index < argv.length; index++) {
    const flag = argv[index];
    const takeValue = () => argv[++index];
    if (flag === '--scenario') options.scenarioNames = requireKnown(splitList(takeValue(), flag), availableScenarioNames, flag);
    else if (flag === '--profile') options.profileNames = requireKnown(splitList(takeValue(), flag), Object.keys(VIEWPORT_PROFILES), flag);
    else if (flag === '--scheme') options.colorSchemes = requireKnown(splitList(takeValue(), flag), COLOR_SCHEMES, flag);
    else if (flag === '--port') options.preferredPort = positiveInteger(takeValue(), flag);
    else if (flag === '--parallel') options.parallelRuns = positiveInteger(takeValue(), flag);
    else if (flag === '--list') options.listOnly = true;
    else throw new Error(`unknown option ${flag}\n${USAGE}`);
  }
  return options;
}

/** Profiles that emulate a phone (touch, mobile viewport). */
export const PHONE_PROFILE_NAMES = Object.freeze(Object.keys(VIEWPORT_PROFILES).filter((name) => VIEWPORT_PROFILES[name].isMobile));

/** Every scenario × profile × scheme combination, in a stable order. `scenarioProfileLimits`
 * maps a scenario name to the only profiles it runs on (Android Back has no desktop meaning). */
export function expandRunMatrix({ scenarioNames, profileNames, colorSchemes }, scenarioProfileLimits = {}) {
  return scenarioNames.flatMap((scenarioName) =>
    profileNames
      .filter((profileName) => !scenarioProfileLimits[scenarioName] || scenarioProfileLimits[scenarioName].includes(profileName))
      .flatMap((profileName) => colorSchemes.map((colorScheme) => ({ scenarioName, profileName, colorScheme }))));
}
