// The shared list row outside the Notebox, with rows present: Trash, Book View's Arrange and
// Completion log, and the graph's cluster panel. Each must hold long titles without sideways
// scroll, overlapping text or a control pushed out of its row.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const HOUSE_BOOK = 'House Notes';
const LONG_TITLE = 'Order replacement foam wedges for the speaker arc before the second pilot block starts';
const MIN_DESTRUCTIVE_GAP_PX = 12;
const TRASHED_TITLES = [LONG_TITLE, 'Old paint list'];

export default {
  name: 'list-row-surfaces',
  description: 'Trash, Arrange, Completion log and graph cluster rows hold their text at every width',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle, expectViewRendered, pageHeaderTitled } = context;

    /** Checks every `rowSelector` row and that the page does not scroll sideways. */
    const checkRows = async (label, rowSelector) => {
      const result = await page.evaluate((selector) => {
        const rows = [...document.querySelectorAll(selector)];
        const problems = [];
        rows.forEach((row) => {
          const rowBox = row.getBoundingClientRect();
          const name = row.textContent.slice(0, 40);
          if (rowBox.right > window.innerWidth + 1) problems.push(`row past the window: ${name}`);
          row.querySelectorAll('button, time, span').forEach((part) => {
            const box = part.getBoundingClientRect();
            if (box.width && (box.right > rowBox.right + 1 || box.left < rowBox.left - 1)) {
              problems.push(`outside its row: ${part.className || part.tagName} in ${name}`);
            }
          });
          // Siblings in the row's own layout may not lie over each other.
          const parts = [...row.children].map((part) => part.getBoundingClientRect()).filter((box) => box.width && box.height);
          parts.forEach((one, index) => parts.slice(index + 1).forEach((other) => {
            const overlapX = Math.min(one.right, other.right) - Math.max(one.left, other.left);
            const overlapY = Math.min(one.bottom, other.bottom) - Math.max(one.top, other.top);
            if (overlapX > 1 && overlapY > 1) problems.push(`overlap in ${name}`);
          }));
        });
        return { rowCount: rows.length, problems, pageScrolls: document.documentElement.scrollWidth > window.innerWidth };
      }, rowSelector);
      check(`${label}: rows are present`, result.rowCount > 0, String(result.rowCount));
      check(`${label}: no sideways scroll`, !result.pageScrolls);
      check(`${label}: rows hold their parts`, result.problems.length === 0, result.problems.join(' | '));
    };

    await context.openBookFromPicker(HOUSE_BOOK);

    await step('lengthen-titles', async () => {
      await page.evaluate(([longTitle, trashedTitles]) => {
        const notes = window.__E2E_MOCK_STATE.liveNotes();
        const titled = (title) => notes.find((note) => note.title === title);
        titled('Function over form').title = longTitle;
        titled('Book the blower-door test').title = `${longTitle}, then the blower-door test`;
        // The fixture backend reports an empty Trash whatever was trashed.
        const invoke = window.__TAURI_INTERNALS__.invoke;
        window.__TAURI_INTERNALS__.invoke = async (command, args, options) => {
          const reply = await invoke(command, args, options);
          return command !== 'policy_overview' ? reply : {
            ...reply,
            pending_deletion: trashedTitles.map((title, index) => ({
              id: `trashed-${index}`, title, marked_at: '2025-11-30T09:00:00Z', purge_at: new Date(Date.now() + 9 * 86_400_000).toISOString(),
            })),
          };
        };
      }, [LONG_TITLE, TRASHED_TITLES]);
    });

    await step('trash', async () => {
      await navigate('Trash');
      await expectViewRendered('Trash rows', page.locator('.tv-row').first());
      await checkRows('trash', '.tv-row');
      await shot('trash');
      const [sweepBox, deleteBox] = await Promise.all(['Sweep now', 'Delete immediately'].map((name) => page.getByRole('button', { name }).boundingBox()));
      const gap = deleteBox.x - (sweepBox.x + sweepBox.width);
      check('trash: the permanent delete stands apart', gap >= MIN_DESTRUCTIVE_GAP_PX, `${gap}px`);
      await page.getByRole('button', { name: 'Delete immediately' }).click();
      await settle();
      const confirmBox = await page.getByRole('button', { name: 'Confirm' }).boundingBox();
      const tapX = deleteBox.x + deleteBox.width / 2;
      const tapY = deleteBox.y + deleteBox.height / 2;
      check('trash: a second tap in the same place does not confirm', !(tapX >= confirmBox.x && tapX <= confirmBox.x + confirmBox.width
        && tapY >= confirmBox.y && tapY <= confirmBox.y + confirmBox.height), JSON.stringify([deleteBox, confirmBox]));
      await shot('trash-confirm');
      await page.getByRole('button', { name: 'Cancel' }).click();
    });

    await step('arrange', async () => {
      await navigate('Book View');
      await expectViewRendered('Book View', pageHeaderTitled(HOUSE_BOOK));
      await page.getByRole('button', { name: 'Arrange', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
      await expectViewRendered('Arrange rows', page.locator('.bv-arrange-row').first());
      await checkRows('arrange', '.bv-arrange-row');
      await shot('arrange');
      await page.getByRole('button', { name: 'Done', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
    });

    await step('completion-log', async () => {
      if (isPhone) {
        await page.getByRole('button', { name: 'More actions' }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await page.getByRole('menuitem', { name: 'Completion log' }).click();
      } else {
        await page.getByRole('button', { name: 'Completion log' }).click();
      }
      await expectViewRendered('Completion log', page.getByRole('region', { name: 'Completion log' }));
      const title = await page.locator('.page-header-title-text').evaluate((text) => ({ needed: text.scrollWidth, shown: text.clientWidth }));
      check('completion log: its title is whole', title.needed <= title.shown, JSON.stringify(title));
      await checkRows('completion log', '.bv-completion-log .list-row');
      await shot('completion-log');
    });

    await step('graph-cluster', async () => {
      await navigate('Graph');
      const panel = page.getByRole('complementary', { name: 'Graph selection' });
      await expectViewRendered('Graph cluster panel', panel);
      await checkRows('clusters', '[aria-label="Graph selection"] .list-row');
      await shot('graph-clusters');
      await panel.getByRole('list', { name: 'Clusters' }).getByRole('button').first().click();
      await settle();
      await checkRows('cluster members', '[aria-label="Graph selection"] .list-row');
      await shot('graph-cluster-members');
    });
  },
};
