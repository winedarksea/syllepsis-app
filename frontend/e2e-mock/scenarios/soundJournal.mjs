// The external reviewer's sample book: find "mounting angle" in a 20-trial journal, open it in
// Read, come back to Search; open the second passage and land on it ("2 of 2"), Back to Search
// with focus on that passage; then the Tasks view: a fresh to-do shows with "Tasks" on, and Back
// from a card returns to its column. Later waves extend this with peek.
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, MOUNTING_ANGLE_PHRASE, TRIALS_MENTIONING_MOUNTING_ANGLE,
} from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const FRESH_TODO_TEXT = 'Buy spare XLR cables';

const SECOND_PASSAGE_HEADING = `Trial ${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const SECOND_PASSAGE_FIND_COUNT = `${TRIALS_MENTIONING_MOUNTING_ANGLE.length} of ${TRIALS_MENTIONING_MOUNTING_ANGLE.length}`;

// The fixture to-do with a three-item checklist, one item ticked.
const CHECKLIST_TASK_TITLE = 'Write up the elevation bias';

export default {
  name: 'sound-journal',
  description: 'Reviewer sample book: passage search in a 20-trial journal, Back to Search, Tasks view',
  async run(context) {
    const { page, shot, step, check, navigate, settle, isPhone, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker('Sound localization');

    await step('notebox', async () => {
      await shot('notebox');
      check('notebox: lists the sample book', await page.locator('.list-row').filter({ hasText: 'Calibrate SPL meter' }).count() > 0);
    });

    await step('task-property-strip', async () => {
      await context.openListRow(CHECKLIST_TASK_TITLE);
      const strip = await context.noteProperties();
      await context.expectViewRendered('property strip', strip);
      check('strip: checklist progress from the body', (await strip.getByRole('img', { name: '1 of 3 checklist items done' }).count()) === 1);
      check('strip: a to-do offers a due date', (await strip.getByLabel('Due').count()) === 1);
      check('strip: a note outside the book offers Place…', (await strip.getByRole('button', { name: 'Place in book…' }).count()) === 1);
      await shot('task-property-strip');

      const savesBefore = (await context.mockState()).saveCount;
      await strip.getByRole('button', { name: 'Status: No status' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('task-property-strip-status-menu');
      await page.getByRole('menuitemradio', { name: 'Active' }).click();
      check('strip: status shows the choice', (await strip.getByRole('button', { name: 'Status: Active' }).count()) === 1);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      check('strip: the status change autosaves with the note', (await context.mockState()).saveCount > savesBefore);
      await context.goBack();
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
      check('search: the row shows its relevance percentage', /\d%/.test(rowText), rowText);
    });

    await step('open-journal', async () => {
      // The row's body (title) opens at the top; its passages are separate buttons below it.
      await page.locator('.list-row .list-row__body').first().click();
      await settle();
      await shot('journal-read');
      const trialHeadings = await page.locator('main h2').filter({ hasText: /^Trial \d+$/ }).count();
      check('journal: every trial renders as a heading', trialHeadings === JOURNAL_TRIAL_COUNT, `${trialHeadings} headings`);
      const positionText = await (await context.noteProperties()).getByTestId('note-property-strip-position').innerText();
      check('journal: strip names its place in the book', positionText.startsWith('In book · opens'), positionText);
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
      const matchInsideMarkedPassage = await page.locator('main mark.note-passage-landing .note-find-hit.active').count();
      check('passage: the whole passage is marked around the match', matchInsideMarkedPassage > 0, `${matchInsideMarkedPassage} marked matches`);
      await context.goBack();
      await shot('search-after-passage');
      check('search: query restored after Back from a passage', await context.searchInput().inputValue() === MOUNTING_ANGLE_PHRASE);
      const focusedName = await context.focusedElementName();
      check('search: focus back on the opened passage', focusedName === `Open here: ${SECOND_PASSAGE_HEADING}`, focusedName);
    });

    await step('tasks-board', async () => {
      await navigate('Tasks');
      await shot('tasks');
      const inProgress = context.taskBoardColumn('In progress');
      check('tasks: active to-do is In progress', await inProgress.getByText('Calibrate SPL meter').count() > 0);
      check('tasks: a card shows its checklist progress', await page.locator('.task-card', { hasText: CHECKLIST_TASK_TITLE }).getByText('1/3').count() > 0);
      check('tasks: statusless plain notes stay out with "Tasks" on', await page.locator('.task-card', { hasText: JOURNAL_NOTE_TITLE }).count() === 0);
    });

    // Plan E2E scenario 4, first half.
    await step('tasks-fresh-todo', async () => {
      await page.getByRole('button', { name: 'New task', exact: true }).first().click();
      await settle();
      await page.keyboard.type(FRESH_TODO_TEXT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      await context.goBack();
      await expectViewRendered('Tasks after Back', pageHeaderTitled('Tasks'));
      const toDo = context.taskBoardColumn('To-Do');
      check('tasks: a fresh to-do appears in To-Do with "Tasks" on', await toDo.getByText(FRESH_TODO_TEXT).count() > 0);
      await shot('tasks-fresh-todo');
    });

    await step('tasks-return-to-column', async () => {
      await context.selectTaskBoardColumn('In progress');
      const inProgress = context.taskBoardColumn('In progress');
      await inProgress.locator('.task-card__open', { hasText: 'Calibrate SPL meter' }).click();
      await settle();
      await expectViewRendered('task note', page.locator('.editor-header'));
      await context.goBack();
      await expectViewRendered('Tasks after opening a card', pageHeaderTitled('Tasks'));
      check('tasks: Back returns to the In progress column', await inProgress.isVisible());
      if (isPhone) {
        const selectedTab = page.locator('.task-board-tabs button[aria-pressed="true"]');
        check('tasks: In progress tab still selected', (await selectedTab.innerText()).includes('In progress'));
      }
      const focusedCardText = await page.evaluate(() => document.activeElement?.closest('[data-task-id]')?.textContent ?? '');
      check('tasks: focus returns to the opened card', focusedCardText.includes('Calibrate SPL meter'), focusedCardText);
      await shot('tasks-back-in-progress');
    });
  },
};

