// Sidebar and shell: pin a category, leave the book on Book View, visit another book (which opens
// on the Notebox, as every new book does), and come back to Book View with the pin still there.
const HOUSE_BOOK = 'House Notes';
const OTHER_BOOK = 'Sound localization';
const PINNED_CATEGORY = 'Building Envelope';

export default {
  name: 'book-shell',
  description: 'Book switcher, pinned categories and per-book last view',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle, expectViewRendered, pageHeaderTitled } = context;

    const switchBookTo = async (bookName) => {
      await context.openDrawer();
      await page.getByRole('button', { name: /^Switch book \(open: / }).click();
      await expectViewRendered('book picker', page.getByText(bookName, { exact: true }));
      await context.openBookFromPicker(bookName);
    };

    await context.openBookFromPicker(HOUSE_BOOK);

    await step('pin-category', async () => {
      await navigate(PINNED_CATEGORY);
      await expectViewRendered('category', pageHeaderTitled(PINNED_CATEGORY));
      if (isPhone) {
        await page.getByRole('button', { name: 'More actions' }).click();
        await settle();
        await page.getByRole('menuitem', { name: 'Pin to sidebar' }).click();
      } else {
        await page.getByRole('button', { name: 'Pin to sidebar' }).click();
      }
      await settle();
      await context.openDrawer();
      const pinned = page.getByRole('navigation', { name: 'Pinned categories' });
      await expectViewRendered('pinned section', pinned);
      check('sidebar: pinned category listed', await pinned.getByText(PINNED_CATEGORY, { exact: true }).count() === 1);
      await shot('sidebar-pinned');
      await context.closeDrawer();
    });

    await step('leave-on-book-view', async () => {
      await navigate('Book View');
      await expectViewRendered('Book View', pageHeaderTitled(HOUSE_BOOK));
    });

    await step('new-book-starts-on-notebox', async () => {
      await switchBookTo(OTHER_BOOK);
      await expectViewRendered('Notebox in the other book', pageHeaderTitled('Notebox'));
      check('other book: no pins carried over',
        await page.getByRole('navigation', { name: 'Pinned categories' }).count() === 0);
      await shot('other-book-notebox');
    });

    await step('book-reopens-on-last-view', async () => {
      await switchBookTo(HOUSE_BOOK);
      await expectViewRendered('Book View on reopen', pageHeaderTitled(HOUSE_BOOK));
      check('reopen: pinned category kept',
        await page.getByRole('navigation', { name: 'Pinned categories' }).getByText(PINNED_CATEGORY).count() === 1);
      await shot('reopened-book-view');
    });
  },
};
