// Review page 5: after an import, compare two selected notes and come back to the same selection
// and scroll; compare a repeat with its match and flag their conflict; leave, reload, and resume
// the question from Duplicate Review with both notes untouched; resolve and reopen it. Then a very
// large paste opens as groups and takes a category for a few ticked notes.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const BOOK_NAME = 'Sound localization';
const ONCE_TEXT = 'Level the speaker arc once, before the first session.';
const ONCE_AGAIN_TEXT = `${ONCE_TEXT} Brackets rarely move.`;
const EVERY_SESSION_TEXT = 'Check the speaker arc before every session. Brackets can slip overnight.';
// Filler keeps the two chosen notes below the fold, so the scroll position has something to lose.
const FILLER_COUNT = 24;
// A letter each: notes that differ only in a number would be possible repeats of one another.
const FILLER_TEXTS = Array.from({ length: FILLER_COUNT }, (_, index) => `Cable note ${index + 1}: coil and label run ${String.fromCharCode(65 + index)}.`);
const SOURCE_TEXT = ['# Cables', ...FILLER_TEXTS, '# Speaker setup', ONCE_TEXT, EVERY_SESSION_TEXT, ONCE_AGAIN_TEXT].join('\n\n');
const IMPORTED_NOTE_COUNT = FILLER_COUNT + 3;
const CONFLICT_QUESTION = 'Did the mounting hardware change between these sessions?';

const LARGE_PASTE_SECTIONS = 120;
const LARGE_PASTE_NOTES_PER_SECTION = 4;
const LARGE_PASTE = Array.from({ length: LARGE_PASTE_SECTIONS }, (_, section) => [
  `# Session ${section + 1}`,
  ...Array.from({ length: LARGE_PASTE_NOTES_PER_SECTION }, (_, note) => `Session ${section + 1} remark ${note + 1}.`),
].join('\n\n')).join('\n\n');
const ADDED_CATEGORY = 'bench-log';
const SCROLL_TOLERANCE_PIXELS = 2;

const horizontalOverflow = (page) => page.evaluate(() => (
  document.scrollingElement.scrollWidth > document.scrollingElement.clientWidth
));

export default {
  name: 'import-decisions',
  description: 'Compare imported notes, flag a conflict, resume it after a reload, resolve and reopen; group a very large paste',
  async run(context) {
    const { page, shot, step, check, settle } = context;
    const progressLine = () => page.getByRole('status', { name: 'Import review progress' });
    const compareDialog = () => page.getByRole('dialog', { name: 'Compare notes' });
    const listScrollTop = () => page.locator('.uq-list').evaluate((list) => list.scrollTop);
    const importText = async (text) => {
      await context.navigate('Note Import');
      await page.getByPlaceholder(/Paste plain text/).first().fill(text);
      await page.getByRole('button', { name: /Preview import/ }).first().click();
    };
    const openQuestionsTab = async () => {
      await context.navigate('Duplicate Review');
      await page.getByRole('button', { name: /^Questions/ }).click();
      await page.getByRole('list', { name: 'Unresolved questions' }).waitFor({ state: 'visible' });
    };
    await context.openBookFromPicker(BOOK_NAME);

    await step('import', async () => {
      await importText(SOURCE_TEXT);
      await page.getByRole('button', { name: `Import ${IMPORTED_NOTE_COUNT} notes` }).click();
      await page.getByRole('button', { name: 'Review imported notes' }).click();
      await progressLine().waitFor({ state: 'visible' });
      check('progress: says sorted', (await progressLine().innerText()).includes(`0 of ${IMPORTED_NOTE_COUNT} sorted`));
    });

    await step('compare-two-selected', async () => {
      await page.getByRole('button', { name: 'Select', exact: true }).click();
      // Clicking scrolls each row into view, so the list is away from its top.
      await page.locator('.list-row').filter({ hasText: 'Cable note 20' }).first().locator('.list-row__body').click();
      await page.locator('.list-row').filter({ hasText: EVERY_SESSION_TEXT }).first().locator('.list-row__body').click();
      const scrollBefore = await listScrollTop();
      const inlineCompare = page.getByRole('button', { name: 'Compare…', exact: true });
      if (await inlineCompare.count()) await inlineCompare.click();
      else {
        await page.getByRole('button', { name: 'Actions for the selected notes' }).click();
        await page.getByRole('menuitem', { name: 'Compare two notes…' }).click();
      }
      await compareDialog().getByRole('region', { name: /Check the speaker arc/ }).waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      await shot('compare-selected');
      check('compare: no sideways scroll', !(await horizontalOverflow(page)));
      await compareDialog().getByRole('button', { name: 'Close' }).click();
      await compareDialog().waitFor({ state: 'detached' });
      check('close: the two notes are still selected', await page.getByText('2 selected').count() === 1);
      const scrollAfter = await listScrollTop();
      check('close: the list has not moved', scrollBefore > 0 && Math.abs(scrollAfter - scrollBefore) <= SCROLL_TOLERANCE_PIXELS, `${scrollBefore} → ${scrollAfter}`);
      await shot('back-to-selection');
      await page.getByRole('button', { name: 'Done' }).click();
    });

    await step('repeat-row-with-everything', async () => {
      // A pair's row: its source badge beside the one action that matters.
      await page.evaluate((text) => {
        const state = window.__E2E_MOCK_STATE;
        const repeats = state.liveNotes().filter((note) => note.body.startsWith(text));
        repeats.forEach((note) => state.storeNote({
          ...note,
          metadata: { ...note.metadata, origin: { ...note.metadata.origin, source: { kind: 'pdf', title: 'Speaker arc calibration and response methods', page_start: 12, page_end: 12 } } },
        }));
      }, ONCE_TEXT);
      await context.navigate('Search');
      await context.navigate('Notebox');
      await page.locator('.uq-list').evaluate((list) => { list.scrollTop = 0; });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const actionBoxes = await page.locator('.notebox-row').filter({ has: page.locator('.notebox-row__compare') })
        .locator('.notebox-row__actions > button').evaluateAll((buttons) => buttons.map((button) => button.getBoundingClientRect().toJSON()));
      check('repeat row: Compare pair is its only action', actionBoxes.length === 1, JSON.stringify(actionBoxes));
      check('repeat row: no sideways scroll', !(await horizontalOverflow(page)));
      await shot('repeat-row-with-everything');
    });

    await step('flag-repeat-and-match', async () => {
      await page.locator('.uq-list').evaluate((list) => { list.scrollTop = 0; });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('this-import-repeat-row');
      await page.getByRole('button', { name: /^Compare pair: / }).first().click();
      await compareDialog().locator('mark.dr-match').first().waitFor({ state: 'visible' });
      check('match: the shared wording is marked in both notes', await compareDialog().locator('mark.dr-match').count() === 2);
      const question = compareDialog().getByRole('textbox', { name: 'Question for review' });
      await question.fill(CONFLICT_QUESTION);
      await shot('compare-repeat-with-question');

      await compareDialog().getByRole('button', { name: 'Preview merge…' }).click();
      const mergePreview = page.getByRole('dialog', { name: 'Review merge' });
      await mergePreview.getByRole('textbox', { name: 'Merged body' }).waitFor({ state: 'visible' });
      await mergePreview.getByRole('button', { name: 'Cancel' }).click();
      check('merge preview: cancelling keeps the typed question', await question.inputValue() === CONFLICT_QUESTION);

      await compareDialog().getByRole('button', { name: 'Flag for review' }).click();
      await compareDialog().waitFor({ state: 'detached' });
      await page.getByRole('button', { name: '1 unresolved question' }).waitFor({ state: 'visible' });
      const text = await progressLine().innerText();
      check('flagged: nothing counts as sorted', text.includes(`0 of ${IMPORTED_NOTE_COUNT} sorted`), text);
      await shot('flagged-in-this-import');
    });

    await step('resume-from-this-import', async () => {
      await page.getByRole('button', { name: '1 unresolved question' }).click();
      await page.getByText(CONFLICT_QUESTION).first().waitFor({ state: 'visible' });
      await context.expectViewRendered('Questions', context.pageHeaderTitled('Duplicate Review'));
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
      await shot('questions');
      check('questions: no sideways scroll', !(await horizontalOverflow(page)));
      const links = page.getByRole('list', { name: 'Notes in question' }).getByRole('button');
      check('questions: links to both notes', await links.count() === 2);
      await links.first().click();
      await page.locator('.editor-read-body').getByText(ONCE_TEXT).first().waitFor({ state: 'visible' });
      await context.goBack();
      check('back: returns to the questions', await page.getByText(CONFLICT_QUESTION).count() > 0);
    });

    await step('reload-and-resume', async () => {
      // The mock backend lives in the page, so what it stored is carried over the reload by hand;
      // the app itself must come back with nothing but what the backend answers.
      const stored = await page.evaluate(() => {
        const state = window.__E2E_MOCK_STATE;
        const noteIds = state.openQuestions.flatMap((question) => [question.first.note_id, question.second.note_id]);
        return JSON.stringify({ openQuestions: state.openQuestions, notes: noteIds.map((id) => state.noteById(id)) });
      });
      const bodies = JSON.parse(stored).notes.map((note) => note.body).sort();
      check('originals: both notes are as imported', JSON.stringify(bodies) === JSON.stringify([ONCE_TEXT, ONCE_AGAIN_TEXT].sort()), JSON.stringify(bodies));
      check('originals: neither joined the book', JSON.parse(stored).notes.every((note) => !note.sorted));
      await page.reload();
      await context.openBookFromPicker(BOOK_NAME);
      // The app may land where it was; leave, so Duplicate Review opens after the data is back.
      await context.navigate('Book View');
      await page.evaluate((json) => {
        const { openQuestions, notes } = JSON.parse(json);
        notes.forEach((note) => window.__E2E_MOCK_STATE.storeNote(note));
        window.__E2E_MOCK_STATE.openQuestions = openQuestions;
      }, stored);
      await openQuestionsTab();
      check('reload: the question is still there', await page.getByText(CONFLICT_QUESTION).count() === 1);
      await page.getByRole('button', { name: 'Compare', exact: true }).click();
      await compareDialog().locator('.dr-side').nth(1).waitFor({ state: 'visible' });
      check('resume: the comparison names the question already asked', await compareDialog().getByText(CONFLICT_QUESTION).count() === 1);
      await compareDialog().getByRole('button', { name: 'Close' }).click();
    });

    await step('resolve-and-reopen', async () => {
      await page.getByRole('button', { name: 'Resolve' }).click();
      await page.getByText('Resolved (1)').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('question-resolved');
      await page.getByRole('button', { name: 'Reopen' }).click();
      await page.getByRole('list', { name: 'Unresolved questions' }).getByText(CONFLICT_QUESTION).waitFor({ state: 'visible' });
    });

    await step('merge-a-repeat-by-keyboard', async () => {
      await importText(['# Cables', ONCE_TEXT, 'Coil the spare leads.'].join('\n\n'));
      await page.getByRole('button', { name: 'Import 2 notes' }).click();
      await page.getByRole('button', { name: 'Review imported notes' }).click();
      // The mock backend previews merges but does not commit them.
      await page.evaluate(() => {
        const invoke = window.__TAURI_INTERNALS__.invoke;
        window.__TAURI_INTERNALS__.invoke = async (command, args, options) => {
          if (command !== 'commit_merge') return invoke(command, args, options);
          const state = window.__E2E_MOCK_STATE;
          const repeatId = document.querySelector('.notebox-row:has(.notebox-row__compare)').dataset.noteboxNoteId;
          state.trashNote(repeatId);
          return { target: state.liveNotes()[0], trashed_source_note_ids: [repeatId], follow_through_warnings: [] };
        };
      });
      // The earlier import left two notes holding this wording, so this batch's rows are the new note
      // and the earlier one it was also found in.
      const repeatIds = () => page.locator('.notebox-row:has(.notebox-row__compare)').evaluateAll((rows) => rows.map((row) => row.dataset.noteboxNoteId));
      const [mergedId, nextId, ...others] = await repeatIds();
      check('merge: two repeats to start with', Boolean(nextId) && others.length === 0, `${mergedId} ${nextId} ${others}`);
      await page.locator('.notebox-row__compare').first().focus();
      await page.keyboard.press('Enter');
      await compareDialog().locator('.dr-side').nth(1).waitFor({ state: 'visible' });
      await compareDialog().getByRole('button', { name: 'Preview merge…' }).focus();
      await page.keyboard.press('Enter');
      const mergePreview = page.getByRole('dialog', { name: 'Review merge' });
      await mergePreview.getByRole('textbox', { name: 'Merged body' }).waitFor({ state: 'visible' });
      await mergePreview.getByRole('button', { name: 'Commit merge' }).focus();
      await page.keyboard.press('Enter');
      await mergePreview.waitFor({ state: 'detached' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('merge: the repeat leaves the list', await page.locator(`[data-notebox-note-id="${mergedId}"]`).count() === 0);
      const focused = await page.evaluate(() => ({
        isCompare: document.activeElement.matches('.notebox-row__compare'), noteId: document.activeElement.closest('.notebox-row')?.dataset.noteboxNoteId,
      }));
      check('merge: focus goes to the next repeat\'s Compare', focused.isCompare && focused.noteId === nextId, JSON.stringify(focused));
    });

    await step('group-a-large-paste', async () => {
      await importText(LARGE_PASTE);
      const groups = page.getByRole('list', { name: 'Groups in this preview' });
      await groups.waitFor({ state: 'visible' });
      check('groups: one per section, no cards yet', await groups.locator('.ti-group').count() === LARGE_PASTE_SECTIONS
        && await page.locator('.ti-preview-item').count() === 0);
      await groups.scrollIntoViewIfNeeded();
      await shot('large-paste-groups');
      await groups.getByRole('button', { name: /#session-2 / }).first().click();
      check('groups: only the open group shows cards', await page.locator('.ti-preview-item').count() === LARGE_PASTE_NOTES_PER_SECTION);
      await page.getByRole('checkbox', { name: 'Select note 5' }).check();
      await page.getByRole('checkbox', { name: 'Select note 7' }).check();
      await page.getByRole('button', { name: 'Add category to selected…' }).click();
      const picker = page.getByRole('dialog', { name: 'Add category · 2 notes' });
      await picker.getByRole('combobox').fill(ADDED_CATEGORY);
      await picker.getByRole('button', { name: 'Add category' }).click();
      check('groups: only the ticked notes get the category', await page.locator('.ti-preview-item').filter({ hasText: `#${ADDED_CATEGORY}` }).count() === 2);
      await groups.locator('.ti-group').nth(1).scrollIntoViewIfNeeded();
      await shot('large-paste-open-group');
      // The preview clips sideways, so a button past its edge would be out of reach, not scrolled to.
      check('groups: every button of a card is inside its card', await page.locator('.ti-preview-item').first().evaluate((card) => {
        const groupRight = card.closest('.ti-group').getBoundingClientRect().right;
        return [card, ...card.querySelectorAll('button')].every((part) => part.getBoundingClientRect().right <= groupRight);
      }));
      check('groups: no sideways scroll', !(await horizontalOverflow(page)));
    });
  },
};
