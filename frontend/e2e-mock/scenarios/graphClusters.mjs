// Graph clusters by keyboard: choose a cluster from the panel, walk its members (each says why it
// belongs), open one with the explicit Open button, and come Back to the same selection with focus
// on it. Then name the cluster: preview the category, add it, and read the per-note report.
const BOOK_NAME = 'Sound localization';
// The mock lays out one cluster per first category; Equipment is the largest, so it lists first.
const CLUSTER_LABEL = 'Equipment';
const CLUSTER_MEMBER_COUNT = 4;
const OPENED_MEMBER_TITLE = 'Calibrate SPL meter';
const NEW_CATEGORY_NAME = 'lab-kit';

export default {
  name: 'graph-clusters',
  description: 'Graph cluster panel: keyboard selection, Open and Back keep the selection, name a cluster',
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered, focusedElementName } = context;
    const panel = () => page.getByRole('complementary', { name: 'Graph selection' });
    const memberList = () => panel().getByRole('list', { name: `Notes in ${CLUSTER_LABEL}` });
    const memberButton = (title) => memberList().getByRole('button', { name: new RegExp(`^${title}`) });

    await context.openBookFromPicker(BOOK_NAME);

    await step('graph-panel', async () => {
      await navigate('Graph');
      await expectViewRendered('Graph cluster panel', panel());
      const firstClusterButton = panel().getByRole('list', { name: 'Clusters' }).getByRole('button').first();
      check('panel: largest cluster listed first', (await firstClusterButton.innerText()).startsWith(CLUSTER_LABEL));
      await shot('10-graph-clusters');
    });

    await step('select-cluster-by-keyboard', async () => {
      await panel().getByRole('list', { name: 'Clusters' }).getByRole('button').first().focus();
      await page.keyboard.press('Enter');
      await settle();
      await expectViewRendered('cluster members', memberList());
      check('cluster: lists every member', await memberList().getByRole('listitem').count() === CLUSTER_MEMBER_COUNT);
      check('cluster: focus moved to the first member',
        await memberList().getByRole('button').first().evaluate((element) => element === document.activeElement));
      check('cluster: each member says why it belongs',
        (await memberButton(OPENED_MEMBER_TITLE).innerText()).includes('Shares #equipment'));
      await shot('20-cluster-members');
    });

    await step('select-member-without-opening', async () => {
      await memberButton(OPENED_MEMBER_TITLE).focus();
      await page.keyboard.press('Enter');
      await settle();
      check('member: selected, not opened', await memberButton(OPENED_MEMBER_TITLE).getAttribute('aria-pressed') === 'true'
        && await page.locator('.gv-canvas svg.gv-svg').count() === 1);
      await page.keyboard.press('Tab');
      check('member: Tab reaches Open', (await focusedElementName()) === `Open “${OPENED_MEMBER_TITLE}”`);
      await shot('30-member-selected');
    });

    await step('open-and-back', async () => {
      await page.keyboard.press('Enter');
      await settle();
      await expectViewRendered('editor for the opened member', page.locator('.editor-header'));
      await context.goBack();
      await expectViewRendered('Graph after Back', memberList());
      check('back: the opened note is still selected',
        await memberButton(OPENED_MEMBER_TITLE).getAttribute('aria-pressed') === 'true');
      check('back: focus returns to the selected note',
        await memberButton(OPENED_MEMBER_TITLE).evaluate((element) => element === document.activeElement));
      await shot('40-back-selection-restored');
    });

    await step('name-cluster', async () => {
      await panel().getByRole('button', { name: 'Name this cluster…' }).click();
      const dialog = page.getByRole('dialog');
      await expectViewRendered('Name this cluster dialog', dialog);
      await dialog.getByLabel('Category').fill(NEW_CATEGORY_NAME);
      await dialog.getByRole('button', { name: 'Preview' }).click();
      await expectViewRendered('category preview', dialog.getByText(`Gains #${NEW_CATEGORY_NAME}`).first());
      check('preview: every member gains it', await dialog.getByText(`Gains #${NEW_CATEGORY_NAME}`).count() === CLUSTER_MEMBER_COUNT);
      await shot('50-name-preview');
      await dialog.getByRole('button', { name: `Add #${NEW_CATEGORY_NAME}` }).click();
      await settle();
      const reportHeading = `#${NEW_CATEGORY_NAME}: ${CLUSTER_MEMBER_COUNT} of ${CLUSTER_MEMBER_COUNT} notes tagged`;
      await expectViewRendered('per-note report', page.getByRole('heading', { name: reportHeading }));
      check('report: every note added', await page.getByRole('dialog').getByText('Added', { exact: true }).count() === CLUSTER_MEMBER_COUNT);
      await shot('60-name-report');
      await page.getByRole('dialog').getByRole('button', { name: 'Done' }).click();
      await settle();
      check('after naming: the selection survives the re-analysis',
        await memberButton(OPENED_MEMBER_TITLE).getAttribute('aria-pressed') === 'true');
      check('after naming: members now share the new category',
        (await memberButton(OPENED_MEMBER_TITLE).innerText()).includes(`#${NEW_CATEGORY_NAME}`));
    });
  },
};
