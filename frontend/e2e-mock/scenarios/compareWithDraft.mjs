// Compare with draft: the writer has retyped a journal passage with one value wrong. From the
// draft's lookup they compare it with the found passage (the value marked on both sides), replace
// the selection with the passage and step back with Ctrl/Cmd+Z, then insert the passage with its
// source link and take it out with the toast's Undo. Nothing is saved but by the usual save.
import { MOUNTING_ANGLE_PHRASE, TRIALS_MENTIONING_MOUNTING_ANGLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const DRAFT_NOTE_TITLE = 'Elevation bias hypothesis';
const CHOSEN_HEADING = `Trial ${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const FOUND_VALUE = '0.5°';
const RETYPED_VALUE = '0.8°';
const RETYPED_PASSAGE = `Checked the ${MOUNTING_ANGLE_PHRASE} again after Trial 14: all brackets level to within ${RETYPED_VALUE}. `
  + 'The remaining elevation bias must come from the response arc, not the speakers.';
const IS_APPLE = process.platform === 'darwin';
const LINK_SHORTCUT = IS_APPLE ? 'Meta+k' : 'Control+k';
const UNDO_SHORTCUT = IS_APPLE ? 'Meta+z' : 'Control+z';
const SAVE_SHORTCUT = IS_APPLE ? 'Meta+s' : 'Control+s';
const DOCUMENT_END_KEY = IS_APPLE ? 'Meta+ArrowDown' : 'Control+End';
const BODY_SELECTOR = '[contenteditable="true"]';

function noteIdTitled(page, title) {
  return page.evaluate((wanted) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === wanted)?.id ?? null, title);
}

function bodyParagraphTexts(page) {
  return page.locator(`${BODY_SELECTOR} p`).allInnerTexts();
}

export default {
  name: 'compare-with-draft',
  description: 'Compare a retyped passage with the found one, replace and undo, insert with a source link and undo',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const draftId = await noteIdTitled(page, DRAFT_NOTE_TITLE);
    const lookupDialog = page.getByRole('dialog', { name: 'Link to a note' });
    const compareDialog = page.getByRole('dialog', { name: /Compare with draft|Preview/ });
    const compareFromLookup = async () => {
      if (isPhone) {
        await page.getByRole('button', { name: 'Insert', exact: true }).filter({ visible: true }).first().click();
        await page.getByRole('button', { name: /^Link to existing note/ }).filter({ visible: true }).first().click();
      } else {
        await page.keyboard.press(LINK_SHORTCUT);
      }
      await lookupDialog.waitFor({ state: 'visible' });
      await page.getByRole('combobox', { name: 'Find a note' }).fill(MOUNTING_ANGLE_PHRASE);
      const chosenOption = page.getByRole('option', { name: new RegExp(`^${CHOSEN_HEADING}`) });
      await chosenOption.waitFor({ state: 'visible' });
      // Arrow keys: a click on a row peeks at it.
      while (await chosenOption.getAttribute('aria-selected') !== 'true') await page.keyboard.press('ArrowDown');
      await lookupDialog.getByRole('button', { name: 'Compare with draft…' }).click();
      await compareDialog.getByRole('region', { name: 'Found passage' }).waitFor({ state: 'visible' });
    };

    await step('retype-and-select', async () => {
      await context.runSearch(DRAFT_NOTE_TITLE);
      await context.openListRow(DRAFT_NOTE_TITLE);
      await context.switchNoteMode('Edit');
      await context.expectViewRendered('Editor', page.locator(BODY_SELECTOR));
      await page.locator(BODY_SELECTOR).first().click();
      await page.keyboard.press(DOCUMENT_END_KEY);
      await page.keyboard.press('Enter');
      // One input event: ~170 keystrokes typed at machine speed trip Lexical's cascading-update
      // guard, which drops queued updates (TODO.md).
      await page.keyboard.insertText(RETYPED_PASSAGE);
      // The browser selection; Lexical takes it over on selectionchange, as with a drag.
      await page.locator(`${BODY_SELECTOR} p`).last().evaluate((paragraph) => window.getSelection().selectAllChildren(paragraph));
      await settle();
      check('retype: the editor kept up', await page.getByText('endlessly enqueueing').count() === 0);
    });

    await step('compare', async () => {
      await compareFromLookup();
      const marked = (side) => compareDialog.getByRole('region', { name: side }).locator('mark.wording-difference').allInnerTexts();
      check('compare: the found value is marked', (await marked('Found passage')).includes(FOUND_VALUE.replace('°', '')), (await marked('Found passage')).join());
      check('compare: the retyped value is marked', (await marked('Your draft')).includes(RETYPED_VALUE.replace('°', '')), (await marked('Your draft')).join());
      check('compare: says the values differ', await compareDialog.getByText(/^Different values/).count() === 1);
      await shot('compare-with-draft');
    });

    await step('replace-and-undo', async () => {
      await compareDialog.getByRole('button', { name: 'Replace selection with passage…' }).click();
      const preview = compareDialog.getByRole('region', { name: 'Your draft after the change' });
      check('replace preview: shows what goes and comes', await preview.locator('del').count() === 1 && await preview.locator('ins').count() === 1);
      await shot('replace-preview');
      await compareDialog.getByRole('button', { name: 'Replace', exact: true }).click();
      await compareDialog.waitFor({ state: 'detached' });
      await page.locator('.toast-message', { hasText: 'Selection replaced with the passage.' }).first().waitFor({ state: 'visible' });
      const replaced = (await bodyParagraphTexts(page)).at(-1);
      check('replace: the draft now has the found value', replaced?.includes(FOUND_VALUE) && !replaced.includes(RETYPED_VALUE), replaced);
      await page.keyboard.press(UNDO_SHORTCUT);
      await settle();
      const undone = (await bodyParagraphTexts(page)).at(-1);
      check('replace: one Ctrl/Cmd+Z brings the retyped text back', undone === RETYPED_PASSAGE, undone);
    });

    await step('insert-and-toast-undo', async () => {
      await page.locator(`${BODY_SELECTOR} p`).last().click();
      await page.keyboard.press(DOCUMENT_END_KEY);
      const paragraphCountBefore = (await bodyParagraphTexts(page)).length;
      await compareFromLookup();
      await compareDialog.getByRole('button', { name: 'Insert passage at cursor…' }).click();
      await shot('insert-preview');
      await compareDialog.getByRole('button', { name: 'Insert', exact: true }).click();
      await compareDialog.waitFor({ state: 'detached' });
      const sourceLink = page.locator(`${BODY_SELECTOR} a`, { hasText: CHOSEN_HEADING });
      await sourceLink.first().waitFor({ state: 'visible' });
      const paragraphs = await bodyParagraphTexts(page);
      check('insert: the passage, then a link to its section', paragraphs.length === paragraphCountBefore + 2
        && paragraphs.at(-2).includes(FOUND_VALUE) && paragraphs.at(-1).startsWith('From '), paragraphs.slice(-3).join(' | '));
      await shot('passage-inserted');
      await page.getByRole('button', { name: 'Undo: take the inserted passage out' }).first().click();
      await settle();
      check('insert: the toast Undo takes it out', (await bodyParagraphTexts(page)).length === paragraphCountBefore && await sourceLink.count() === 0);
      await page.keyboard.press(SAVE_SHORTCUT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const stored = await page.evaluate((id) => window.__E2E_MOCK_STATE.noteById(id).body, draftId);
      check('save: the draft keeps the retyped text and nothing inserted', stored.includes(RETYPED_PASSAGE) && !stored.includes('From ['), stored.slice(-200));
    });
  },
};
