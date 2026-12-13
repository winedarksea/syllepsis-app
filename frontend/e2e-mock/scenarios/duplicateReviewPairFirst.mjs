// Work unit R2: Duplicate Review with a long queue (31 pairs). The page never scrolls sideways.
// On narrow widths the selected pair leads, a "4 of 31" picker replaces the side list, and after
// picking pair 4 from the queue sheet its comparison and action row are on screen without
// scrolling. Wide widths keep the side list, now with the count.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const BOOK_NAME = 'House Notes';
const SCRIPTED_PAIR_COUNT = 31;
// 1-based, as the picker labels it.
const PICKED_PAIR_POSITION = 4;
// Matches DUPLICATE_REVIEW_NARROW_MAX_WIDTH_PX.
const NARROW_MAX_VIEWPORT_WIDTH = 760;
// Sub-pixel rounding between bounding boxes and the viewport size.
const LAYOUT_TOLERANCE_PIXELS = 1;

function insideViewport(box, viewport) {
  return !!box && box.y >= -LAYOUT_TOLERANCE_PIXELS && box.x >= -LAYOUT_TOLERANCE_PIXELS
    && box.y + box.height <= viewport.height + LAYOUT_TOLERANCE_PIXELS
    && box.x + box.width <= viewport.width + LAYOUT_TOLERANCE_PIXELS;
}

/** Elements wider than their box, among the page and the review's own scroll containers. */
function horizontalOverflows(page) {
  return page.evaluate(() => [document.scrollingElement, ...document.querySelectorAll('.dr-root, .dr-content, .dr-layout')]
    .filter((element) => element && element.scrollWidth > element.clientWidth)
    .map((element) => `${element.className || element.tagName} ${element.scrollWidth}>${element.clientWidth}`));
}

export default {
  name: 'duplicate-review-pair-first',
  description: 'Duplicate Review, 31 pairs: no sideways scroll; pair 4 picked from the queue shows its comparison and actions',
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered } = context;
    await context.openBookFromPicker(BOOK_NAME);
    await page.evaluate((pairCount) => window.__E2E_MOCK_STATE.scriptDuplicateReviewQueue(pairCount), SCRIPTED_PAIR_COUNT);
    const viewport = page.viewportSize();
    const narrow = viewport.width <= NARROW_MAX_VIEWPORT_WIDTH;
    const card = page.getByRole('article', { name: 'Duplicate pair' });
    const keepBoth = () => card.getByRole('button', { name: 'Keep both' });

    await step('queue-loaded', async () => {
      await navigate('Duplicate Review');
      await expectViewRendered('Duplicate Review', keepBoth());
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('duplicates-first-pair');
      const overflows = await horizontalOverflows(page);
      check('duplicates: no horizontal scroll', overflows.length === 0, overflows.join('; '));
      const countLabel = narrow
        ? page.getByRole('button', { name: `Pair 1 of ${SCRIPTED_PAIR_COUNT}, show all pairs` })
        : page.locator('.dr-queue-count').filter({ hasText: `1 of ${SCRIPTED_PAIR_COUNT}` });
      check('duplicates: the queue count reads 1 of 31', await countLabel.count() === 1);
      if (narrow) {
        check('duplicates: no side list on narrow widths', await page.getByRole('list', { name: 'Pairs to review' }).count() === 0);
      }
    });

    await step('pick-pair-4', async () => {
      if (narrow) {
        await page.getByRole('button', { name: `Pair 1 of ${SCRIPTED_PAIR_COUNT}, show all pairs` }).click();
        const sheet = page.getByRole('dialog', { name: 'Pairs to review' });
        await expectViewRendered('queue sheet', sheet);
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await shot('duplicates-queue-sheet');
        const sheetBox = await sheet.boundingBox();
        check('queue sheet: inside the viewport', insideViewport(sheetBox, viewport), JSON.stringify({ sheetBox, viewport }));
        await sheet.locator('.dr-list-item').nth(PICKED_PAIR_POSITION - 1).click();
        await sheet.waitFor({ state: 'detached' });
        check('duplicates: the picker reads 4 of 31', await page.getByRole('button', {
          name: `Pair ${PICKED_PAIR_POSITION} of ${SCRIPTED_PAIR_COUNT}, show all pairs`,
        }).count() === 1);
      } else {
        await page.getByRole('list', { name: 'Pairs to review' }).locator('.dr-list-item').nth(PICKED_PAIR_POSITION - 1).click();
      }
      await keepBoth().waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('duplicates-pair-4');
      const comparison = narrow ? card.getByRole('region', { name: 'Matched passages' }) : card.locator('.dr-sides');
      const comparisonBox = await comparison.boundingBox();
      check('pair 4: comparison starts on screen', !!comparisonBox && comparisonBox.y >= 0 && comparisonBox.y < viewport.height,
        JSON.stringify({ comparisonBox, viewport }));
      for (const name of ['Merge…', 'Link', 'Keep both', 'Skip']) {
        const actionBox = await card.getByRole('button', { name }).boundingBox();
        check(`pair 4: ${name} in view`, insideViewport(actionBox, viewport), JSON.stringify({ actionBox, viewport }));
      }
      const overflows = await horizontalOverflows(page);
      check('pair 4: no horizontal scroll', overflows.length === 0, overflows.join('; '));
    });

    if (narrow) {
      await step('show-context-peek', async () => {
        await card.getByRole('button', { name: /^Show context: / }).first().click();
        const peek = page.locator('.note-peek');
        await expectViewRendered('Show context peek', peek);
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
        await shot('duplicates-show-context');
        await page.keyboard.press('Escape');
        await peek.waitFor({ state: 'detached' });
        check('peek closed: still on pair 4', await page.getByRole('button', {
          name: `Pair ${PICKED_PAIR_POSITION} of ${SCRIPTED_PAIR_COUNT}, show all pairs`,
        }).count() === 1);
      });
    }
  },
};
