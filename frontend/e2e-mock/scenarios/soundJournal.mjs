// The external reviewer's sample book: find "mounting angle" in a 20-trial journal, open it in
// Read, come back to Search; then the task board. Later waves extend this scenario with passage
// landing ("2 of 2"), peek and the Tasks view.
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, MOUNTING_ANGLE_PHRASE,
} from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

// The fixture to-do with a three-item checklist, one item ticked.
const CHECKLIST_TASK_TITLE = 'Write up the elevation bias';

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

    await step('task-property-strip', async () => {
      await context.openListRow(CHECKLIST_TASK_TITLE);
      const strip = page.locator('.note-property-strip:visible');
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
    });

    await step('open-journal', async () => {
      await page.locator('.list-row').first().click();
      await settle();
      await shot('journal-read');
      const trialHeadings = await page.locator('main h2').filter({ hasText: /^Trial \d+$/ }).count();
      check('journal: every trial renders as a heading', trialHeadings === JOURNAL_TRIAL_COUNT, `${trialHeadings} headings`);
      const positionText = await page.locator('.note-property-strip:visible [data-testid="note-property-strip-position"]').innerText();
      check('journal: strip names its place in the book', positionText.startsWith('In book · opens'), positionText);
      await context.goBack();
      check('search: query restored after Back', await context.searchInput().inputValue() === MOUNTING_ANGLE_PHRASE);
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

