// Compact editor while typing (E5): on a phone, focusing the body with the soft keyboard up hides
// the Related strip and folds the property strip to one line (status and place in book). Hiding
// the keyboard brings both back. On desktop the same keyboard signal changes nothing. A long
// "after <title>" position shortens inside its chip, so the strip never overflows.
import { JOURNAL_NOTE_TITLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

const BODY_SELECTOR = '[contenteditable="true"]';
const RELATED_STRIP_SELECTOR = '.rc-root';
const COLLAPSED_STRIP_CLASS = 'note-property-strip--collapsed';
const POSITION_CHIP_SELECTOR = '.note-property-strip__position';
const POSITION_TEXT_SELECTOR = '.note-property-strip__position-text';
// Roughly the A03s Gboard height at font scale 1.15.
const SIMULATED_KEYBOARD_HEIGHT = 280;
// Sub-pixel rounding between the strip's children.
const LAYOUT_TOLERANCE_PIXELS = 1;
// The fixture note the journal is moved after, and the long title it is renamed to. The long
// title is far wider than a 384 px strip, so the chip has to shorten it.
const PRIOR_NOTE_TITLE = 'Response method';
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

/** Whether every visible control in the strip sits on the first control's line. */
function stripIsOneLine(strip) {
  return strip.evaluate((element, tolerance) => {
    const tops = Array.from(element.children)
      .map((child) => child.getBoundingClientRect())
      .filter((box) => box.height > 0)
      .map((box) => box.top);
    return tops.every((top) => Math.abs(top - tops[0]) <= tolerance);
  }, LAYOUT_TOLERANCE_PIXELS);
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
  description: 'Phone keyboard up: Related strip hides and property strip is one line; a long position title shortens in its chip',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const propertyStrip = page.getByRole('group', { name: 'Note properties' }).filter({ visible: true }).first();
    const classification = () => propertyStrip.getByLabel('Classification');
    const relatedStrip = page.locator(RELATED_STRIP_SELECTOR);
    await placeJournalAfterLongTitle(page);

    await step('open-note', async () => {
      await context.runSearch(JOURNAL_NOTE_TITLE);
      await context.openListRow(JOURNAL_NOTE_TITLE);
      await context.switchNoteMode('Edit');
      await context.expectViewRendered('Editor', page.locator(BODY_SELECTOR));
      await propertyStrip.waitFor({ state: 'visible' });
      // The phone shows the strip under the note; the desktop docks Related in the rail instead.
      if (isPhone) await relatedStrip.waitFor({ state: 'visible' });
      await shot('keyboard-closed');
    });

    await step('long-position-title', async () => {
      // The prior note's title loads after the strip paints, so wait for the long label itself.
      await propertyStrip.getByTestId('note-property-strip-position').filter({ hasText: `after ${LONG_PRIOR_NOTE_TITLE}` }).waitFor({ state: 'visible' });
      const chipFit = await measurePositionChip(propertyStrip, isPhone);
      check('long position title: chip found', chipFit.found);
      check('long position title: chip stays inside the strip', chipFit.chipInsideStrip, JSON.stringify(chipFit));
      check('long position title: strip does not overflow', chipFit.stripDoesNotOverflow, JSON.stringify(chipFit));
      if (isPhone) check('long position title: label ellipsized', chipFit.labelEllipsized, JSON.stringify(chipFit));
    });

    await step('keyboard-open', async () => {
      await page.locator(BODY_SELECTOR).first().click();
      await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('keyboard-open');
      const stripClass = await propertyStrip.getAttribute('class');
      check('keyboard open: body keeps focus',
        await page.evaluate(() => document.activeElement?.getAttribute('contenteditable') === 'true'));
      if (isPhone) {
        check('keyboard open: Related strip hidden', !(await relatedStrip.isVisible()));
        check('keyboard open: property strip collapsed', stripClass.includes(COLLAPSED_STRIP_CLASS), stripClass);
        check('keyboard open: classification steps aside', await classification().count() === 0);
        check('keyboard open: status stays', await propertyStrip.getByRole('button', { name: /^Status:/ }).isVisible());
        check('keyboard open: place in book stays', await propertyStrip.getByTestId('note-property-strip-position').isVisible());
        check('keyboard open: property strip is one line', await stripIsOneLine(propertyStrip));
        const collapsedChipFit = await measurePositionChip(propertyStrip, true);
        check('keyboard open: long title stays inside the strip', collapsedChipFit.chipInsideStrip && collapsedChipFit.stripDoesNotOverflow,
          JSON.stringify(collapsedChipFit));
        check('keyboard open: long title ellipsized in the chip', collapsedChipFit.labelEllipsized, JSON.stringify(collapsedChipFit));
      } else {
        check('desktop: property strip unchanged', !stripClass.includes(COLLAPSED_STRIP_CLASS), stripClass);
        check('desktop: classification stays', await classification().isVisible());
      }
    });

    await step('keyboard-closed-again', async () => {
      await hideSoftKeyboard(page);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('keyboard-closed-again');
      const stripClass = await propertyStrip.getAttribute('class');
      check('keyboard closed: property strip restored', !stripClass.includes(COLLAPSED_STRIP_CLASS), stripClass);
      check('keyboard closed: classification back', await classification().isVisible());
      if (isPhone) check('keyboard closed: Related strip back', await relatedStrip.isVisible());
    });
  },
};
