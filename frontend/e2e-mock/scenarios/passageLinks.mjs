// Link the passage the writer chose (frontend review, page 2): open the second "mounting angle"
// passage, go Back, copy its link; from a draft, find the same passage in the lookup, peek at it,
// insert its link and follow it to Trial 17. Then a repeated heading (a labelled note link
// instead), "Search by meaning", and a wide table in a peek.
import {
  JOURNAL_NOTE_TITLE, MOUNTING_ANGLE_PHRASE, TRIALS_MENTIONING_MOUNTING_ANGLE,
} from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const DRAFT_NOTE_TITLE = 'Elevation bias hypothesis';
const REPEATED_HEADING_NOTE_TITLE = 'Response method';
const REPEATED_HEADING_BODY = '## Setup\n\nHold the wand level.\n\n## Setup\n\nRest the wand between trials.';
const REPEATED_HEADING_QUERY = 'hold level';
const TABLE_NOTE_TITLE = 'Pilot session notes';
const TABLE_COLUMN_COUNT = 14;
const TABLE_ROW_COUNT = 24;
const CHOSEN_HEADING = `Trial ${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const CHOSEN_SLUG = `trial-${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const UNMATCHED_QUERY = 'zeppelin';
const IS_APPLE = process.platform === 'darwin';
const LINK_SHORTCUT = IS_APPLE ? 'Meta+k' : 'Control+k';
const INSERT_LINK_CHORD = IS_APPLE ? 'Meta+Enter' : 'Control+Enter';
const SAVE_SHORTCUT = IS_APPLE ? 'Meta+s' : 'Control+s';
const DOCUMENT_END_KEY = IS_APPLE ? 'Meta+ArrowDown' : 'Control+End';
const BODY_SELECTOR = '[contenteditable="true"]';
// The linked heading must end up near the top of the scrolled body, not merely somewhere on screen.
const LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT = 0.4;

function noteIdTitled(page, title) {
  return page.evaluate((wanted) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === wanted)?.id ?? null, title);
}

/** Whether the peek's marked match is in view, and the heading above it; null without a match. */
function placementInPeek(page) {
  return page.evaluate(() => {
    const body = document.querySelector('.note-peek .dialog-body');
    const mark = body?.querySelector('.note-find-hit.active');
    if (!body || !mark) return null;
    const bodyRect = body.getBoundingClientRect();
    const markRect = mark.getBoundingClientRect();
    const headings = [...body.querySelectorAll('h2')].filter((heading) => heading.getBoundingClientRect().top < markRect.top);
    return {
      inView: markRect.top >= bodyRect.top && markRect.bottom <= bodyRect.bottom,
      heading: headings.at(-1)?.textContent ?? null,
    };
  });
}

function scrollsSideways(page, selector) {
  return page.evaluate((wanted) => {
    const element = document.querySelector(wanted);
    return element ? element.scrollWidth > element.clientWidth : null;
  }, selector);
}

export default {
  name: 'passage-links',
  description: 'Copy, look up, peek at and follow a link to the second matching passage; note link for a repeated heading; table peek',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const journalId = await noteIdTitled(page, JOURNAL_NOTE_TITLE);
    const draftId = await noteIdTitled(page, DRAFT_NOTE_TITLE);
    const lookupDialog = page.getByRole('dialog', { name: 'Link to a note' });
    const lookupInput = page.getByRole('combobox', { name: 'Find a note' });
    const openLookup = async () => {
      if (isPhone) {
        await page.getByRole('button', { name: 'Insert', exact: true }).filter({ visible: true }).first().click();
        await page.getByRole('button', { name: /^Link to existing note/ }).filter({ visible: true }).first().click();
      } else {
        await page.keyboard.press(LINK_SHORTCUT);
      }
      await lookupDialog.waitFor({ state: 'visible' });
    };

    await step('search-empty-state', async () => {
      await context.navigate('Search');
      await shot('search-empty-state');
      await page.getByRole('button', { name: 'Local Search API settings' }).click();
      await settle();
      const focused = await context.focusedElementName();
      check('search help: opens the Local Search API section', focused === 'Local Search API', focused);
      await shot('search-api-settings');
    });

    await step('copy-second-passage', async () => {
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await context.searchPassageButton(CHOSEN_HEADING).click();
      await settle();
      await context.goBack();
      const focused = await context.focusedElementName();
      check('search: Back focuses the opened passage', focused === `Open here: ${CHOSEN_HEADING}`, focused);
      await shot('search-passage-copy-controls');
      check('search: no sideways scroll', await scrollsSideways(page, '.sv-body') === false);
      await page.getByRole('button', { name: `Copy link to ${CHOSEN_HEADING}` }).click();
      await page.locator('.toast-message', { hasText: `Copied a link to “${CHOSEN_HEADING}”` }).first().waitFor({ state: 'visible' });
      await page.getByRole('button', { name: `Actions for ${JOURNAL_NOTE_TITLE}` }).click();
      const menuItems = await page.getByRole('menuitem').allInnerTexts();
      check('search: the row menu links the whole note only', menuItems.filter((item) => /link/i.test(item)).length === 1 && menuItems[0].includes('Copy note link'), menuItems.join());
      await page.keyboard.press('Escape');
    });

    await step('lookup-second-passage', async () => {
      await context.runSearch(DRAFT_NOTE_TITLE);
      await context.openListRow(DRAFT_NOTE_TITLE);
      await context.switchNoteMode('Edit');
      await page.locator(BODY_SELECTOR).first().click();
      await page.keyboard.press(DOCUMENT_END_KEY);
      await page.keyboard.type(' See ');
      await openLookup();
      await lookupInput.fill(MOUNTING_ANGLE_PHRASE);
      const chosenOption = page.getByRole('option', { name: new RegExp(`^${CHOSEN_HEADING}`) });
      await chosenOption.waitFor({ state: 'visible' });
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowDown');
      check('lookup: the second passage is selectable', await chosenOption.getAttribute('aria-selected') === 'true');
      await shot('lookup-passages');

      await page.keyboard.press('Enter');
      const insertButton = page.getByRole('button', { name: `Insert link to ${CHOSEN_HEADING}` });
      await page.locator('.note-peek .note-find-hit.active').waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const placement = await placementInPeek(page);
      check('peek: scrolled to the chosen passage', placement?.inView && placement.heading === CHOSEN_HEADING, JSON.stringify(placement));
      check('peek: offers the same link', await insertButton.count() === 1);
      await shot('peek-on-passage');

      await page.getByRole('button', { name: 'Close', exact: true }).click();
      check('peek: closing keeps the query', await lookupInput.inputValue() === MOUNTING_ANGLE_PHRASE);
      check('peek: closing keeps the chosen passage', await chosenOption.getAttribute('aria-selected') === 'true');
      await page.keyboard.press(INSERT_LINK_CHORD);
      await lookupDialog.waitFor({ state: 'detached' });
      await page.keyboard.type(' again.');
      await page.keyboard.press(SAVE_SHORTCUT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const body = await page.evaluate((id) => window.__E2E_MOCK_STATE.noteById(id).body, draftId);
      check('insert: links the section at the caret', body.endsWith(
        `See [${JOURNAL_NOTE_TITLE} › ${CHOSEN_HEADING}](syllepsis://note/${journalId}#${CHOSEN_SLUG}) again.`,
      ), body.slice(-160));
    });

    await step('follow-passage-link', async () => {
      await context.switchNoteMode('Read');
      await page.locator('.editor-read-body a', { hasText: CHOSEN_HEADING }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const headingTop = await page.locator('main h2', { hasText: new RegExp(`^${CHOSEN_HEADING}$`) }).first()
        .evaluate((heading) => heading.getBoundingClientRect().top / window.innerHeight);
      check('follow: lands on the chosen trial', headingTop >= 0 && headingTop < LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT, headingTop);
      await shot('followed-passage-link');
      await context.goBack();
    });

    await step('repeated-heading', async () => {
      await page.evaluate(([title, body]) => {
        window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === title).body = body;
      }, [REPEATED_HEADING_NOTE_TITLE, REPEATED_HEADING_BODY]);
      await context.switchNoteMode('Edit');
      await page.locator(BODY_SELECTOR).first().click();
      await openLookup();
      await lookupInput.fill(REPEATED_HEADING_QUERY);
      await page.getByRole('option', { name: /^Setup/ }).first().waitFor({ state: 'visible' });
      await page.keyboard.press('ArrowDown');
      await lookupDialog.getByText('“Setup” is a heading more than once').waitFor({ state: 'visible' });
      check('repeated heading: offers a labelled note link', await lookupDialog.getByRole('button', { name: 'Insert note link' }).count() === 1);
      await shot('lookup-repeated-heading');
    });

    await step('search-by-meaning', async () => {
      await lookupInput.fill(UNMATCHED_QUERY);
      const searchByMeaning = lookupDialog.getByRole('button', { name: 'Search by meaning' });
      await lookupDialog.getByText(`No notes match “${UNMATCHED_QUERY}”.`).waitFor({ state: 'visible' });
      await shot('lookup-no-word-match');
      await searchByMeaning.click();
      await lookupDialog.getByText('by words or meaning').waitFor({ state: 'visible' });
      check('meaning: focus stays in the query', await lookupInput.evaluate((input) => document.activeElement === input));
    });

    await step('table-peek', async () => {
      const tableNoteId = await noteIdTitled(page, TABLE_NOTE_TITLE);
      await page.evaluate(async ([id, columnCount, rowCount]) => {
        Object.assign(window.__E2E_MOCK_STATE.noteById(id), { type: 'table', body: '' });
        const rows = Array.from({ length: rowCount + 1 }, (_, row) => Array.from(
          { length: columnCount }, (_unused, column) => (row === 0 ? `Measure ${column + 1}` : `R${row} value ${column + 1}`),
        ));
        await window.__TAURI_INTERNALS__.invoke('save_table_data', { noteId: id, rows, expectedCsvRevision: 'absent' });
      }, [tableNoteId, TABLE_COLUMN_COUNT, TABLE_ROW_COUNT]);
      await lookupInput.fill(TABLE_NOTE_TITLE);
      await page.getByRole('option', { name: new RegExp(`^${TABLE_NOTE_TITLE}`) }).first().click();
      await page.locator('.table-note-preview table').waitFor({ state: 'visible' });
      check('table peek: says how much is shown', await page.getByText(`Showing 5 of ${TABLE_ROW_COUNT} rows and 8 of ${TABLE_COLUMN_COUNT} columns`).count() === 1);
      check('table peek: a wide table stays inside the dialog', await scrollsSideways(page, '.note-peek .dialog-body') === false);
      await shot('table-peek');
    });
  },
};
