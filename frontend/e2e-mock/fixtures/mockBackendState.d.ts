// Types for the vitest suites that drive the mock backend (src/views/book/bookArrangeTestBackend.ts).
export interface MockBackendState {
  liveNotes(): { id: string; title: string }[];
}
export function createMockBackendState(): MockBackendState;
