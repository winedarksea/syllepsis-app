// Work unit S2: Search rows stay still while a slow full search lands. The mock answers the
// text-only preview at once and the full search late with its hits reversed. Untouched, the
// re-rank applies and the first row's y does not move (progress sits in a fixed slot, not above
// the list). With a row highlighted, the re-rank is held behind "Updated results" until tapped,
// and the highlight then follows its note.

const BOOK_NAME = 'Sound localization';
// Long enough to measure the preview before the full results land.
const FULL_SEARCH_DELAY_MILLISECONDS = 2500;
// Each matches several notes in the sample book, so reversing them changes the first row.
const QUERY_APPLIED_AT_ONCE = 'speaker';
const QUERY_HELD_WHILE_HIGHLIGHTED = 'elevation';
const TEXT_MATCHES_STATUS_TEXT = 'Text matches · Looking for related notes…';
const UPDATED_RESULTS_PILL_LABEL = 'Updated results';
// Layout rounding between two measurements of an unmoved element.
const UNMOVED_TOLERANCE_PX = 0.5;

export default {
  name: 'search-stable-results',
  description: 'Search: a late full search re-ranks without moving rows; a highlighted row holds it behind "Updated results"',
  async run(context) {
    const { page, shot, step, check, navigate, expectViewRendered, searchInput } = context;
    await context.openBookFromPicker(BOOK_NAME);

    const firstRow = () => page.locator('.sv-hit-row').first();
    const statusText = () => page.locator('.sv-status-slot__text');
    const updatedResultsPill = () => page.getByRole('button', { name: UPDATED_RESULTS_PILL_LABEL });
    const firstRowPlacement = async () => ({
      y: (await firstRow().boundingBox())?.y ?? Number.NaN,
      title: await firstRow().locator('.list-row__title').innerText(),
    });
    const rowTitles = () => page.locator('.sv-hit-row .list-row__title').allInnerTexts();

    const searchWithLateReversedFullResults = async (query) => {
      await page.evaluate((delayMilliseconds) => {
        window.__E2E_MOCK_STATE.scriptNextFullSearch({ delayMilliseconds, reverseHitOrder: true });
      }, FULL_SEARCH_DELAY_MILLISECONDS);
      await searchInput().fill(query);
      await statusText().filter({ hasText: TEXT_MATCHES_STATUS_TEXT }).waitFor({ state: 'visible' });
    };
    const fullResultsLanded = () => page.waitForFunction(
      () => document.querySelector('.sv-status-slot__text')?.textContent === '',
    );

    await step('rerank-applies-in-place', async () => {
      await navigate('Search');
      await expectViewRendered('Search', searchInput());
      await searchWithLateReversedFullResults(QUERY_APPLIED_AT_ONCE);
      const previewTitles = await rowTitles();
      const before = await firstRowPlacement();
      await shot('text-matches-preview');

      await fullResultsLanded();
      const after = await firstRowPlacement();
      await shot('full-results-applied');
      check('search: the first row does not move when full results land',
        Math.abs(after.y - before.y) <= UNMOVED_TOLERANCE_PX, `${before.y} → ${after.y}`);
      check('search: full results re-ranked the rows', after.title === previewTitles.at(-1),
        `${previewTitles.join(' | ')} → first ${after.title}`);
      check('search: no held pill when no row is in use', await updatedResultsPill().count() === 0);
    });

    await step('rerank-held-while-highlighted', async () => {
      await searchWithLateReversedFullResults(QUERY_HELD_WHILE_HIGHLIGHTED);
      const previewTitles = await rowTitles();
      await searchInput().press('ArrowDown');
      const before = await firstRowPlacement();

      await updatedResultsPill().waitFor({ state: 'visible' });
      const held = await firstRowPlacement();
      await shot('updated-results-held');
      check('search: a highlighted row holds the re-rank',
        (await rowTitles()).join('|') === previewTitles.join('|'), (await rowTitles()).join(' | '));
      check('search: the highlighted first row does not move',
        held.title === before.title && Math.abs(held.y - before.y) <= UNMOVED_TOLERANCE_PX, `${before.y} → ${held.y}`);

      await updatedResultsPill().click();
      await page.waitForFunction(
        (label) => ![...document.querySelectorAll('button')].some((button) => button.textContent === label),
        UPDATED_RESULTS_PILL_LABEL,
      );
      const appliedTitles = await rowTitles();
      await shot('updated-results-applied');
      check('search: the pill applies the re-rank', appliedTitles.join('|') === [...previewTitles].reverse().join('|'),
        appliedTitles.join(' | '));
      const highlightedTitle = await page.locator('.sv-hit-row--highlighted .list-row__title').innerText();
      check('search: the highlight follows its note', highlightedTitle === before.title, highlightedTitle);
    });
  },
};
