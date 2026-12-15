// "New in Analysis": a body-only note comes back as a marked row in its category; removing the
// category in another draft says where that note went; an untouched draft is discarded; a category
// that hides its notes says so; a failed create leaves nothing and a failed save keeps the text.
import { NOTE_WRITE_FAULTS } from '../fixtures/noteWriteFaults.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

const CATEGORY = 'Analysis';
const HIDING_CATEGORY = 'References';
const EMPTY_CATEGORY_LONG_NAME = 'Room acoustics and treatment measurements';
const FIRST_LINE = 'The bias shrinks when the head is free to move';
const ELSEWHERE_LINE = 'Ask the workshop about a taller stand';
const HIDDEN_LINE = 'Private reading note';
const UNSAVED_LINE = 'Typed while the disk was full';
const BODY_SELECTOR = '[contenteditable="true"]';
const SIMULATED_KEYBOARD_HEIGHT = 280;
// The autosave and the press on Back each try once; both must fail for the writer to be held.
const FAILED_SAVE_ATTEMPTS = 2;

export default {
  name: 'category-capture',
  description: 'New in a category: back to its row, category removed, untouched, hidden, failed create and save',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    const newInCategory = (name) => page.locator('.page-header').getByRole('button', { name: `New in ${name}` });
    const rows = () => page.locator('.cv-row');
    const markedRow = page.locator('.cv-row--just-captured');
    const body = page.locator(BODY_SELECTOR).first();
    const categoryLine = page.getByRole('group', { name: 'Note categories' });
    const toast = (text) => page.locator('.toast, [class*="toast"]').filter({ hasText: text }).first();
    const armFault = (name) => page.evaluate((faultName) => window.__E2E_MOCK_STATE.failNextWrite(faultName), name);
    const liveNoteCount = () => page.evaluate(() => window.__E2E_MOCK_STATE.liveNotes().length);
    const bodyHasFocus = () => page.evaluate((selector) => document.activeElement?.matches(selector) ?? false, BODY_SELECTOR);
    const overflowsSideways = () => page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    const startNoteIn = async (name) => {
      await newInCategory(name).click();
      await body.waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    };

    await context.openBookFromPicker('Sound localization');

    await step('category-header', async () => {
      await context.navigate(CATEGORY);
      await context.expectViewRendered('category', context.pageHeaderTitled(CATEGORY));
      const header = await page.locator('.page-header').innerText();
      check('header: hashtag and count stay', /#analysis/.test(header) && /3 notes/.test(header), header);
      check('header: no heading level or embedding coverage', !/\bH1\b|embedded|vector/.test(header), header);
      check('header: no sideways scroll', !(await overflowsSideways()));
      await shot('header');
      await page.getByRole('button', { name: 'More actions' }).click();
      await page.getByRole('menuitem', { name: 'Edit category' }).click();
      await page.getByText(/notes embedded/).waitFor({ state: 'visible' });
      await shot('category-editor');
      await page.getByRole('button', { name: 'Cancel' }).click();
    });

    await step('body-only-note-returns-to-its-row', async () => {
      await startNoteIn(CATEGORY);
      check('draft: body has focus', await bodyHasFocus());
      check('draft: shows its category', await categoryLine.getByText('#analysis').isVisible());
      await page.keyboard.type(FIRST_LINE);
      if (isPhone) await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('draft');
      if (isPhone) await hideSoftKeyboard(page);
      await context.goBack();
      await markedRow.waitFor({ state: 'visible' });
      check('back: the note is listed once', await rows().filter({ hasText: FIRST_LINE }).count() === 1);
      check('back: its row is the marked one', (await markedRow.innerText()).includes(FIRST_LINE));
      await shot('back-on-row');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('refreshed: still once, still marked',
        await rows().filter({ hasText: FIRST_LINE }).count() === 1 && await markedRow.count() === 1);
    });

    await step('category-removed-after-typing', async () => {
      await startNoteIn(CATEGORY);
      await page.keyboard.type(ELSEWHERE_LINE);
      await page.getByRole('button', { name: 'Remove #analysis from this note' }).click();
      check('removed: focus stays in the body', await bodyHasFocus());
      check('removed: says where the note will be', await categoryLine.getByText(/Not in #analysis/).isVisible());
      await shot('category-removed');
      await context.goBack();
      await toast('Saved without #analysis').waitFor({ state: 'visible' });
      check('removed: not in the category list', await rows().filter({ hasText: ELSEWHERE_LINE }).count() === 0);
      await shot('where-it-went');
      await context.navigate('Notebox');
      check('removed: the Notebox has it', await page.locator('.list-row').filter({ hasText: ELSEWHERE_LINE }).count() === 1);
    });

    await step('untouched-draft-is-discarded', async () => {
      await context.navigate(CATEGORY);
      const rowCount = await rows().count();
      await startNoteIn(CATEGORY);
      await context.goBack();
      const { createdNoteIds, trashedNoteIds } = await context.mockState();
      check('untouched: discarded', trashedNoteIds.includes(createdNoteIds.at(-1)), JSON.stringify({ createdNoteIds, trashedNoteIds }));
      check('untouched: no row added', await rows().count() === rowCount);
    });

    await step('failed-create', async () => {
      const notesBefore = await liveNoteCount();
      await armFault(NOTE_WRITE_FAULTS.create);
      await newInCategory(CATEGORY).click();
      await toast('Could not create the note').waitFor({ state: 'visible' });
      check('failed create: still on the category', await rows().count() > 0);
      check('failed create: no note left behind', await liveNoteCount() === notesBefore);
      await shot('failed-create');
      await toast('Could not create the note').getByRole('button', { name: /Dismiss|Close/ }).first().click();
    });

    await step('failed-save-keeps-text', async () => {
      await startNoteIn(CATEGORY);
      for (let attempt = 0; attempt < FAILED_SAVE_ATTEMPTS; attempt += 1) await armFault(NOTE_WRITE_FAULTS.update);
      await page.keyboard.type(UNSAVED_LINE);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      await context.goBack();
      check('failed save: still in the draft with its text', (await body.innerText()).includes(UNSAVED_LINE));
      await shot('failed-save');
      await context.goBack();
      await markedRow.filter({ hasText: UNSAVED_LINE }).waitFor({ state: 'visible' });
      check('failed save: the next Back saves it', true);
    });

    await step('category-that-hides-its-notes', async () => {
      await page.evaluate(() => {
        window.__E2E_MOCK_STATE.book().categories.find((category) => category.name === 'references').hide_tagged_notes = true;
      });
      // Reopening the book reads the changed category, as a toggle made elsewhere would.
      await context.openDrawer();
      await page.getByRole('button', { name: /^Switch book \(open: / }).click();
      await context.openBookFromPicker('Sound localization');
      await context.navigate(HIDING_CATEGORY);
      check('hiding: told before creating', await page.getByText(/a new note here is saved but not listed/).isVisible());
      await startNoteIn(HIDING_CATEGORY);
      await page.keyboard.type(HIDDEN_LINE);
      await shot('hiding-draft');
      await context.goBack();
      await toast('#references hides its notes').waitFor({ state: 'visible' });
      check('hiding: the note is not listed', await page.getByText(HIDDEN_LINE).count() === 0);
      await shot('hiding-returned');
    });

    await step('empty-category', async () => {
      await page.evaluate((longName) => {
        const { categories } = window.__E2E_MOCK_STATE.book();
        categories.push({ ...categories[0], name: 'acoustics', long_name: longName, hide_tagged_notes: false });
      }, EMPTY_CATEGORY_LONG_NAME);
      await context.openDrawer();
      await page.getByRole('button', { name: /^Switch book \(open: / }).click();
      await context.openBookFromPicker('Sound localization');
      await context.navigate(EMPTY_CATEGORY_LONG_NAME);
      check('empty: offers a new note', await page.locator('.empty-state').getByRole('button', { name: `New in ${EMPTY_CATEGORY_LONG_NAME}` }).isVisible());
      check('empty: a long name causes no sideways scroll', !(await overflowsSideways()));
      await shot('empty');
    });
  },
};
