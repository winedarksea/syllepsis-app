// Knowledge Packs: the export says what leaves the book (a note in two chosen categories counts
// once, a locked note is skipped, a hidden one stays out) before a file is written, readable copies
// take a confirmation, and an import keeps a local edit unless told otherwise.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const BOOK_NAME = 'Sound localization';
const CHOSEN_CATEGORIES = ['methods', 'equipment'];
const GUTTER_PX = 16;

export default {
  name: 'knowledge-packs',
  description: 'Scope-first export with exact counts and a locked-note confirmation; import that keeps local edits',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    const button = (name) => page.getByRole('button', { name, exact: true });
    const fitsAcross = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
    await context.openBookFromPicker(BOOK_NAME);
    // One chosen note is locked and one hidden; the expected count comes from the notes themselves.
    const expected = await page.evaluate((chosen) => {
      const covered = window.__E2E_MOCK_STATE.liveNotes().filter((note) => note.categories.some((name) => chosen.includes(name)));
      covered[0].pin_locked = true;
      covered[1].metadata.lifecycle = { ...covered[1].metadata.lifecycle, hidden: true };
      const included = covered.slice(2);
      return { notes: included.length, categories: new Set(included.flatMap((note) => note.categories)).size };
    }, CHOSEN_CATEGORIES);

    await step('export', async () => {
      await context.navigate('Packs');
      await button('Save pack…').waitFor({ state: 'visible' });
      check('export: nothing to save before something is chosen', await button('Save pack…').isDisabled());
      if (isPhone) {
        const header = await page.locator('.page-header').boundingBox();
        const strip = await page.getByRole('group', { name: 'Export or import' }).boundingBox();
        check('phone: header is flush', header.x === 0 && header.y === 0 && header.width === page.viewportSize().width, JSON.stringify(header));
        check('phone: one 16 px gutter', strip.x === GUTTER_PX && strip.width === page.viewportSize().width - 2 * GUTTER_PX, JSON.stringify(strip));
      }
      await shot('export-empty');
      for (const category of CHOSEN_CATEGORIES) await page.getByLabel(`#${category}`, { exact: true }).check();
      await page.getByRole('button', { name: /^Categories/, expanded: true }).click();
      await page.getByText(`${expected.notes} notes · ${expected.categories} ${expected.categories === 1 ? 'category' : 'categories'}`).waitFor({ state: 'visible' });
      check('export: says what stays home', await page.getByText('1 locked note skipped. 1 hidden note stays out. No commentary included.').isVisible());
      await page.getByLabel('Pack name').fill('Field handbook');
      await shot('export-ready');
      check('export: fits across', await fitsAcross());

      await page.getByLabel('PIN-locked notes').selectOption('decrypt');
      await page.getByText(`${expected.notes + 1} notes`, { exact: false }).first().waitFor({ state: 'visible' });
      await shot('export-readable-copies');
      await button('Save pack…').click();
      const confirmation = page.getByRole('alertdialog').or(page.getByRole('dialog')).first();
      await confirmation.waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('export-confirm');
      await confirmation.getByRole('button', { name: 'Cancel' }).click();
      check('export: cancel writes nothing', await page.evaluate(() => window.__E2E_MOCK_STATE.packExports.length) === 0);
      await page.getByLabel('PIN-locked notes').selectOption('skip');
      await button('Save pack…').and(page.locator(':enabled')).click();
      await page.getByText('Saved “Field handbook” 1.0.0. Skipped 1 locked note.').waitFor({ state: 'visible' });
      const [spec] = await page.evaluate(() => window.__E2E_MOCK_STATE.packExports);
      check('export: suggested id, locked skipped', spec.id === 'field-handbook' && spec.locked_note_handling === 'skip', JSON.stringify(spec));
      check('export: offers the next version', await page.getByRole('button', { name: /field-handbook · 1\.0\.1/ }).isVisible());
      await shot('export-saved');
    });

    await step('import', async () => {
      await button('Import').click();
      await button('Choose pack file…').click();
      await page.getByText('Field handbook · v1.1.0').waitFor({ state: 'visible' });
      await settle();
      check('import: the local edit will be kept', await page.getByText('Your local edit will be kept.').isVisible());
      await shot('import-review');
      check('import: fits across', await fitsAcross());
      await page.getByRole('button', { name: /^3 new notes/ }).click();
      await page.getByRole('button', { name: /^Category mapping/ }).click();
      await page.getByLabel('Wand batteries').uncheck();
      await shot('import-review-open');
      await button(`Import 3 notes into ${BOOK_NAME}`).click();
      await page.getByText(/Imported 3, created 1 category\./).waitFor({ state: 'visible' });
      const [options] = await page.evaluate(() => window.__E2E_MOCK_STATE.packImports);
      check('import: sends only what was reviewed', options.selected_note_ids.length === 3 && Object.keys(options.resolutions).length === 0, JSON.stringify(options));
      await button('Create new book').first().click();
      check('new book: says the whole pack goes in', await page.getByText(/The whole pack goes in: 5 notes\./).isVisible());
      await shot('import-new-book');
    });
  },
};
