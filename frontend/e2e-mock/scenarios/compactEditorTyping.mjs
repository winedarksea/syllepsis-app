// Compact editor while typing (E5): on a phone the note's properties live in Details, opened from
// the header's action row, so the writing canvas starts under the two header rows. Focusing the
// body with the soft keyboard up hides the Related strip and keeps the formatting row; hiding the
// keyboard brings Related back. On desktop the same keyboard signal changes nothing. A long
// "after <title>" position shortens inside its chip, so the property fields never overflow.
import { JOURNAL_NOTE_TITLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

const BODY_SELECTOR = '[contenteditable="true"]';
const RELATED_STRIP_SELECTOR = '.rc-root';
const HEADER_ACTION_ROW_SELECTOR = '.editor-header-action-row';
const POSITION_CHIP_SELECTOR = '.note-property-strip__position';
const POSITION_TEXT_SELECTOR = '.note-property-strip__position-text';
// Roughly the A03s Gboard height at font scale 1.15.
const SIMULATED_KEYBOARD_HEIGHT = 280;
// Sub-pixel rounding between the strip's children.
const LAYOUT_TOLERANCE_PIXELS = 1;
// The fixture note the journal is moved after, and the long title it is renamed to. The long
// title is far wider than a 384 px strip, so the chip has to shorten it.
const PRIOR_NOTE_TITLE = 'Response method';
// Wider than three lines of the phone heading, and than one line of the desktop column.
const LONG_NOTE_TITLE = 'Sound localization journal: twenty trials across the treated and untreated rooms, with head movement allowed from Trial 9 onward';
const LONG_PRIOR_NOTE_TITLE = 'Response method for the full sweep of target azimuths and elevations across all twelve speakers';

/** Moves the journal after a long-titled note, as a book placement would, through the mock state. */
async function placeJournalAfterLongTitle(page) {
  await page.evaluate(([priorTitle, longTitle, journalTitle]) => {
    const state = window.__E2E_MOCK_STATE;
    const priorNote = state.liveNotes().find((note) => note.title === priorTitle);
    const journal = state.liveNotes().find((note) => note.title === journalTitle);
    const renamedPriorId = state.renameNoteKeepingUlid(priorNote.id, longTitle);
    state.storeNote({ ...journal, prior: { target: { note: renamedPriorId }, kind: 'new_paragraph' } });
  }, [PRIOR_NOTE_TITLE, LONG_PRIOR_NOTE_TITLE, JOURNAL_NOTE_TITLE]);
}

/**
 * Measures the position chip against its strip: inside the strip's box, the strip not overflowing
 * itself, and (when `mustEllipsize`) the label shortened with an ellipsis rather than clipped.
 */
function measurePositionChip(strip, mustEllipsize) {
  return strip.evaluate((element, options) => {
    const chip = element.querySelector(options.chipSelector);
    const text = element.querySelector(options.textSelector);
    if (!chip || !text) return { found: false };
    const stripBox = element.getBoundingClientRect();
    const chipBox = chip.getBoundingClientRect();
    return {
      found: true,
      chipInsideStrip: chipBox.left >= stripBox.left - options.tolerance && chipBox.right <= stripBox.right + options.tolerance,
      stripDoesNotOverflow: element.scrollWidth <= element.clientWidth + options.tolerance,
      labelEllipsized: text.scrollWidth > text.clientWidth && getComputedStyle(text).textOverflow === 'ellipsis',
      chipWidth: Math.round(chipBox.width),
      stripWidth: Math.round(stripBox.width),
      mustEllipsize: options.mustEllipsize,
    };
  }, { chipSelector: POSITION_CHIP_SELECTOR, textSelector: POSITION_TEXT_SELECTOR, tolerance: LAYOUT_TOLERANCE_PIXELS, mustEllipsize });
}

export default {
  name: 'compact-editor-typing',
  description: 'Phone: long titles wrap in the heading, properties in Details, keyboard up hides Related and keeps the formatting row; a long position title shortens in its chip',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const visibleProperties = page.getByRole('group', { name: 'Note properties' }).filter({ visible: true });
    const relatedStrip = page.locator(RELATED_STRIP_SELECTOR);
    const actionRow = page.locator(HEADER_ACTION_ROW_SELECTOR);
    await placeJournalAfterLongTitle(page);

    await step('open-note', async () => {
      await context.runSearch(JOURNAL_NOTE_TITLE);
      await context.openListRow(JOURNAL_NOTE_TITLE);
      await context.switchNoteMode('Edit');
      await context.expectViewRendered('Editor', page.locator(BODY_SELECTOR));
      if (isPhone) {
        // The phone shows Related under the note; the desktop docks it in the rail instead.
        await relatedStrip.waitFor({ state: 'visible' });
        check('phone: properties wait in Details', await visibleProperties.count() === 0);
        check('phone: formatting on the header action row',
          await actionRow.getByRole('group', { name: 'Formatting' }).isVisible());
      } else {
        await visibleProperties.first().waitFor({ state: 'visible' });
      }
      await shot('keyboard-closed');
    });

    await step('long-title-wraps', async () => {
      // The heading's title wraps a long title onto more lines instead of clipping it; on phones
      // it is the only editable title while editing, and the header repeats it as text.
      const titleField = page.getByRole('textbox', { name: 'Note title' });
      const singleLineHeight = await titleField.evaluate((element) => element.getBoundingClientRect().height);
      await titleField.fill(LONG_NOTE_TITLE);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const titleFit = await titleField.evaluate((element) => ({
        height: element.getBoundingClientRect().height,
        clipsText: element.scrollHeight > element.clientHeight + 1 || element.scrollWidth > element.clientWidth + 1,
      }));
      check('long title: field grows to more lines', titleFit.height > singleLineHeight, JSON.stringify({ singleLineHeight, ...titleFit }));
      check('long title: nothing clipped', !titleFit.clipsText, JSON.stringify(titleFit));
      if (isPhone) {
        check('phone: header title is text, not a field',
          await page.locator('.editor-header').getByRole('textbox', { name: 'Note title' }).count() === 0);
      }
      await shot('long-title');
      await titleField.fill(JOURNAL_NOTE_TITLE);
    });

    await step('long-position-title', async () => {
      const propertyStrip = await context.noteProperties();
      // The prior note's title loads after the fields paint, so wait for the long label itself.
      await propertyStrip.getByTestId('note-property-strip-position').filter({ hasText: `after ${LONG_PRIOR_NOTE_TITLE}` }).waitFor({ state: 'visible' });
      await shot('details-open');
      const chipFit = await measurePositionChip(propertyStrip, isPhone);
      check('long position title: chip found', chipFit.found);
      check('long position title: chip stays inside the fields', chipFit.chipInsideStrip, JSON.stringify(chipFit));
      check('long position title: fields do not overflow', chipFit.stripDoesNotOverflow, JSON.stringify(chipFit));
      if (isPhone) {
        check('long position title: label ellipsized', chipFit.labelEllipsized, JSON.stringify(chipFit));
        await page.locator('.editor-header-details-toggle').click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        check('phone: Details closes from its toggle', await visibleProperties.count() === 0);
      }
    });

    await step('keyboard-open', async () => {
      await page.locator(BODY_SELECTOR).first().click();
      await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('keyboard-open');
      check('keyboard open: body keeps focus',
        await page.evaluate(() => document.activeElement?.getAttribute('contenteditable') === 'true'));
      if (isPhone) {
        check('keyboard open: Related strip hidden', !(await relatedStrip.isVisible()));
        check('keyboard open: formatting row stays', await actionRow.getByRole('group', { name: 'Formatting' }).isVisible());
      } else {
        check('desktop: classification stays', await visibleProperties.first().getByLabel('Classification').isVisible());
      }
    });

    await step('keyboard-closed-again', async () => {
      await hideSoftKeyboard(page);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('keyboard-closed-again');
      if (isPhone) check('keyboard closed: Related strip back', await relatedStrip.isVisible());
      else check('desktop: classification still there', await visibleProperties.first().getByLabel('Classification').isVisible());
    });
  },
};
