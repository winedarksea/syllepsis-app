// Capture → place → review loop from the 2026-12-12 wave: Notebox header and sort, the Place in
// book dialog, Previous/Next through the Notebox, discarding an untouched new note, Book View
// contents, search restoration on Back, sidebar counts and the Cmd/Ctrl+K shortcut.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SEARCH_SHORTCUT = process.platform === 'darwin' ? 'Meta+k' : 'Control+k';

export default {
  name: 'notebox-placement',
  description: 'Notebox, Place in book, triage Previous/Next, new-note cleanup, Book View, search Back',
  async run(context) {
    const { page, shot, step, check, navigate, settle, isPhone } = context;
    const newNoteButton = () => page.locator('main button:visible', { hasText: 'New note' }).first();
    await context.openBookFromPicker('House Notes');

    await step('notebox-header', async () => {
      await shot('notebox');
      check('notebox: New note button visible', await newNoteButton().isVisible());
      const scope = page.getByRole('button', { name: /Not in book/ }).first();
      const scopeText = await scope.innerText();
      check('notebox: scope reads "Not in book · n"', /Not in book\s*·\s*\d+/.test(scopeText), scopeText);
      check('notebox: no visible "Unsorted"', !(await page.locator('main').innerText()).includes('Unsorted'));
      check('notebox: action strips under rows', await page.locator('.list-row__action-strip').count() > 0);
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
      await page.locator('.list-row__action-strip').getByRole('button', { name: /^Place…$|Place in book…/ }).first().click();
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
      check('place: row leaves the Not-in-book list', rowsAfter === rowsBefore - 1, `${rowsBefore} → ${rowsAfter}`);
      await shot('notebox-after-place');
    });

    await step('triage-loop', async () => {
      await page.locator('.list-row').first().click();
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
      await context.runEditorAction(/^Details/);
      await page.getByText('Place in book', { exact: true }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('editor-place-section');
      check('editor: Details offers "Place in book…"', await page.getByRole('button', { name: /Place in book…/ }).count() > 0);
      if (isPhone) await page.keyboard.press('Escape');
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
