// The Note Import form: the text comes first in the widest field the screen allows, whose writing
// it is and where it goes are separate choices, Preview stays in reach, and a very long paste can
// keep a recovery copy that outlives a restart.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const GUTTER_PX = 16;
const LONG_PASTE = Array.from({ length: 900 }, (_, index) => `Trial remark ${index + 1}: the listener turned toward the speaker.`).join('\n\n');
const SHORT_PASTE = '# Head movement\n\nTurning the head resolved most front-back confusions.\n\nA chin rest brings them back.';

export default {
  name: 'note-import-form',
  description: 'Import form layout, attribution, placement and recovery copy; preview scrolls into view on phones',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    const button = (name) => page.getByRole('button', { name, exact: true });
    const textBox = page.getByPlaceholder(/Paste plain text/);
    const previewButton = button('Preview import');
    const inView = async (locator) => {
      const box = await locator.boundingBox();
      return box !== null && box.y >= 0 && box.y + box.height <= page.viewportSize().height;
    };
    await context.openBookFromPicker('Sound localization');

    await step('form', async () => {
      await context.navigate('Note Import');
      await textBox.waitFor({ state: 'visible' });
      if (isPhone) {
        const header = await page.locator('.page-header').boundingBox();
        check('phone: header is flush', header.x === 0 && header.width === page.viewportSize().width, JSON.stringify(header));
        const box = await textBox.boundingBox();
        check('phone: the text field spans the page less one gutter a side', box.width === page.viewportSize().width - 2 * GUTTER_PX, `${box.width}`);
      }
      check('preview: in reach without scrolling', await inView(previewButton));
      check('files: chosen in one place', await page.getByRole('button', { name: /Choose file/ }).count() === 1);
      await shot('form');
      await button('External source').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('combobox', { name: 'Placement' }).selectOption('category');
      const keep = page.getByRole('switch', { name: 'Keep all as reference' });
      check('reference: off, and unavailable with a placement', await keep.isDisabled() && await keep.getAttribute('aria-checked') === 'false');
      await keep.scrollIntoViewIfNeeded();
      await shot('external-source');
      await button('Split settings').click();
      await page.getByRole('switch', { name: 'Detect tables' }).scrollIntoViewIfNeeded();
      await shot('split-settings');
      check('form: fits across', await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
      await button('Split settings').click();
      await button('My writing').click();
      await page.getByRole('combobox', { name: 'Placement' }).selectOption('unsorted');
    });

    await step('recovery-copy', async () => {
      await textBox.fill(LONG_PASTE);
      await button('Keep a recovery copy').click();
      await page.getByText(/A recovery copy is on this device/).waitFor({ state: 'visible' });
      await page.getByText(/A recovery copy is on this device/).scrollIntoViewIfNeeded();
      await shot('recovery-copy');
      await textBox.fill('');
      await button('Restore text').click();
      check('recovery: the whole text comes back', (await textBox.inputValue()) === LONG_PASTE);
      await button('Delete copy').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('recovery: deleted when asked', await page.evaluate(() => window.__E2E_MOCK_STATE.importRecoveryCopy) === null);
    });

    await step('preview', async () => {
      await textBox.fill(SHORT_PASTE);
      await previewButton.click();
      await button('Import 2 notes').waitFor({ state: 'visible' });
      await settle();
      check('preview: shown without scrolling for it', await inView(page.getByRole('heading', { name: 'Preview', exact: true })));
      check('import: in reach', await inView(button('Import 2 notes')));
      await shot('preview');
    });
  },
};
