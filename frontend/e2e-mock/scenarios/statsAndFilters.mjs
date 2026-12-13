// Wave 4 polish (work unit V2): Statistics leads with three progress figures, an empty Duplicate
// Review offers its next step (Diagnostics, whose all-clear offers a re-run), and Search filters
// open in a dialog with the Sources / My notes filter, counted on the Filters button.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const BOOK_NAME = 'Sound localization';
const PROGRESS_TILE_KEYS = ['in-book', 'categorized', 'open-tasks'];
const PERCENT_VALUE = /^\d{1,3}%$/;

export default {
  name: 'stats-and-filters',
  description: 'Statistics progress figures, empty Duplicate Review → Diagnostics, Search Filters dialog',
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker(BOOK_NAME);

    await step('statistics-progress', async () => {
      await navigate('Statistics');
      const progress = page.getByRole('group', { name: 'Book progress' });
      await expectViewRendered('Statistics progress', progress);
      const tileKeys = await progress.locator('[data-stat-tile]').evaluateAll(
        (tiles) => tiles.map((tile) => tile.getAttribute('data-stat-tile')),
      );
      check('stats: leads with in book, categorized, open tasks', tileKeys.join() === PROGRESS_TILE_KEYS.join(), tileKeys.join());
      const tileValue = (key) => progress.locator(`[data-stat-tile="${key}"] .stats-card-value`).innerText();
      const inBook = await tileValue('in-book');
      const categorized = await tileValue('categorized');
      check('stats: in book is a percent', PERCENT_VALUE.test(inBook), inBook);
      check('stats: categorized is a percent', PERCENT_VALUE.test(categorized), categorized);
      // The sample book has to-dos in every status, so some are still open.
      await page.waitForFunction(() => /^\d+$/.test(
        document.querySelector('[data-stat-tile="open-tasks"] .stats-card-value')?.textContent ?? '',
      ));
      const openTasks = Number(await tileValue('open-tasks'));
      check('stats: open tasks counted from the task list', openTasks > 0, String(openTasks));
      await shot('stats-progress');
    });

    await step('duplicate-review-empty', async () => {
      await navigate('Duplicate Review');
      const emptyState = page.locator('.empty-state').filter({ hasText: 'No duplicate pairs to review' });
      await expectViewRendered('empty Duplicate Review', emptyState);
      await shot('duplicate-review-empty');
      await emptyState.getByRole('button', { name: 'Open Diagnostics' }).click();
      await settle();
      await expectViewRendered('Diagnostics from Duplicate Review', pageHeaderTitled('Diagnostics'));
      const runAgain = page.locator('.empty-state').getByRole('button', { name: 'Run checks again' });
      check('diagnostics: all-clear offers a re-run', await runAgain.count() === 1);
      await shot('diagnostics-all-clear');
    });

    await step('search-filters-dialog', async () => {
      await context.runSearch('angle');
      await expectViewRendered('Search', context.searchInput());
      await page.getByRole('button', { name: /^Filters/ }).click();
      const dialog = page.getByRole('dialog', { name: 'Search filters' });
      await expectViewRendered('Search Filters dialog', dialog);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('search-filters-dialog');
      await dialog.getByLabel('Show').selectOption({ label: 'Sources' });
      await dialog.getByRole('button', { name: 'Done' }).click();
      await settle();
      check('search: dialog closes on Done', await dialog.count() === 0);
      const filtersLabel = (await page.getByRole('button', { name: /^Filters/ }).innerText()).trim();
      check('search: Filters button counts the active filter', filtersLabel.endsWith('Filters (1)'), filtersLabel);
      check('search: the filter shows as a chip', await page.getByRole('button', { name: 'Remove filter: Sources' }).count() === 1);
      await shot('search-filters-applied');
    });
  },
};
