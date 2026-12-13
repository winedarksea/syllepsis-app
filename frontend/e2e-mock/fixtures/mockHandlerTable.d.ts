// Types for the vitest suites that drive the mock backend (src/views/book/bookArrangeTestBackend.ts).
import type { MockBackendState } from './mockBackendState.js';

export type MockHandlerTable = Record<string, unknown>;
export function createMockHandlerTable(state: MockBackendState): MockHandlerTable;
export function dispatchMockCommand(table: MockHandlerTable, command: string, args?: Record<string, unknown>): Promise<unknown>;
