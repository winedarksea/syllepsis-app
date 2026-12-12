import { configure } from '@testing-library/react';

// Under a loaded full-suite run, cold renders with promise-driven updates (SettingsView first of
// all) have overrun Testing Library's 1 s default findBy/waitFor window. A wider global window only
// costs time when an assertion is actually failing.
export const TESTING_LIBRARY_ASYNC_UTIL_TIMEOUT_MILLISECONDS = 4000;

configure({ asyncUtilTimeout: TESTING_LIBRARY_ASYNC_UTIL_TIMEOUT_MILLISECONDS });
