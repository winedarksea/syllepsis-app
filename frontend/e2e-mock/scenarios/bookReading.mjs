// Review 2026-12-15 page 6: selecting prose in Book View must not open the note. Also opening by
// click, keyboard, link and the margin action, notes in the Contents, and Back to the same place
// deep in a book long enough to be windowed.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const HOUSE_BOOK = 'House Notes';
const CHAPTER = 'Design Principles';
const LONG_NOTE_COUNT = 120;
const LINKING_NOTE_INDEX = 0;
const LINK_TARGET_TITLE = 'Heat-recovery ventilation';
const FAR_NOTE_INDEX = 100;
const EARLIER_NOTE_INDEX = 40;
// Placed in the same paragraph as the note before it, so it starts mid-block.
const SAME_PARAGRAPH_NOTE_INDEX = 70;
const LANDING_TOLERANCE_PX = 3;
const DRAG_STEPS = 8;
const NOTES_ADDED_ABOVE = 6;
// Well inside the window, wherever the passage starts.
const PASSAGE_CLICK_POINT = [500, 400];

/** Adds notes of very different lengths, so estimated and measured block heights disagree. */
function addLongNotes(page) {
  return page.evaluate(({ noteCount, linkingIndex, sameParagraphIndex, linkTargetTitle }) => {
    const book = window.__E2E_MOCK_STATE.book();
    const template = book.notes[0];
    const linkTarget = book.notes.find((note) => note.title === linkTargetTitle);
    const chapters = ['principles', 'envelope', 'garden', 'budget'];
    for (let index = 0; index < noteCount; index++) {
      const note = structuredClone(template);
      note.id = `long-note-${index}`;
      note.title = `Long note ${index}`;
      note.summary = '';
      note.prior = {
        target: { category: chapters[Math.floor((index * chapters.length) / noteCount)] },
        kind: index === sameParagraphIndex ? 'same_paragraph' : 'new_paragraph',
      };
      const link = index === linkingIndex ? `See [the ventilation note](syllepsis://note/${linkTarget.id}) first. ` : '';
      note.body = `Passage ${index} starts here. ${link}${'Filler prose that a reader scrolls past. '.repeat(5 + ((index * 7) % 60))}`;
      book.notes.push(note);
      book.notesById.set(note.id, note);
    }
  }, { noteCount: LONG_NOTE_COUNT, linkingIndex: LINKING_NOTE_INDEX, sameParagraphIndex: SAME_PARAGRAPH_NOTE_INDEX, linkTargetTitle: LINK_TARGET_TITLE });
}

export default {
  name: 'book-reading',
  description: 'Book View: select prose without opening, open a note, notes in Contents, Back position',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle, expectViewRendered, pageHeaderTitled } = context;
    const noteNamed = (title) => page.getByRole('article', { name: title, exact: true });
    const bookIsOpen = async () => await page.locator('.bv-document').count() === 1;
    const selectedText = () => page.evaluate(() => window.getSelection().toString());
    const contents = () => page.getByRole('navigation', { name: 'Table of contents' });
    const openContents = async () => { if (isPhone) await page.getByRole('button', { name: 'Contents' }).click(); };
    // By class: the narrow Contents is out of the accessibility tree while closed.
    const currentChapterIs = async (chapterName) =>
      (await page.locator('.bv-toc a[aria-current="location"]').allTextContents()).join() === chapterName;
    const noSidewaysScroll = () => page.evaluate(() => {
      const scroller = document.querySelector('.bv-root');
      return scroller.scrollWidth <= scroller.clientWidth;
    });

    /** Viewport points at the start and end of `text` inside the note. */
    const textEdges = (title, text) => noteNamed(title).evaluate((note, wanted) => {
      const walker = document.createTreeWalker(note.querySelector('.bv-note-body'), NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const start = node.data.indexOf(wanted);
        if (start === -1) continue;
        const range = document.createRange();
        range.setStart(node, start);
        range.setEnd(node, start + wanted.length);
        const rects = [...range.getClientRects()];
        const [first, last] = [rects[0], rects.at(-1)];
        return { start: [first.left + 1, first.top + first.height / 2], end: [last.right - 1, last.top + last.height / 2] };
      }
      throw new Error(`"${wanted}" is not in the note`);
    }, text);
    const dragBetween = async (from, to) => {
      await page.mouse.move(...from);
      await page.mouse.down();
      await page.mouse.move(...to, { steps: DRAG_STEPS });
      await page.mouse.up();
      await settle();
    };
    const pressAt = async (point, options) => {
      await (isPhone && !options ? page.touchscreen.tap(...point) : page.mouse.click(...point, options));
      await settle();
    };
    const clearSelection = () => page.evaluate(() => window.getSelection().removeAllRanges());
    const backToBook = async () => {
      await context.goBack();
      await expectViewRendered('Book View after Back', page.locator('.bv-document'));
    };
    const readingPlace = () => page.evaluate(() => {
      const scrollerTop = document.querySelector('.bv-root').getBoundingClientRect().top;
      const note = [...document.querySelectorAll('.bv-note')].find((each) => each.getBoundingClientRect().bottom > scrollerTop + 1);
      return { note: note.getAttribute('aria-label'), top: note.getBoundingClientRect().top - scrollerTop };
    });
    const samePlace = (first, second) => first.note === second.note && Math.abs(first.top - second.top) <= LANDING_TOLERANCE_PX;

    await context.openBookFromPicker(HOUSE_BOOK);
    await addLongNotes(page);
    await navigate('Book View');
    await expectViewRendered('Book View', pageHeaderTitled(HOUSE_BOOK));

    await step('select-inside-a-note', async () => {
      const sentence = 'Remodelling is much more expensive';
      const { start, end } = await textEdges('Get it right the first time', sentence);
      await dragBetween(start, end);
      check('drag: text stays selected', (await selectedText()).includes('is much more expens'), await selectedText());
      check('drag: still in Book View', await bookIsOpen());
      await shot('selected');
      // On another passage: a touch on the selected words themselves keeps them selected.
      await pressAt((await textEdges('Function over form', 'Include beauty')).start);
      check('dismiss: a click clears the selection', await selectedText() === '', await selectedText());
      check('dismiss: and does not open the note', await bookIsOpen());
    });

    await step('select-across-two-notes', async () => {
      const from = (await textEdges('Function over form', 'Include beauty')).start;
      const to = (await textEdges('Get it right the first time', 'Remodelling is')).end;
      await dragBetween(from, to);
      const text = await selectedText();
      check('two notes: both are in the selection', text.includes('Include beauty') && text.includes('Remodelling'), text);
      check('two notes: no interface text is copied', !/open_in_full|Open note/.test(text), text);
      check('two notes: still in Book View', await bookIsOpen());
      await shot('selected-two-notes');
      await clearSelection();
    });

    await step('select-by-repeated-clicks', async () => {
      const { start } = await textEdges('Get it right the first time', 'expensive');
      await pressAt(start, { clickCount: 2 });
      check('double-click: selects the word', (await selectedText()).trim() === 'expensive', await selectedText());
      check('double-click: still in Book View', await bookIsOpen());
      await clearSelection();
      await pressAt(start, { clickCount: 3 });
      check('triple-click: selects the paragraph', (await selectedText()).startsWith('Remodelling'), await selectedText());
      check('triple-click: still in Book View', await bookIsOpen());
      await clearSelection();
    });

    await step('open-a-note', async () => {
      const { start } = await textEdges('Get it right the first time', 'expensive');
      await pressAt(start);
      check('click: opens the note', !await bookIsOpen());
      await backToBook();

      await noteNamed('Function over form').focus();
      await page.keyboard.press('Enter');
      await settle();
      check('keyboard: Enter opens the focused note', !await bookIsOpen());
      await backToBook();

      if (isPhone) {
        check('phone: the hint says how to open', await page.getByText('Tap a passage to open its note.').isVisible());
        check('phone: no margin button', await page.locator('.bv-open-note:visible').count() === 0);
      } else {
        await noteNamed('Function over form').hover();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await shot('open-note-action');
        await page.getByRole('button', { name: 'Open note: Function over form' }).click();
        await settle();
        check('margin: Open note opens it', !await bookIsOpen());
        await backToBook();
      }
      check('book: no sideways scroll', await noSidewaysScroll());
    });

    await step('notes-in-contents', async () => {
      const landedOffset = (index) => page.evaluate((id) => {
        const note = document.querySelector(`.bv-note[data-note-id="${id}"]`);
        return note ? note.getBoundingClientRect().top - document.querySelector('.bv-root').getBoundingClientRect().top : null;
      }, `long-note-${index}`);
      const chooseNote = async (chapterName, index) => {
        await openContents();
        const toggle = contents().getByRole('button', { name: `Notes in ${chapterName}`, exact: true });
        if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
        await contents().getByRole('link', { name: `Long note ${index}`, exact: true }).click();
        await settle();
        const offset = await landedOffset(index);
        check(`contents: Long note ${index} is at the top`, offset !== null && Math.abs(offset) <= LANDING_TOLERANCE_PX, offset);
        check(`contents: ${chapterName} is the current chapter`, await currentChapterIs(chapterName));
      };
      await openContents();
      check('contents: chapters start collapsed', await contents().locator('.bv-toc-notes').count() === 0);
      await contents().getByRole('button', { name: `Notes in ${CHAPTER}`, exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('contents-expanded');
      check('contents: no sideways scroll', await noSidewaysScroll());
      if (isPhone) await page.getByRole('button', { name: 'Contents' }).click();
      check('contents: the far note is not drawn yet', await landedOffset(FAR_NOTE_INDEX) === null);
      await chooseNote('Budget', FAR_NOTE_INDEX);
      await chooseNote('Building Envelope', EARLIER_NOTE_INDEX);
      await chooseNote('Sunken Garden', SAME_PARAGRAPH_NOTE_INDEX);
    });

    await step('back-position', async () => {
      // Part-way into a passage, after scrolling on from the Contents landing.
      await page.locator('.bv-root').evaluate((scroller) => scroller.scrollBy(0, 130));
      await settle();
      const before = await readingPlace();
      // Plain focus() would scroll the passage's start into view.
      await noteNamed(before.note).evaluate((note) => note.focus({ preventScroll: true }));
      await page.keyboard.press('Enter');
      await settle();
      check('back: left Book View', !await bookIsOpen());
      await backToBook();
      const after = await readingPlace();
      check('back: same passage at the same height', samePlace(before, after), JSON.stringify({ before, after }));
      check('back: same chapter', await currentChapterIs('Sunken Garden'));
      await shot('back-position');
    });

    await step('back-after-changes', async () => {
      const before = await readingPlace();
      await noteNamed(before.note).evaluate((note) => note.focus({ preventScroll: true }));
      await page.keyboard.press('Enter');
      await settle();
      // While away: a save (so Back re-reads the book) and long notes added above the passage.
      await context.switchNoteMode('Edit');
      await page.locator('[contenteditable="true"]:visible').first().click();
      await page.keyboard.press('End');
      await page.keyboard.type(' Edited.');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      await page.evaluate((count) => {
        const book = window.__E2E_MOCK_STATE.book();
        for (let index = 0; index < count; index++) {
          const note = structuredClone(book.notes.find((each) => each.id === 'long-note-5'));
          note.id = `added-above-a${index}`;
          note.title = `Added above ${index}`;
          book.notes.unshift(note);
          book.notesById.set(note.id, note);
        }
      }, NOTES_ADDED_ABOVE);
      await backToBook();
      await page.locator('.bv-toc-notes a', { hasText: 'Added above 0' }).waitFor({ state: 'attached' });
      await settle();
      const after = await readingPlace();
      check('back after changes: same passage at the same height', samePlace(before, after), JSON.stringify({ before, after }));
    });

    await step('click-then-contents', async () => {
      if (isPhone) return;
      await page.mouse.click(...PASSAGE_CLICK_POINT);
      await contents().getByRole('link', { name: 'Hot Tub', exact: true }).click();
      await settle();
      check('contents right after a click: jumps and opens nothing', await bookIsOpen() && await currentChapterIs('Hot Tub'));
    });

    await step('follow-a-link', async () => {
      await openContents();
      check('contents: an opened chapter is still open after Back',
        await contents().getByRole('button', { name: `Notes in ${CHAPTER}`, exact: true }).getAttribute('aria-expanded') === 'true');
      await contents().getByRole('link', { name: 'Long note 0', exact: true }).click();
      await settle();
      const before = await readingPlace();
      await noteNamed('Long note 0').getByRole('link', { name: 'the ventilation note' }).click();
      await settle();
      check('link: opens the linked note, not the one holding the link',
        await page.locator('main').getByText('One central HRV').count() > 0);
      await backToBook();
      check('link: Back returns to the passage', samePlace(before, await readingPlace()));
    });

    await step('arrange-neighbours', async () => {
      await page.evaluate(() => {
        const state = window.__E2E_MOCK_STATE;
        const titled = (title) => state.book().notes.find((note) => note.title === title);
        titled('Get it right the first time').pin_locked = true;
        titled('Private spaces can be small').body = '';
      });
      await navigate('Notebox');
      await navigate('Book View');
      await page.getByRole('button', { name: 'Arrange', exact: true }).click();
      await page.getByRole('button', { name: 'Move down: Function over form' }).click();
      const preview = page.locator('.bv-arrange-preview');
      await expectViewRendered('move preview', preview.getByRole('button', { name: 'Move here' }));
      const prose = await preview.locator('.placement-preview__prose').allInnerTexts();
      check('arrange: locked and empty neighbours are labelled, not quoted',
        prose[0] === 'Locked note' && prose[1]?.startsWith('Include beauty') && prose[2] === 'Empty note' && prose.length === 3, prose.join('|'));
      check('arrange: no sideways scroll', await noSidewaysScroll());
      await shot('arrange-neighbours');

      await preview.getByRole('button', { name: 'Cancel' }).click();
      await page.getByRole('button', { name: 'Move…: Function over form' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      await page.getByRole('dialog').getByRole('combobox', { name: 'After which note' }).fill('Exterior shading');
      await page.getByRole('option', { name: 'Exterior shading' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      const dialogProse = await page.getByRole('dialog').locator('.placement-preview__prose').allInnerTexts();
      check('move dialog: quotes the neighbours too', dialogProse[0]?.startsWith('Fixed overhangs') && dialogProse.length === 3, dialogProse.join('|'));
      await shot('move-dialog');
    });
  },
};
