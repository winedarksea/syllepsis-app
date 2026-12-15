// Plan scenario 7, Book View ▸ Arrange: move a note, see the neighbour preview, undo restores the
// order. Also the per-chapter "n unplaced notes tagged #x" link into the Notebox, and the
// read-only Completion log.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const HOUSE_BOOK = 'House Notes';
const CHAPTER = 'Design Principles';
const ORIGINAL_ORDER = ['Function over form', 'Get it right the first time', 'Private spaces can be small'];
const MOVED_ORDER = ['Get it right the first time', 'Function over form', 'Private spaces can be small'];
// The end of the note before the new position, the moving note's opening, the start of the note after.
const MOVED_PREVIEW_PROSE = [
  'These are the biggest expenses in most people\'s lives, and they deserve to be thought through in advance.',
  'Include beauty, but do not splash out unless it adds long-term value.',
  'Community spaces should be large and open.',
];

export default {
  name: 'book-arrange',
  description: 'Book View Arrange: neighbour preview, move, Undo; unplaced-notes link; Completion log',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle, expectViewRendered, pageHeaderTitled } = context;
    const chapter = () => page.getByRole('region', { name: CHAPTER });
    const chapterTitles = async () => chapter().locator('.bv-arrange-row__title').allInnerTexts();

    await context.openBookFromPicker(HOUSE_BOOK);

    await step('arrange', async () => {
      await navigate('Book View');
      await expectViewRendered('Book View', pageHeaderTitled(HOUSE_BOOK));
      await page.getByRole('button', { name: 'Arrange', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
      await expectViewRendered('Arrange', chapter());
      const titles = await chapterTitles();
      check('arrange: chapter lists its notes in book order', titles.join('|') === ORIGINAL_ORDER.join('|'), titles.join(' | '));
      check('arrange: first note cannot move up', await page.getByRole('button', { name: `Move up: ${ORIGINAL_ORDER[0]}` }).isDisabled());
      check('arrange: chapter links its unplaced notes',
        await page.getByRole('button', { name: '2 unplaced notes tagged #budget' }).count() === 1);
      await shot('arrange');
    });

    await step('neighbour-preview', async () => {
      await page.getByRole('button', { name: `Move down: ${ORIGINAL_ORDER[0]}` }).click();
      const confirm = page.getByRole('button', { name: 'Move here' });
      await expectViewRendered('neighbour preview', confirm);
      const preview = page.locator('.bv-arrange-preview');
      const sequence = await preview.locator('.placement-preview__neighbour-title, .placement-preview__note-title').allInnerTexts();
      check('preview: names the new neighbours', sequence.join('|') === MOVED_ORDER.join('|'), sequence.join(' | '));
      const prose = await preview.locator('.placement-preview__prose').allInnerTexts();
      check('preview: quotes the sentence before, the moving note and the sentence after', prose.join('|') === MOVED_PREVIEW_PROSE.join('|'), prose.join(' | '));
      check('preview: nothing written before confirming', (await chapterTitles()).join('|') === ORIGINAL_ORDER.join('|'));
      await shot('arrange-preview');
      await confirm.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const titles = await chapterTitles();
      check('move: chapter shows the new order', titles.join('|') === MOVED_ORDER.join('|'), titles.join(' | '));
      check('move: toast offers Undo', await page.getByRole('button', { name: /^Undo: move .* back$/ }).count() === 1);
      await shot('arrange-moved');
    });

    await step('undo', async () => {
      await page.getByRole('button', { name: /^Undo: move .* back$/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const titles = await chapterTitles();
      check('undo: original order restored', titles.join('|') === ORIGINAL_ORDER.join('|'), titles.join(' | '));
      check('undo: confirmed', await page.getByText('Move undone.').count() > 0);
      await shot('arrange-undone');
    });

    await step('unplaced-link', async () => {
      await page.getByRole('button', { name: '2 unplaced notes tagged #budget' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
      await expectViewRendered('Notebox', pageHeaderTitled('Notebox'));
      const scopeName = await page.getByRole('button', { name: /^Showing:/ }).first().getAttribute('aria-label');
      check('link: Notebox opens on To place', scopeName === 'Showing: To place, 2 notes', scopeName);
      check('link: focus chip names the category', (await page.locator('.notebox-category-focus').innerText()).includes('#budget'));
      await shot('notebox-category-focus');
    });

    await step('completion-log', async () => {
      await navigate('Book View');
      await expectViewRendered('Book View', pageHeaderTitled(HOUSE_BOOK));
      if (isPhone) {
        await page.getByRole('button', { name: 'More actions' }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await page.getByRole('menuitem', { name: 'Completion log' }).click();
      } else {
        await page.getByRole('button', { name: 'Completion log' }).click();
      }
      const log = page.getByRole('region', { name: 'Completion log' });
      await expectViewRendered('Completion log', log);
      check('log: a finished task is listed', await log.getByText('Book the blower-door test').count() === 1);
      await shot('completion-log');
      await page.getByRole('button', { name: 'Done', exact: true }).click();
      await settle();
      check('log: Done shows the book again', await page.locator('.bv-toc, .bv-toc-toggle').count() > 0);
    });
  },
};
