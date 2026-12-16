// Plan E2E scenario 6, review-progress half: an import lands in Notebox ▸ This import with
// "0 of n sorted", grouped (possible repeats first); sorting a note moves the count; "Resume
// later" leaves, and "Resume review" on Import and on Notebox comes back to the same progress. On
// the way, a later preview's duplicate hint opens a labelled peek without dropping the draft.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const REPEATED_PARAGRAPH = 'Front-back confusions dropped once the listener could turn their head.';
const SOURCE_TEXT = [
  'Loose observation: the room hum masks the 250 Hz tone.',
  '# Head movement',
  REPEATED_PARAGRAPH,
  'Turning the head by 10 degrees was enough to resolve most confusions.',
  REPEATED_PARAGRAPH,
  'Turning the head by 20 degrees was enough to resolve most confusions.',
].join('\n\n');
const IMPORTED_NOTE_COUNT = 5;
// Two pairs, each listed once: the same paragraph twice, and one claim with two numbers.
const LISTED_ROW_COUNT = 3;
// A later paste that repeats a note already saved, so its duplicate hint can be peeked.
const NEXT_SOURCE_TEXT = REPEATED_PARAGRAPH;
const EDITED_NEXT_TITLE = 'Head turns and front-back confusions';

export default {
  name: 'import-review-progress',
  description: 'An import shows "n of m sorted" in Notebox ▸ This import, grouped, and resumes from Import and Notebox',
  async run(context) {
    const { page, shot, step, check, settle } = context;
    const sourceBox = () => page.getByPlaceholder(/Paste plain text/).first();
    const progressLine = () => page.getByRole('status', { name: 'Import review progress' });
    const progressText = async () => (await progressLine().innerText()).replace(/\s+/g, ' ');
    await context.openBookFromPicker('Sound localization');

    await step('import', async () => {
      await context.navigate('Note Import');
      await context.expectViewRendered('Note Import', context.pageHeaderTitled('Note Import'));
      await sourceBox().fill(SOURCE_TEXT);
      await page.getByRole('button', { name: /Preview import/ }).first().click();
      await page.getByText(`${IMPORTED_NOTE_COUNT} notes ready.`, { exact: false }).first().waitFor({ state: 'visible' });
      await page.getByRole('button', { name: `Import ${IMPORTED_NOTE_COUNT} notes` }).click();
      await page.getByText(`Imported ${IMPORTED_NOTE_COUNT} notes.`).first().waitFor({ state: 'visible' });
    });

    await step('review-imported-notes', async () => {
      await page.getByRole('button', { name: 'Review imported notes' }).click();
      await progressLine().waitFor({ state: 'visible' });
      await context.expectViewRendered('Notebox ▸ This import', context.pageHeaderTitled('Notebox'));
      const text = await progressText();
      check('progress: nothing sorted yet', text.includes(`0 of ${IMPORTED_NOTE_COUNT} sorted`), text);
      check('progress: names the uncategorized note and the repeats', text.includes('1 uncategorized') && text.includes('2 possible repeats'), text);
      const headings = await page.locator('.import-review-group-heading').allInnerTexts();
      check('groups: possible repeats first, Uncategorized last', /^Possible repeats/.test(headings[0] ?? '') && /^Uncategorized/.test(headings.at(-1) ?? ''), JSON.stringify(headings));
      check('rows: each repeated pair is listed once', await page.locator('.list-row').count() === LISTED_ROW_COUNT);
      const relations = await page.locator('.possible-repeat__relation').allInnerTexts();
      check('pairs: same text and different values are told apart', relations.includes('Same text in two notes') && relations.includes('Different values · 10 and 20'), JSON.stringify(relations));
      await shot('this-import');
    });

    await step('review-one', async () => {
      await page.locator('.list-row').first().locator('.notebox-row__menu-trigger').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('menuitem', { name: 'Keep as reference' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await page.getByText(`1 of ${IMPORTED_NOTE_COUNT} sorted`).first().waitFor({ state: 'visible' });
      check('review: its other half takes its place, now a repeat of a sorted note', await page.locator('.list-row').count() === LISTED_ROW_COUNT);
      await shot('this-import-one-sorted');
    });

    await step('resume-later', async () => {
      await page.getByRole('button', { name: 'Resume later' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('later: back on Recent, with a way back in', await page.getByRole('button', { name: 'Resume review' }).count() === 1);
      check('later: the progress is kept', await page.getByText(`1 of ${IMPORTED_NOTE_COUNT} sorted`).count() > 0);
    });

    await step('peek-a-repeat-without-leaving', async () => {
      await context.navigate('Note Import');
      await sourceBox().fill(NEXT_SOURCE_TEXT);
      await page.getByRole('button', { name: /Preview import/ }).first().click();
      await page.locator('input.ti-title-input').first().fill(EDITED_NEXT_TITLE);
      const hint = page.locator('.ti-duplicate-hint').first();
      await hint.waitFor({ state: 'visible' });
      check('hint: names where the match lives', (await hint.innerText()).includes('Already in the book'));
      await hint.locator('.ti-link-btn').first().click();
      const peek = page.getByRole('dialog');
      await peek.waitFor({ state: 'visible' });
      check('peek: labelled with where the note lives', (await peek.locator('.note-peek-context').innerText()) === 'Already in the book');
      await shot('import-duplicate-peek');
      await peek.getByRole('button', { name: 'Close' }).click();
      await peek.waitFor({ state: 'hidden' });
      await context.expectViewRendered('Note Import after the peek', context.pageHeaderTitled('Note Import'));
      const titleAfterPeek = await page.locator('input.ti-title-input').first().inputValue();
      check('peek: the edited preview is still there', titleAfterPeek === EDITED_NEXT_TITLE, titleAfterPeek);
    });

    await step('resume-from-import', async () => {
      const resumeCard = page.getByRole('region', { name: 'Import to review' });
      await resumeCard.waitFor({ state: 'visible' });
      check('import page: offers the unfinished import with its progress', (await resumeCard.innerText()).includes(`1 of ${IMPORTED_NOTE_COUNT} sorted`));
      await resumeCard.scrollIntoViewIfNeeded();
      await shot('import-resume-card');
      await resumeCard.getByRole('button', { name: 'Resume review' }).click();
      await progressLine().waitFor({ state: 'visible' });
      const text = await progressText();
      check('resume: lands on the same progress', text.includes(`1 of ${IMPORTED_NOTE_COUNT} sorted`), text);
      check('resume: the rows still to review', await page.locator('.list-row').count() === LISTED_ROW_COUNT);
    });
  },
};
