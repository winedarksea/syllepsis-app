// Plan E2E scenario 1, a partial import keeps its work: import three notes and make the commit
// fail after the first. Import stays on screen with the edited remainder, ⌘K away and back keeps
// the draft, and Retry sends exactly the two unsaved notes, filed under the same import. Changing
// the source after a preview marks the preview stale and pauses Import until the writer chooses.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SOURCE_TEXT = [
  '# Field trials',
  'Trial A: speaker at 30 degrees, listener answered within two seconds.',
  'Trial B: speaker at 60 degrees, answers drifted toward the midline.',
  'Trial C: speaker behind the listener, front-back confusions in half the runs.',
].join('\n\n');
const EDITED_SECOND_TITLE = 'Trial B, drift toward the midline';
const THIRD_TITLE_PREFIX = 'Trial C';
const SEARCH_SHORTCUT = process.platform === 'darwin' ? 'Meta+k' : 'Control+k';
const SAVED_BEFORE_FAILURE = 1;

function commitRequests(page) {
  return page.evaluate(() => window.__E2E_MOCK_STATE.importCommitRequests.map((request) => ({
    titles: request.items.map((item) => item.title),
    importBatchId: request.origin?.import_batch_id ?? null,
  })));
}

function previewTitles(page) {
  return page.locator('input.ti-title-input').evaluateAll((inputs) => inputs.map((input) => input.value));
}

export default {
  name: 'resumable-import',
  description: 'A part-way import keeps the edited remainder through ⌘K; Retry sends only unsaved notes; stale previews pause Import',
  async run(context) {
    const { page, shot, step, check, settle } = context;
    const sourceBox = () => page.getByPlaceholder(/Paste plain text/).first();
    const importButton = () => page.getByRole('button', { name: /^Import \d+ notes?$/ }).first();
    await context.openBookFromPicker('Sound localization');

    await step('preview', async () => {
      await context.navigate('Note Import');
      await context.expectViewRendered('Note Import', context.pageHeaderTitled('Note Import'));
      await sourceBox().fill(SOURCE_TEXT);
      await page.getByRole('button', { name: /Preview import/ }).first().click();
      await page.getByText('3 notes ready.', { exact: false }).first().waitFor({ state: 'visible' });
      check('preview: a section index names the detected section', await page.getByRole('navigation', { name: 'Sections in this preview' }).getByRole('button', { name: /#field-trials/ }).count() === 1);
      await page.locator('input.ti-title-input').nth(1).fill(EDITED_SECOND_TITLE);
      await shot('import-preview');
    });

    await step('stale-source', async () => {
      await sourceBox().fill(`${SOURCE_TEXT}\n\nTrial D: not previewed yet.`);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('stale: the preview says the source changed', await page.getByText(/The source or split settings changed/).count() === 1);
      check('stale: Import is paused', await importButton().isDisabled());
      await shot('import-stale');
      await page.getByRole('button', { name: 'Keep edited preview' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('stale: keeping the edited preview resumes Import', !(await importButton().isDisabled()));
      check('stale: edits survive the choice', (await previewTitles(page))[1] === EDITED_SECOND_TITLE);
    });

    await step('partial-commit', async () => {
      await page.evaluate((afterSavedCount) => { window.__E2E_MOCK_STATE.importCommitFailure = { afterSavedCount }; }, SAVED_BEFORE_FAILURE);
      await importButton().click();
      await page.getByText(/before the import stopped/).first().waitFor({ state: 'visible' });
      await context.expectViewRendered('Note Import after a failure', context.pageHeaderTitled('Note Import'));
      const titles = await previewTitles(page);
      check('partial: the two unsaved notes stay, with the edit', titles.length === 2 && titles[0] === EDITED_SECOND_TITLE, JSON.stringify(titles));
      check('partial: Retry names the unsaved notes', await page.getByRole('button', { name: 'Retry 2 notes' }).count() === 1);
      await shot('import-partial');
    });

    await step('search-away-and-back', async () => {
      await page.keyboard.press(SEARCH_SHORTCUT);
      await settle();
      await context.expectViewRendered('Search after ⌘K', page.locator('input.search-input'));
      await context.navigate('Note Import');
      await context.expectViewRendered('Note Import restored', context.pageHeaderTitled('Note Import'));
      const titles = await previewTitles(page);
      check('restore: the edited remainder is back', titles.length === 2 && titles[0] === EDITED_SECOND_TITLE, JSON.stringify(titles));
      check('restore: the source text is back', (await sourceBox().inputValue()).startsWith(SOURCE_TEXT));
      check('restore: the recovery panel is back', await page.getByRole('button', { name: 'Retry 2 notes' }).count() === 1);
    });

    await step('retry', async () => {
      await page.getByRole('button', { name: 'Retry 2 notes' }).click();
      await page.getByText('Imported 2 notes.').first().waitFor({ state: 'visible' });
      const [first, retry] = await commitRequests(page);
      check('retry: sends exactly the two unsaved notes', retry?.titles.length === 2 && retry.titles[0] === EDITED_SECOND_TITLE && retry.titles[1].startsWith(THIRD_TITLE_PREFIX), JSON.stringify(retry?.titles));
      check('retry: the first attempt started a new import', first?.importBatchId === null);
      const savedBatchIds = await page.evaluate(() => [...new Set(window.__E2E_MOCK_STATE.liveNotes()
        .map((note) => note.metadata.origin?.import_batch?.id).filter(Boolean))]);
      check('retry: filed under the same import as the first note', savedBatchIds.length === 1 && retry?.importBatchId === savedBatchIds[0], JSON.stringify(savedBatchIds));
      await shot('import-retried');
    });
  },
};
