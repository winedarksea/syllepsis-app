// Compact editor while typing (E5): on a phone, focusing the body with the soft keyboard up hides
// the Related strip and folds the property strip to one line (status and place in book). Hiding
// the keyboard brings both back. On desktop the same keyboard signal changes nothing.
import { JOURNAL_NOTE_TITLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

const BODY_SELECTOR = '[contenteditable="true"]';
const RELATED_STRIP_SELECTOR = '.rc-root';
const COLLAPSED_STRIP_CLASS = 'note-property-strip--collapsed';
// Roughly the A03s Gboard height at font scale 1.15.
const SIMULATED_KEYBOARD_HEIGHT = 280;
// Sub-pixel rounding between the strip's children.
const LAYOUT_TOLERANCE_PIXELS = 1;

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

export default {
  name: 'compact-editor-typing',
  description: 'Phone keyboard up: Related strip hides and property strip is one line; both return when it closes',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const propertyStrip = page.getByRole('group', { name: 'Note properties' }).filter({ visible: true }).first();
    const classification = () => propertyStrip.getByLabel('Classification');
    const relatedStrip = page.locator(RELATED_STRIP_SELECTOR);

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
