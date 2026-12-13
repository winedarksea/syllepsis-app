// Shared setup for the e2e-mock backend tests: a fresh mock backend with one fixture book open.
import { createMockBackendState } from '../e2e-mock/fixtures/mockBackendState.js';
import { createMockHandlerTable, dispatchMockCommand } from '../e2e-mock/fixtures/mockHandlerTable.js';

export function openMockBook(path: string) {
  const state = createMockBackendState();
  const table = createMockHandlerTable(state);
  const call = (command: string, args: Record<string, unknown> = {}) => dispatchMockCommand(table, command, args);
  return { state, table, call, ready: call('open_book', { path }) };
}
