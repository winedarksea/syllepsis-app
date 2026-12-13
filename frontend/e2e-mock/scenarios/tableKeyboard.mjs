// Plan E2E scenario 5: in a 3×3 table grid, Tab walks the cells and leaves the grid from the last
// cell, and Shift+Tab leaves it from the first, instead of trapping focus on the same cell
// (editor/TableGridEditor.tsx with tableGridKeyboardNavigation.ts).
const BOOK_NAME = 'House Notes';
// A new table note starts as core's empty 5×3 grid; deleting the last row twice makes it 3×3.
const NEW_TABLE_ROW_COUNT = 5;
const TARGET_ROW_COUNT = 3;
const TARGET_COLUMN_COUNT = 3;
const CELL_SELECTOR = '[data-cell]';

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
    const { page, shot, step, check, settle, expectViewRendered } = context;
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
  },
};
