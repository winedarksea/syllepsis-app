import js from '@eslint/js'
import globals from 'globals'
import reactHooks from 'eslint-plugin-react-hooks'
import reactRefresh from 'eslint-plugin-react-refresh'
import tseslint from 'typescript-eslint'
import { defineConfig, globalIgnores } from 'eslint/config'

export default defineConfig([
  // src/generated is ts-rs output (regenerated from Rust, diff-checked in CI): never hand-edited.
  globalIgnores(['dist', 'src/generated']),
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
    },
  },
])
