// The external reviewer's sample book: find "mounting angle" in a 20-trial journal, open it in
// Read, come back to Search; open the second passage and land on it ("2 of 2"), Back to Search
// with focus on that passage; then the task board. Later waves extend this scenario with peek
// and the Tasks view.
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, MOUNTING_ANGLE_PHRASE, TRIALS_MENTIONING_MOUNTING_ANGLE,
} from '../fixtures/books/soundLocalizationBook.js';

const SECOND_PASSAGE_HEADING = `Trial ${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const SECOND_PASSAGE_FIND_COUNT = `${TRIALS_MENTIONING_MOUNTING_ANGLE.length} of ${TRIALS_MENTIONING_MOUNTING_ANGLE.length}`;

export default {
  name: 'sound-journal',
  description: 'Reviewer sample book: passage search in a 20-trial journal, Back to Search, task board',
  async run(context) {
    const { page, shot, step, check, navigate, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');

    await step('notebox', async () => {
      await shot('notebox');
      check('notebox: lists the sample book', await page.locator('.list-row').filter({ hasText: 'Calibrate SPL meter' }).count() > 0);
    });

    await step('search-mounting-angle', async () => {
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await shot('search-mounting-angle');
      const rows = page.locator('.list-row');
      check('search: one note matches', await rows.count() === 1, `${await rows.count()} rows`);
      check('search: the hit is the journal', (await rows.first().innerText()).includes(JOURNAL_NOTE_TITLE));
      const rowText = await rows.first().innerText();
      check('search: snippet shows the phrase', rowText.toLowerCase().includes(MOUNTING_ANGLE_PHRASE), rowText);
      check('search: row counts its passages', rowText.includes(`${TRIALS_MENTIONING_MOUNTING_ANGLE.length} passages`), rowText);
      check('search: no relevance percentage on rows', !/\d%/.test(rowText), rowText);
    });

    await step('open-journal', async () => {
      // The row's body (title) opens at the top; its passages are separate buttons below it.
      await page.locator('.list-row .list-row__body').first().click();
      await settle();
      await shot('journal-read');
      const trialHeadings = await page.locator('main h2').filter({ hasText: /^Trial \d+$/ }).count();
      check('journal: every trial renders as a heading', trialHeadings === JOURNAL_TRIAL_COUNT, `${trialHeadings} headings`);
      await context.goBack();
      check('search: query restored after Back', await context.searchInput().inputValue() === MOUNTING_ANGLE_PHRASE);
    });

    await step('open-second-passage', async () => {
      await context.searchPassageButton(SECOND_PASSAGE_HEADING).click();
      await settle();
      await shot('passage-landing');
      const findCount = await context.editorFindCountText();
      check('passage: Find shows the second of two matches', findCount === SECOND_PASSAGE_FIND_COUNT, findCount);
      const placement = await context.activeFindMatchPlacement();
      check('passage: active match is under its heading', placement?.heading === SECOND_PASSAGE_HEADING, JSON.stringify(placement));
      check('passage: active match is on screen', placement?.onScreen === true, JSON.stringify(placement));
      await context.goBack();
      await shot('search-after-passage');
      check('search: query restored after Back from a passage', await context.searchInput().inputValue() === MOUNTING_ANGLE_PHRASE);
      const focusedName = await context.focusedElementName();
      check('search: focus back on the opened passage', focusedName === `Open here: ${SECOND_PASSAGE_HEADING}`, focusedName);
    });

    await step('task-board', async () => {
      await navigate('Graph');
      await context.selectGraphMode('kanban', 'Kanban');
      await shot('kanban');
      await context.selectKanbanSection('In-Progress');
      const inProgressColumn = page.locator('.kb-column').filter({ has: page.locator('h3', { hasText: 'In-Progress' }) });
      check('board: active to-do is In-Progress', await inProgressColumn.getByText('Calibrate SPL meter').count() > 0);
      if (isPhone) await shot('kanban-in-progress');
    });
  },
};
