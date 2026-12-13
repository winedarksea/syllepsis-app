// Split and extract on the reviewer's 20-trial journal: split before a picked heading with both
// halves previewed; select repeated text in Read mode and be asked which occurrence; extract a
// unique paragraph to a linked note and see the link where the text was.

import {
  JOURNAL_NOTE_TITLE, MOUNTING_ANGLE_PHRASE,
} from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SPLIT_BEFORE_HEADING = 'Trial 14';
// Appears once per trial, so Edit/Read selections of it are ambiguous.
const REPEATED_PHRASE = '40 stimuli per block.';
// Trial 3's date line: no other paragraph shares it.
const UNIQUE_PARAGRAPH_START = '2026-11-05';

/** Selects the rendered text of the first read-mode element containing `text` (or just `text`). */
async function selectRenderedText(page, text, { wholeParagraph }) {
  await page.evaluate(({ text: wanted, wholeParagraph: selectParagraph }) => {
    const paragraph = [...document.querySelectorAll('.editor-read-body p')].find((element) => element.textContent.includes(wanted));
    if (!paragraph) throw new Error(`no rendered paragraph contains ${wanted}`);
    const range = document.createRange();
    if (selectParagraph) {
      range.selectNodeContents(paragraph);
    } else {
      const textNode = [...paragraph.childNodes].find((node) => node.nodeType === Node.TEXT_NODE && node.textContent.includes(wanted));
      const start = textNode.textContent.indexOf(wanted);
      range.setStart(textNode, start);
      range.setEnd(textNode, start + wanted.length);
    }
    const selection = document.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
  }, { text, wholeParagraph });
  // selectionchange is dispatched asynchronously.
  await page.waitForTimeout(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
}

export default {
  name: 'split-extract',
  description: 'Split before a heading, ambiguous selection asks, extract to a linked note',
  async run(context) {
    const { page, shot, step, check, settle } = context;
    await context.openBookFromPicker('Sound localization');

    await step('open-journal', async () => {
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await context.openListRow(JOURNAL_NOTE_TITLE);
      await context.expectViewRendered('Journal', page.locator('.editor-read-body'));
    });

    await step('split-before-heading', async () => {
      await context.runEditorAction(/^Split$/);
      const dialog = page.getByRole('dialog', { name: 'Split note' });
      await dialog.waitFor({ state: 'visible' });
      const headingChoice = dialog.getByRole('radio', { name: `Before “${SPLIT_BEFORE_HEADING}”` });
      await headingChoice.check();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      await shot('split-dialog');
      const secondPreview = await dialog.locator('.editor-split-preview pre').nth(1).innerText();
      check('split: preview starts the second note at the heading', secondPreview.startsWith(`## ${SPLIT_BEFORE_HEADING}`), secondPreview.slice(0, 60));
      check('split: no character offset field', await dialog.getByLabel('Character offset').count() === 0);
      await dialog.getByRole('button', { name: 'Split note' }).click();
      await dialog.waitFor({ state: 'detached' });
      await settle();
      const { createdNoteIds } = await context.mockState();
      check('split: one new note created', createdNoteIds.length === 1, JSON.stringify(createdNoteIds));
      const lastHeading = await page.locator('.editor-read-body h2').last().innerText();
      check('split: the original ends before the heading', lastHeading === 'Trial 13', lastHeading);
      await shot('after-split');
    });

    await step('ambiguous-selection-asks', async () => {
      await selectRenderedText(page, REPEATED_PHRASE, { wholeParagraph: false });
      await context.runEditorAction(/^Extract selection$/);
      const dialog = page.getByRole('dialog', { name: 'Extract to linked note' });
      await dialog.waitFor({ state: 'visible' });
      await shot('extract-ambiguous');
      check('extract: asks which occurrence', await dialog.getByText(/appears \d+ times/).count() === 1);
      check('extract: nothing chosen, Extract disabled', await dialog.getByRole('button', { name: 'Extract' }).isDisabled());
      await dialog.getByRole('button', { name: 'Cancel' }).click();
      await dialog.waitFor({ state: 'detached' });
    });

    await step('extract-unique-paragraph', async () => {
      await selectRenderedText(page, UNIQUE_PARAGRAPH_START, { wholeParagraph: true });
      await context.runEditorAction(/^Extract selection$/);
      const dialog = page.getByRole('dialog', { name: 'Extract to linked note' });
      await dialog.waitFor({ state: 'visible' });
      const title = await dialog.getByLabel('New note title').inputValue();
      check('extract: title suggested from the text', title.startsWith(UNIQUE_PARAGRAPH_START), title);
      await shot('extract-dialog');
      await dialog.getByRole('button', { name: 'Extract' }).click();
      await dialog.waitFor({ state: 'detached' });
      await settle();
      const { createdNoteIds } = await context.mockState();
      check('extract: a second new note created', createdNoteIds.length === 2, JSON.stringify(createdNoteIds));
      const linkCount = await page.locator('.editor-read-body a', { hasText: UNIQUE_PARAGRAPH_START }).count();
      check('extract: a link stands where the text was', linkCount === 1, `${linkCount} links`);
      await shot('after-extract');
    });
  },
};
