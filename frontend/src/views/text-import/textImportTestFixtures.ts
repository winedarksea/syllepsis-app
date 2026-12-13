// Shared builders for the text-import view tests (TextImportView*.test.tsx).

import type {
  ImportLlmJobResult,
  TextImportPreview,
  TextImportPreviewItem,
  TextImportReport,
} from '../../types';

export function previewItem(index: number, title: string): TextImportPreviewItem {
  return {
    index,
    title,
    body: `${title} body`,
    block_kind: 'paragraph',
    category_context: null,
    intended_prior: null,
    warnings: [],
    categories: [],
    parent_index: null,
    depth: 0,
  };
}

export function preview(titles: string[]): TextImportPreview {
  return { items: titles.map((title, index) => previewItem(index, title)), categories: [], warnings: [], frontmatter: null };
}

export function job(status: ImportLlmJobResult['status'], proposedTitles: string[] = []): ImportLlmJobResult {
  return {
    job_id: 'job-1',
    chunk_index: 0,
    status,
    proposed: proposedTitles.map((title) => ({ title, body: 'b', categories: [] })),
    raw_output: null,
    error: null,
  };
}

export function commitReport(overrides: Partial<TextImportReport>): TextImportReport {
  return {
    imported: ['n1'],
    imported_item_positions: [0],
    created_categories: [],
    first_note_id: null,
    failure: null,
    import_batch_id: '01jf3k6w0000000000000000ab',
    source_id: null,
    ...overrides,
  };
}

/** Titles of the items sent in the Nth `commitTextImport` call. */
export function committedTitles(commitMock: { mock: { calls: unknown[][] } }, callIndex: number): string[] {
  const request = commitMock.mock.calls[callIndex][0] as { items: TextImportPreviewItem[] };
  return request.items.map((item) => item.title);
}

type MockFn = { mockResolvedValue: (value: never) => unknown };

/** The api methods every TextImportView test stubs. */
export interface TextImportApiMocks {
  listNotes: MockFn;
  listPlugins: MockFn;
  llmRouteStatuses: MockFn;
  clearImportLlmJobs: MockFn;
  cancelImportLlmJob: MockFn;
  allCategories: MockFn;
  unsortedNotes: MockFn;
  commitTextImport: MockFn;
  checkTextImportDuplicates: MockFn;
  cancelTextImportDuplicateChecks: MockFn;
  importBatches: MockFn;
}

/** Default resolved values for a mounted TextImportView; call from `beforeEach`. */
export function stubTextImportApiDefaults(apiMocks: TextImportApiMocks) {
  apiMocks.listNotes.mockResolvedValue([] as never);
  apiMocks.listPlugins.mockResolvedValue([] as never);
  apiMocks.llmRouteStatuses.mockResolvedValue([] as never);
  apiMocks.clearImportLlmJobs.mockResolvedValue(undefined as never);
  apiMocks.cancelImportLlmJob.mockResolvedValue(job('cancelled') as never);
  apiMocks.allCategories.mockResolvedValue([] as never);
  apiMocks.unsortedNotes.mockResolvedValue([] as never);
  apiMocks.commitTextImport.mockResolvedValue(commitReport({}) as never);
  apiMocks.cancelTextImportDuplicateChecks.mockResolvedValue(undefined as never);
  apiMocks.importBatches.mockResolvedValue([] as never);
  apiMocks.checkTextImportDuplicates.mockResolvedValue(
    { items: [], semantic_unavailable_reason: null, notes_compared_by_wording_only: 0 } as never,
  );
}

/** jsdom here exposes no usable localStorage; the AI prompt override reads it on mount. */
export function stubInMemoryLocalStorage(stubGlobal: (name: string, value: unknown) => unknown) {
  const storedValues = new Map<string, string>();
  stubGlobal('localStorage', {
    getItem: (key: string) => storedValues.get(key) ?? null,
    setItem: (key: string, value: string) => storedValues.set(key, value),
  });
}

export const AVAILABLE_IMPORT_SPLIT_ROUTE = {
  task: 'import_split', provider: 'local', model: 'test', execution_mode: 'local', available: true,
};
