import js from '@eslint/js'
import globals from 'globals'
import reactHooks from 'eslint-plugin-react-hooks'
import reactRefresh from 'eslint-plugin-react-refresh'
import tseslint from 'typescript-eslint'
import { defineConfig, globalIgnores } from 'eslint/config'

const NATIVE_DIALOG_MESSAGE =
  'Use requestConfirmation / requestTextInput from src/lib/confirmDialogStore: the Android WebView returns from native confirm/prompt without waiting for the user.'

export default defineConfig([
  // src/generated is ts-rs output (regenerated from Rust, diff-checked in CI): never hand-edited.
  globalIgnores(['dist', 'src/generated', 'e2e-mock/output']),
  // Mocked-IPC e2e harness: plain ES modules that run in Node (runner, scenarios) and in the
  // browser page (fixtures, IPC mock).
  {
    files: ['e2e-mock/**/*.{js,mjs}'],
    extends: [js.configs.recommended],
    languageOptions: {
      globals: { ...globals.browser, ...globals.node },
    },
  },
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      js.configs.recommended,
      tseslint.configs.recommended,
      reactHooks.configs.flat.recommended,
      reactRefresh.configs.vite,
    ],
    languageOptions: {
      globals: globals.browser,
    },
    rules: {
      // These three rules are designed for the React Compiler and produce
      // false positives in regular React code (async data-fetch effects,
      // the "mirror latest value to ref" pattern, tick-keyed Date.now()).
      // This project does not use the React Compiler, so turn them off.
      'react-hooks/set-state-in-effect': 'off',
      'react-hooks/refs': 'off',
      'react-hooks/purity': 'off',
      // Allow a leading underscore to mark a destructured binding as intentionally unused
      // (e.g. `const { accepted: _accepted, ...rest } = item` to drop a field before sending).
      '@typescript-eslint/no-unused-vars': ['error', { varsIgnorePattern: '^_', argsIgnorePattern: '^_' }],
      // In the Android WebView window.confirm() returns false at once without waiting for the
      // user and window.prompt() returns null, so gated actions silently cancel on phones.
      'no-restricted-globals': ['error',
        { name: 'confirm', message: NATIVE_DIALOG_MESSAGE },
        { name: 'prompt', message: NATIVE_DIALOG_MESSAGE },
      ],
      'no-restricted-properties': ['error',
        { object: 'window', property: 'confirm', message: NATIVE_DIALOG_MESSAGE },
        { object: 'window', property: 'prompt', message: NATIVE_DIALOG_MESSAGE },
        { object: 'globalThis', property: 'confirm', message: NATIVE_DIALOG_MESSAGE },
        { object: 'globalThis', property: 'prompt', message: NATIVE_DIALOG_MESSAGE },
      ],
    },
  },
])
