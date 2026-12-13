// ES module loaded (through Vite, so npm imports resolve) by tauriIpcMock.js before the first
// invoke is answered. Exposes the backend state to scenarios as window.__E2E_MOCK_STATE.
import { createMockBackendState } from '../fixtures/mockBackendState.js';
import { createMockHandlerTable, dispatchMockCommand } from '../fixtures/mockHandlerTable.js';

export function installMockBackend(targetWindow) {
  const state = createMockBackendState();
  const table = createMockHandlerTable(state);
  targetWindow.__E2E_MOCK_STATE = state;
  return {
    handles: (command) => Object.hasOwn(table, command),
    dispatch: (command, args) => dispatchMockCommand(table, command, args),
  };
}
