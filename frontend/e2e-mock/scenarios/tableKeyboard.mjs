// Plan E2E scenario 5: in a 3×3 table grid, Tab walks the cells and leaves the grid from the last
// cell, and Shift+Tab leaves it from the first, instead of trapping focus on the same cell
// (editor/TableGridEditor.tsx with tableGridKeyboardNavigation.ts). Then a pasted 20-trial grid:
// the header row stays visible when the grid scrolls down, and on phones a focused cell panned
// away from its labels names them in the compact context line ("Trial 10 · Level"), with Pin
// first column keeping the row labels in view.
const BOOK_NAME = 'House Notes';
// A new table note starts as core's empty 5×3 grid; deleting the last row twice makes it 3×3.
const NEW_TABLE_ROW_COUNT = 5;
const TARGET_ROW_COUNT = 3;
const TARGET_COLUMN_COUNT = 3;
const CELL_SELECTOR = '[data-cell]';

const TRIAL_COLUMN_HEADERS = ['Trial', 'Range', 'Azimuth', 'Elevation', 'Level', 'Notes'];
const TRIAL_ROW_COUNT = 20;
const FOCUSED_TRIAL_ROW_INDEX = 10;
const FOCUSED_TRIAL_COLUMN_INDEX = 4;
const EXPECTED_CONTEXT_LINE = `Trial ${FOCUSED_TRIAL_ROW_INDEX} · ${TRIAL_COLUMN_HEADERS[FOCUSED_TRIAL_COLUMN_INDEX]}`;
const STICKY_TOLERANCE_PIXELS = 2;
const SCROLL_BOX_SELECTOR = '.table-editor-area--note .table-editor-scroll';
const CONTEXT_LINE_SELECTOR = '[data-testid="table-cell-context-line"]';

/** The trials grid as tab-separated text, header row first, the way a spreadsheet copies it. */
function trialsGridText() {
  const bodyRows = Array.from({ length: TRIAL_ROW_COUNT }, (_, index) => TRIAL_COLUMN_HEADERS
    .map((header, columnIndex) => (columnIndex === 0 ? `Trial ${index + 1}` : `${header} ${index + 1}`)));
  return [TRIAL_COLUMN_HEADERS, ...bodyRows].map((row) => row.join('\t')).join('\n');
}

/** Pastes text into a cell through a real paste event (the grid's multi-cell paste path). */
function pasteIntoCell(cellLocator, text) {
  return cellLocator.evaluate((input, pastedText) => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', pastedText);
    input.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }));
  }, text);
}

/** Scrolls the grid's scroll box (a pan) and reports where its sticky edges sit. */
function scrollGridAndMeasure(page, { left, top }) {
  return page.locator(SCROLL_BOX_SELECTOR).evaluate((scrollBox, offsets) => {
    if (offsets.left !== undefined) scrollBox.scrollLeft = offsets.left === 'end' ? scrollBox.scrollWidth : offsets.left;
    if (offsets.top !== undefined) scrollBox.scrollTop = offsets.top === 'end' ? scrollBox.scrollHeight : offsets.top;
    const boxRect = scrollBox.getBoundingClientRect();
    const headerRect = scrollBox.querySelector('.table-header-row .table-grid-cell').getBoundingClientRect();
    const firstColumnRect = scrollBox.querySelector('[data-cell="10-0"]').closest('td').getBoundingClientRect();
    return {
      scrollLeft: scrollBox.scrollLeft,
      scrollTop: scrollBox.scrollTop,
      canScrollVertically: scrollBox.scrollHeight > scrollBox.clientHeight,
      headerTopOffset: headerRect.top - boxRect.top,
      firstColumnLeftOffset: firstColumnRect.left - boxRect.left,
    };
  }, { left, top });
}

const cellLabel = (row, column) => `Row ${row}, column ${column}`;

/** What has focus: a grid cell's coordinates, or a description of the element outside the grid. */
function focusedTarget(page) {
  return page.evaluate(() => {
    const focused = document.activeElement;
    return {
      cell: focused?.getAttribute('data-cell') ?? null,
      outsideGrid: !!focused && focused !== document.body && !focused.hasAttribute('data-cell'),
      description: focused ? `${focused.tagName.toLowerCase()} ${focused.getAttribute('aria-label') ?? focused.textContent?.trim().slice(0, 40) ?? ''}` : 'nothing',
    };
  });
}

export default {
  name: 'table-keyboard',
  description: '3×3 table grid: Tab leaves from the last cell, Shift+Tab from the first',
  async run(context) {
    const { page, shot, step, check, settle, expectViewRendered, isPhone } = context;
    const cell = (row, column) => page.getByRole('textbox', { name: cellLabel(row, column), exact: true }).first();

    await context.openBookFromPicker(BOOK_NAME);

    await step('new-table', async () => {
      await context.openDrawer();
      await page.locator('.sidebar').getByRole('button', { name: 'Create another type' }).first().click();
      await settle();
      await page.getByRole('menuitem', { name: 'New table' }).click();
      await settle();
      await expectViewRendered('table grid', page.locator(CELL_SELECTOR));
      check('new table: starts with the default rows', await page.locator(`${CELL_SELECTOR}[data-cell$="-0"]`).count() === NEW_TABLE_ROW_COUNT);
    });

    await step('make-3x3', async () => {
      const deleteLastRow = page.getByRole('button', { name: 'Delete last row' }).first();
      for (let rowCount = NEW_TABLE_ROW_COUNT; rowCount > TARGET_ROW_COUNT; rowCount--) {
        await deleteLastRow.click();
        await settle();
      }
      check('grid: 3×3', await page.locator(CELL_SELECTOR).count() === TARGET_ROW_COUNT * TARGET_COLUMN_COUNT);
      await cell(1, 1).fill('Speaker');
      await shot('10-table-3x3');
    });

    await step('tab-inside-the-grid', async () => {
      await cell(1, 1).focus();
      await page.keyboard.press('Tab');
      check('Tab: moves to the next cell', (await focusedTarget(page)).cell === '0-1');
      await cell(1, TARGET_COLUMN_COUNT).focus();
      await page.keyboard.press('Tab');
      check('Tab: wraps to the next row', (await focusedTarget(page)).cell === '1-0');
    });

    await step('tab-leaves-from-last-cell', async () => {
      await cell(TARGET_ROW_COUNT, TARGET_COLUMN_COUNT).focus();
      await page.keyboard.press('Tab');
      const target = await focusedTarget(page);
      check('Tab at the last cell: focus leaves the grid', target.outsideGrid, target.description);
      await shot('20-tab-left-grid');
    });

    await step('shift-tab-leaves-from-first-cell', async () => {
      await cell(1, 1).focus();
      await page.keyboard.press('Shift+Tab');
      const target = await focusedTarget(page);
      check('Shift+Tab at the first cell: focus leaves the grid', target.outsideGrid, target.description);
    });

    await step('trials-grid-sticky-header', async () => {
      await pasteIntoCell(cell(1, 1), trialsGridText());
      await settle();
      check('trials grid: pasted', await page.locator(CELL_SELECTOR).count() === (TRIAL_ROW_COUNT + 1) * TRIAL_COLUMN_HEADERS.length);
      const scrolled = await scrollGridAndMeasure(page, { top: 'end' });
      check('grid: scrolls vertically inside its box', scrolled.canScrollVertically && scrolled.scrollTop > 0, JSON.stringify(scrolled));
      check('header row: stays at the top while scrolled down',
        Math.abs(scrolled.headerTopOffset) <= STICKY_TOLERANCE_PIXELS, `header ${scrolled.headerTopOffset.toFixed(1)} px from top`);
      await shot('30-header-sticky');
    });

    await step('focused-cell-context-after-pan', async () => {
      const focusedCell = cell(FOCUSED_TRIAL_ROW_INDEX + 1, FOCUSED_TRIAL_COLUMN_INDEX + 1);
      await focusedCell.focus();
      await settle();
      const focusedCellClearOfHeader = await focusedCell.evaluate((input) => {
        const headerRow = input.closest('table').querySelector('.table-header-row');
        return input.getBoundingClientRect().top - headerRow.getBoundingClientRect().bottom;
      });
      check('focused cell: scrolled clear of the sticky header',
        focusedCellClearOfHeader >= -STICKY_TOLERANCE_PIXELS, `${focusedCellClearOfHeader.toFixed(1)} px below the header`);
      const contextLine = page.locator(CONTEXT_LINE_SELECTOR);
      if (!isPhone) {
        check('wide layout: tools stay, no context line', await contextLine.count() === 0);
        return;
      }
      // Six columns fit a desktop grid; only a phone's grid pans sideways.
      const panned = await scrollGridAndMeasure(page, { left: 'end' });
      check('grid: panned sideways', panned.scrollLeft > 0, JSON.stringify(panned));
      check('context line: names the row label and column header',
        (await contextLine.textContent())?.trim() === EXPECTED_CONTEXT_LINE, await contextLine.textContent());
      check('context line: visible', await contextLine.isVisible());
      const headerStillVisible = await scrollGridAndMeasure(page, {});
      check('header row: still at the top after the pan',
        Math.abs(headerStillVisible.headerTopOffset) <= STICKY_TOLERANCE_PIXELS, `${headerStillVisible.headerTopOffset.toFixed(1)} px`);
      await shot('40-context-line');

      await page.getByRole('button', { name: 'Table tools' }).click();
      await page.getByRole('button', { name: 'Pin first column' }).click();
      await settle();
      const pinned = await scrollGridAndMeasure(page, { left: 'end' });
      check('pin first column: row labels stay at the left edge',
        Math.abs(pinned.firstColumnLeftOffset) <= STICKY_TOLERANCE_PIXELS, `${pinned.firstColumnLeftOffset.toFixed(1)} px`);
      await shot('50-first-column-pinned');
    });
  },
};
