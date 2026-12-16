// The editor's secondary controls stay out of the writer's way: a table keeps one line of tools and
// names its target before a delete, Related notes is one quiet row, and Details gives each kind of
// choice its own control, with each effect of "Private" spelled out.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const TABLE_NOTE_TITLE = 'Speaker arc geometry';
const MIN_TOUCH_TARGET_PX = 44;
/** One 44 px row plus a hairline. */
const MAX_RELATED_BAR_PX = 46;
const MAX_TOOLBAR_PX = 46;

export default {
  name: 'editor-controls',
  description: 'Table menus, the Related row and the Details controls, with caret and selection kept',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    await context.runSearch(TABLE_NOTE_TITLE);
    await context.openListRow(TABLE_NOTE_TITLE);
    await context.switchNoteMode('Edit');
    const tools = page.getByRole('group', { name: 'Table editing tools' }).first();
    const cell = (row, column) => page.getByRole('textbox', { name: `Row ${row}, column ${column}`, exact: true }).first();
    const contextLine = page.getByTestId('table-cell-context-line');
    const savedBody = () => page.evaluate((title) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === title).body, TABLE_NOTE_TITLE);

    await step('table-at-rest', async () => {
      await tools.waitFor({ state: 'visible' });
      const firstRow = await cell(1, 1).boundingBox();
      check('table: the first grid row shows without scrolling', firstRow.y + firstRow.height <= page.viewportSize().height, JSON.stringify(firstRow));
      const box = await tools.boundingBox();
      check('table: one line of tools', box.height <= MAX_TOOLBAR_PX, `${box.height}`);
      check('table: a column can be added with no cell chosen', await tools.getByRole('button', { name: 'Add column' }).isVisible());
      await shot('table');
      await tools.getByRole('button', { name: 'Table', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('table-menu');
      await page.keyboard.press('ArrowDown');
      check('table menu: arrow keys move inside it', await page.evaluate(() => document.activeElement?.getAttribute('role')) === 'menuitem');
      await page.keyboard.press('Escape');
      check('table menu: Escape closes it', await page.getByRole('menu').count() === 0);
    });

    await step('table-cell-chosen', async () => {
      const gridTop = (await cell(1, 1).boundingBox()).y;
      await cell(3, 2).click();
      check('cell: the toolbar names row and column', (await contextLine.textContent()) === 'S7 · Azimuth', await contextLine.textContent());
      check('cell: choosing one does not move the grid', Math.abs((await cell(1, 1).boundingBox()).y - gridTop) < 1);
      await tools.getByRole('button', { name: 'Row', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const deleteRow = page.getByRole('menuitem', { name: 'Delete row “S7”' });
      await deleteRow.focus();
      check('delete: the row is marked first', await page.locator('.table-grid-cell--deletion-preview').count() === 2);
      await shot('row-menu');
      await deleteRow.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('delete: the row is gone', !(await savedBody()).includes('S7'), await savedBody());
      await page.getByRole('button', { name: 'Undo' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('delete: Undo puts it back', (await savedBody()).includes('S7'), await savedBody());
      await cell(1, 1).click();
      await tools.getByRole('button', { name: 'Row', exact: true }).click();
      check('header: cannot be deleted', await page.getByRole('menuitem', { name: 'The header row cannot be deleted' }).isDisabled());
      await page.keyboard.press('Escape');
    });

    await step('related', async () => {
      if (!isPhone) return; // The desktop docks Related in the rail.
      await cell(3, 2).click();
      const bar = page.locator('.rc-root');
      await bar.waitFor({ state: 'visible' });
      const box = await bar.boundingBox();
      check('related: one row and a hairline', box.height >= MIN_TOUCH_TARGET_PX && box.height <= MAX_RELATED_BAR_PX, `${box.height}`);
      await bar.getByRole('button', { name: /Related notes/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPanelToggle);
      await shot('related-open');
      check('related: each card says why', await bar.locator('.rc-reason').first().isVisible());
      await bar.locator('.rc-card').first().click();
      await page.getByRole('dialog').waitFor({ state: 'visible' });
      await page.keyboard.press('Escape');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('related: the chosen cell survives a peek', (await contextLine.textContent()) === 'S7 · Azimuth');
      await bar.getByRole('button', { name: /Related notes/ }).click();
    });

    await step('details', async () => {
      if (isPhone) await context.noteProperties();
      else {
        await page.locator('.editor-details-toggle').click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      }
      const panel = page.locator('.meta-panel');
      await panel.getByRole('button', { name: /^Workflow/ }).scrollIntoViewIfNeeded();
      await shot('details');
      await panel.getByRole('button', { name: /^Workflow/ }).click();
      check('workflow: the active priority is stated, not only colored',
        await panel.getByRole('button', { name: 'Standard', pressed: true }).locator('.material-symbols-outlined').count() === 1);
      await panel.getByRole('switch', { name: 'Archived' }).scrollIntoViewIfNeeded();
      check('workflow: the editing lock shows its value', await panel.getByLabel('Editing lock').inputValue() === 'none');
      await shot('details-workflow');
      await panel.getByRole('button', { name: /^Privacy/ }).click();
      await panel.getByRole('switch', { name: 'Exclude from search' }).click();
      await panel.getByRole('button', { name: /PIN/ }).scrollIntoViewIfNeeded();
      await shot('details-privacy');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const lifecycle = await page.evaluate((title) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === title), TABLE_NOTE_TITLE);
      check('privacy: search visibility changes alone',
        lifecycle.metadata.lifecycle.exclude_from_search === true && !lifecycle.metadata.lifecycle.hidden
        && !lifecycle.metadata.lifecycle.exclude_from_publish && !lifecycle.pin_locked, JSON.stringify(lifecycle.metadata.lifecycle));
      check('details: no sideways scroll', await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
    });
  },
};
