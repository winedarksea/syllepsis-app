// Review page 3: halfway through a note, start a second thought with Insert ▸ New linked note, come
// Back to the same sentence with the link in view and finish it. A failed save starts nothing; a
// selection can be extracted from the same menu. Phones: one title on screen, and a heading picker.
import { JOURNAL_NOTE_TITLE } from '../fixtures/books/soundLocalizationBook.js';
import { NOTE_WRITE_FAULTS } from '../fixtures/noteWriteFaults.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const CATEGORY = 'Analysis';
const BODY_SELECTOR = '[contenteditable="true"]';
const SENTENCE_START = 'The bias shrinks when the head is free to move.';
const SENTENCE_END = ' holds the raw numbers.';
const CHILD_LINE = 'Raw numbers by trial';
const UNSAVED_WORDS = ' Typed while the disk was full.';
const JOURNAL_SECTION = 'Trial 12';
const SUBPIXEL_TOLERANCE = 1;
const LONG_NOTE_PARAGRAPHS = 30;
const PARAGRAPH_FILLER = 'Keep the arc level and the room quiet.';
// The autosave and the action each try once.
const FAILED_SAVE_ATTEMPTS = 2;
// A heading jumped to ends up in the top part of the screen, not merely somewhere on it.
const LANDED_HEADING_MAX_TOP_FRACTION = 0.45;

export default {
  name: 'new-linked-note',
  description: 'A linked note started mid-sentence and the way back; failed save; extract from Insert; phone title and headings',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    const body = page.locator(BODY_SELECTOR).first();
    const liveNoteCount = () => page.evaluate(() => window.__E2E_MOCK_STATE.liveNotes().length);
    const noteWithText = (text) => page.evaluate((wanted) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.body.includes(wanted)) ?? null, text);
    const chooseInsert = async (name) => {
      if (isPhone) await page.getByRole('button', { name: 'Insert', exact: true }).filter({ visible: true }).first().click();
      await page.getByRole('button', { name }).filter({ visible: true }).first().click();
    };
    await context.openBookFromPicker('Sound localization');

    await step('start-in-a-category', async () => {
      await context.navigate(CATEGORY);
      await page.locator('.page-header').getByRole('button', { name: `New in ${CATEGORY}` }).click();
      await body.waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      // Long enough that the caret is far from the top, so the way back has a place to lose.
      for (let index = 0; index < LONG_NOTE_PARAGRAPHS; index += 1) {
        await page.keyboard.type(`${PARAGRAPH_FILLER} ${index + 1}`);
        await page.keyboard.press('Enter');
      }
      await page.keyboard.type(SENTENCE_START);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      if (isPhone) {
        const header = await page.locator('.editor-header-main').innerText();
        check('phone: the header names the note once its title scrolled away', header.includes('Untitled'), header);
      }
      await shot('caret-at-the-end');
    });

    await step('new-linked-note', async () => {
      if (isPhone) {
        await page.getByRole('button', { name: 'Insert', exact: true }).filter({ visible: true }).first().click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        check('insert: no Extract without a selection', await page.getByRole('button', { name: 'Extract selection' }).count() === 0);
        await shot('insert-menu');
        await page.getByRole('button', { name: 'New linked note' }).click();
      } else await chooseInsert('New linked note');
      await page.getByRole('group', { name: 'Note categories' }).waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      check('child: suggests the category, removable', await page.getByRole('button', { name: 'Remove #analysis from this note' }).count() === 1);
      const parent = await noteWithText(SENTENCE_START);
      check('parent: saved with the link before the child opened', /free to move\. \[New note\]\(syllepsis:\/\/note\//.test(parent?.body ?? ''), parent?.body.slice(-120));
      check('child: not in the manuscript', await page.evaluate(() => window.__E2E_MOCK_STATE.liveNotes().every((note) => note.title !== '' || !note.sorted)));
      await page.keyboard.type(CHILD_LINE);
      if (isPhone) {
        const header = await page.locator('.editor-header-main').innerText();
        check('phone: the header names the parent, the way back', header.includes(PARAGRAPH_FILLER.slice(0, 10)), header);
        check('phone: one title on screen', await page.locator('.editor-title:visible').count() === 1);
      }
      await shot('child');
    });

    await step('back-to-the-sentence', async () => {
      await page.getByRole('button', { name: /^Back to/ }).click();
      const link = page.locator(`${BODY_SELECTOR} a`, { hasText: CHILD_LINE });
      await link.waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      const linkBox = await link.boundingBox();
      const scrollerBox = await page.locator('.editor-content').boundingBox();
      check('back: the link is in view, named after the child',
        linkBox.y >= scrollerBox.y && linkBox.y + linkBox.height <= scrollerBox.y + scrollerBox.height + SUBPIXEL_TOLERANCE, JSON.stringify([linkBox, scrollerBox]));
      await shot('back-in-the-parent');
      await page.keyboard.type(SENTENCE_END);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const parent = await noteWithText(SENTENCE_START);
      check('back: typing finishes the sentence after the link', new RegExp(`\\[${CHILD_LINE}\\]\\([^)]*\\)${SENTENCE_END}`).test(parent.body), parent.body.slice(-160));
    });

    await step('failed-save-starts-nothing', async () => {
      const countBefore = await liveNoteCount();
      await page.evaluate(([fault, times]) => {
        for (let index = 0; index < times; index += 1) window.__E2E_MOCK_STATE.failNextWrite(fault);
      }, [NOTE_WRITE_FAULTS.update, FAILED_SAVE_ATTEMPTS]);
      await page.keyboard.type(UNSAVED_WORDS);
      await chooseInsert('New linked note');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('failed save: no note was made', await liveNoteCount() === countBefore);
      check('failed save: the words are still here', (await body.innerText()).includes(UNSAVED_WORDS.trim()));
      await shot('failed-save');
    });

    await step('extract-from-insert', async () => {
      await page.getByText(UNSAVED_WORDS.trim()).first().click();
      await page.evaluate((words) => {
        const textNode = [...document.querySelectorAll('[contenteditable="true"] span')].map((span) => span.firstChild).find((node) => node?.textContent.includes(words));
        const start = textNode.textContent.indexOf(words);
        document.getSelection().setBaseAndExtent(textNode, start, textNode, start + words.length);
      }, UNSAVED_WORDS.trim());
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await chooseInsert('Extract selection');
      const dialog = page.getByRole('dialog', { name: 'Extract to linked note' });
      await dialog.waitFor({ state: 'visible' });
      check('extract: both notes are previewed', await dialog.locator('.editor-split-preview > div').count() === 2);
      await shot('extract-preview');
      await dialog.getByRole('button', { name: 'Cancel' }).click();
    });

    if (!isPhone) return;
    await step('phone-heading-picker', async () => {
      await context.goBack();
      await context.navigate('Search');
      await context.runSearch(JOURNAL_NOTE_TITLE);
      await context.openListRow(JOURNAL_NOTE_TITLE);
      await context.expectViewRendered('Journal', page.locator('.editor-read-body'));
      await page.getByRole('button', { name: 'More editor actions' }).click();
      await page.getByRole('menuitem', { name: 'Headings…' }).click();
      const picker = page.getByRole('dialog', { name: 'Headings' });
      await picker.waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      await shot('headings');
      await picker.getByRole('button', { name: `Jump to ${JOURNAL_SECTION}` }).click();
      await picker.waitFor({ state: 'detached' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      const headingBox = await page.locator('.editor-read-body :is(h1,h2,h3)', { hasText: JOURNAL_SECTION }).first().boundingBox();
      check('headings: jumps to the section', headingBox.y > 0 && headingBox.y < page.viewportSize().height * LANDED_HEADING_MAX_TOP_FRACTION, JSON.stringify(headingBox));
      await page.getByRole('button', { name: 'More editor actions' }).click();
      await page.getByRole('menuitem', { name: 'Headings…' }).click();
      await picker.getByRole('button', { name: `Split before ${JOURNAL_SECTION}` }).click();
      await page.getByRole('dialog', { name: 'Split note' }).waitFor({ state: 'visible' });
      await shot('split-at-heading');
    });
  },
};
