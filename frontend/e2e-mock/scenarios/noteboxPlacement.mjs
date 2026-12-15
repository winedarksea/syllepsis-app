// Capture → place → review loop: Notebox scopes (Recent / To place), task rows with a status
// control, the Place in book dialog, Keep as reference, multi-select Add category, Previous/Next
// through the Notebox, discarding an untouched new note, Book View contents, search restoration
// on Back, sidebar counts and the Cmd/Ctrl+K shortcut.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SEARCH_SHORTCUT = process.platform === 'darwin' ? 'Meta+k' : 'Control+k';

export default {
  name: 'notebox-placement',
  description: 'Notebox scopes and rows, Place in book, reference, multi-select, triage, Book View, search Back',
  async run(context) {
    const { page, shot, step, check, navigate, settle, isPhone } = context;
    const newNoteButton = () => page.locator('main').getByRole('button', { name: 'New note', exact: true }).filter({ visible: true }).first();
    await context.openBookFromPicker('House Notes');

    const scopeButton = () => page.getByRole('button', { name: /^Showing:/ }).first();
    const chooseScope = async (label) => {
      await scopeButton().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('menuitemradio', { name: label }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    };
    const shownCount = async () => Number((await page.locator('.notebox-scope-count').first().innerText()).replace(/\D/g, ''));
    const rowTitled = (title) => page.locator('.list-row').filter({ has: page.locator('.list-row__title', { hasText: title }) }).first();

    await step('notebox-header', async () => {
      await shot('notebox');
      check('notebox: New note button visible', await newNoteButton().isVisible());
      const scopeName = await scopeButton().getAttribute('aria-label');
      check('notebox: a new book starts on "Recent n"', /^Showing: Recent, \d+ notes?$/.test(scopeName ?? ''), scopeName);
      check('notebox: scope count shown beside the scope', Number.isFinite(await shownCount()));
      check('notebox: no visible "Unsorted"', !(await page.locator('main').innerText()).includes('Unsorted'));
      check('notebox: no tinted placement strips', await page.locator('.list-row__action-strip').count() === 0);
      check('notebox: every row has its own actions menu', await page.locator('.notebox-row__menu-trigger').count() === await page.locator('.list-row').count());
    });

    await step('task-rows', async () => {
      const taskRow = rowTitled('Ask the engineer about basalt rebar');
      const rowText = await taskRow.innerText();
      check('tasks: row shows its due date', /Due /.test(rowText), rowText);
      check('tasks: "Todo" kind label replaced by the status', !/\bTodo\b/.test(rowText), rowText);
      const statusTrigger = taskRow.getByRole('button', { name: /^Status of .*: Open$/ });
      check('tasks: status control is a sibling of the open button', await statusTrigger.evaluate((element) => !element.closest('.list-row__body')));
      await statusTrigger.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('task-status-menu');
      await page.getByRole('menuitemradio', { name: 'In progress' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('tasks: status changed from the row', await taskRow.getByRole('button', { name: /: In progress$/ }).count() === 1);
    });

    await step('scope-to-place', async () => {
      await chooseScope('To place');
      const scopeName = await scopeButton().getAttribute('aria-label');
      check('to place: scope reads "To place n"', /^Showing: To place, \d+ notes?$/.test(scopeName ?? ''), scopeName);
      check('to place: every eligible row offers Place in book…', await page.locator('.notebox-row__place').count() > 0);
      await shot('notebox-to-place');
    });

    await step('sort-menu', async () => {
      await page.locator('.list-sort-menu-trigger').first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('notebox-sort-menu');
      const titleItem = page.getByRole('menuitemradio', { name: /^Title/ });
      check('sort: Title offered', await titleItem.count() > 0);
      await titleItem.first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const stored = await page.evaluate(() => localStorage.getItem('syllepsis.listSort.notebox'));
      check('sort: preference persisted', !!stored, String(stored));
    });

    await step('place-dialog', async () => {
      const rowsBefore = await page.locator('.list-row').count();
      // A row without a suggestion: with one, the dialog opens on it (placementDecisionFirst).
      await page.locator('.notebox-row').filter({ hasNot: page.locator('.notebox-row__suggestion') })
        .locator('.notebox-row__place').first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      const dialog = page.getByRole('dialog');
      check('place: dialog opens', await dialog.isVisible());
      await shot('place-dialog');
      check('place: commit disabled until a target is chosen', await dialog.getByRole('button', { name: /^Place in book$/ }).isDisabled());
      await dialog.getByText('Get it right the first time', { exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      await shot('place-dialog-preview');
      const dialogText = await dialog.innerText();
      check('place: preview strip names neighbours', /Get it right the first time/.test(dialogText) && /Private spaces can be small/.test(dialogText));
      await dialog.getByRole('button', { name: /^Place in book$/ }).click();
      await settle();
      const rowsAfter = await page.locator('.list-row').count();
      check('place: row leaves To place', rowsAfter === rowsBefore - 1, `${rowsBefore} → ${rowsAfter}`);
      await shot('notebox-after-place');
    });

    await step('keep-as-reference', async () => {
      const countBefore = await shownCount();
      const firstRow = page.locator('.list-row').first();
      await firstRow.locator('.notebox-row__menu-trigger').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('row-menu');
      await page.getByRole('menuitem', { name: 'Keep as reference' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('reference: row leaves To place', await shownCount() === countBefore - 1, `${countBefore} → ${await shownCount()}`);
      check('reference: toast with Undo', await page.getByRole('button', { name: /^Undo: Kept/ }).count() > 0);
    });

    await step('multi-select', async () => {
      await page.getByRole('button', { name: 'Select', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const rows = page.locator('.list-row__body');
      await rows.nth(0).click();
      await rows.nth(1).click();
      check('select: two rows selected', /2 selected/.test(await page.locator('.notebox-selection-count').innerText()));
      check('select: the selection header replaces the Notebox header', await page.locator('.notebox-header').count() === 0);
      await shot('multi-select');
      // Phones fold the bulk actions into one Actions menu.
      const actionsMenu = page.getByRole('button', { name: 'Actions for the selected notes' });
      if (await actionsMenu.count()) {
        await actionsMenu.click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await shot('multi-select-actions');
        await page.getByRole('menuitem', { name: 'Add category…' }).click();
      } else {
        await page.getByRole('button', { name: 'Add category…' }).click();
      }
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const picker = page.getByRole('dialog');
      await picker.getByLabel('Category').fill('budget');
      await shot('multi-select-category');
      await picker.getByRole('button', { name: 'Add category' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('select: bar closes after a full success', await page.locator('.notebox-selection-bar').count() === 0);
      check('select: success toast', await page.getByText(/Added #budget to 2 notes/).count() > 0);
    });

    await step('triage-loop', async () => {
      await page.locator('.list-row__body').first().click();
      await settle();
      const nextTitle = await context.runEditorAction(/^Next/);
      check('triage: Next walks the Notebox', /Next in Notebox/.test(nextTitle || ''), String(nextTitle));
      await settle();
      // Peek at Previous's title without moving: phones need the More menu open to read it.
      const previousTitle = isPhone
        ? await (async () => {
          await context.openMoreEditorActions();
          const title = await page.getByRole('menuitem', { name: /^Previous/ }).first().getAttribute('title');
          await page.keyboard.press('Escape');
          return title;
        })()
        : await page.locator('button[aria-label="Previous note"]').first().getAttribute('title');
      check('triage: Previous walks back in the Notebox', /Previous in Notebox/.test(previousTitle || ''), String(previousTitle));
      await shot('triage-editor');
      await context.goBack();
    });

    await step('untouched-new-note', async () => {
      const rowsBefore = await page.locator('.list-row').count();
      await newNoteButton().click();
      await settle();
      await context.goBack();
      check('cleanup: untouched new note goes to Trash', (await context.mockState()).trashedNoteIds.length === 1);
      check('cleanup: toast with Undo', await page.getByText('Empty note discarded').count() > 0
        && await page.getByRole('button', { name: /Undo/ }).count() > 0);
      await shot('discarded-toast');
      const rowsAfter = await page.locator('.list-row').count();
      check('cleanup: Notebox does not show it', rowsAfter === rowsBefore, `${rowsBefore} → ${rowsAfter}`);
    });

    await step('new-note-focus', async () => {
      await newNoteButton().click();
      await settle();
      check('new note: focus lands in the body', await page.evaluate(() => !!document.activeElement?.closest('[contenteditable="true"]')));
      await page.keyboard.type('Typed into a brand-new note.');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('new note: typing saved', (await context.mockState()).saveCount > 0);
      await shot('new-note');
      // Book position sits in the property fields: under the title on desktop, in Details on phones.
      const placeFromStrip = (await context.noteProperties()).getByRole('button', { name: 'Place in book…' });
      check('editor: the property fields offer "Place in book…"', await placeFromStrip.count() === 1);
      await shot('new-note-properties');
      await context.goBack();
      check('new note with text is kept (not trashed)', (await context.mockState()).trashedNoteIds.length === 1);
    });

    await step('book-view', async () => {
      await navigate('Book View');
      await shot('book');
      const depths = await page.evaluate(() => [...document.querySelectorAll('.bv-toc-item')].map((item) => item.style.getPropertyValue('--toc-depth')));
      check('book: contents indented by depth', depths.includes('1') && depths.includes('0'), depths.join(','));
      check('book: a current chapter is marked', await page.locator('.bv-toc a[aria-current="location"]').count() === 1);
    });

    await step('search-back', async () => {
      await context.runSearch('insulation');
      await shot('search');
      check('search: no "(untitled)" titles', !(await page.locator('main').innerText()).includes('(untitled)'));
      await page.locator('.list-row').first().click();
      await settle();
      check('search: single click opens in Read', await page.evaluate(() => !document.querySelector('[contenteditable="true"]')));
      await shot('search-opened');
      await context.goBack();
      const restoredQuery = await context.searchInput().inputValue();
      check('search: query restored after Back', restoredQuery === 'insulation', restoredQuery);
      check('search: results restored after Back', await page.locator('.list-row').count() > 0);
    });

    await step('sidebar-counts', async () => {
      await context.openDrawer();
      await shot('sidebar');
      const numbers = await page.locator('.sidebar').evaluate((element) => (element.innerText.match(/\b\d+\b/g) || []).length);
      check('sidebar: category counts shown', numbers > 0, `${numbers} numbers`);
      await context.closeDrawer();
    });

    await step('search-shortcut', async () => {
      await navigate('Notebox');
      await page.keyboard.press(SEARCH_SHORTCUT);
      await settle();
      check('shortcut: Cmd/Ctrl+K focuses the search box', await context.searchInput().evaluate((input) => input === document.activeElement));
    });
  },
};
