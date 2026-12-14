// Graph phone layout (Android graph review, 2026-12-13): a two-row header, a usable similarity
// slider in the settings sheet, and automatically placed titles that never overlap each other,
// leave the canvas, or sit under the Key and zoom tools. Reports the reviewer's four numbers.
import { PHONE_PROFILE_NAMES } from '../runner/runOptions.mjs';

const BOOK_NAME = 'Sound localization';
/** The reviewer's proposal: a 56 px title row and a 48 px method row (plus the 1 px rule). */
const MAX_HEADER_HEIGHT_PX = 106;
/** The proposed slider was 348 px on a 384 px phone; anything near the sheet width is usable. */
const MIN_SLIDER_WIDTH_PX = 250;
/** Sub-pixel rounding between neighbouring text boxes is not an overlap. */
const OVERLAP_TOLERANCE_PX = 0.5;

/** Rendered title boxes (probes excluded), the canvas box and the tools' box, in client px. */
function readTitleGeometry(page) {
  return page.evaluate(() => {
    const box = (element) => {
      const rect = element.getBoundingClientRect();
      return { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom, text: element.textContent };
    };
    const titles = [...document.querySelectorAll('.gv-svg text.gv-node-label, .gv-svg text.gv-cluster-label')]
      .filter((element) => !element.closest('.gv-label-probes'))
      .map(box);
    return {
      titles,
      canvas: box(document.querySelector('.gv-canvas')),
      tools: [...document.querySelectorAll('.gv-canvas-tools .gv-tool-pod')].map(box),
    };
  });
}

function overlaps(a, b) {
  return a.left < b.right - OVERLAP_TOLERANCE_PX && b.left < a.right - OVERLAP_TOLERANCE_PX
    && a.top < b.bottom - OVERLAP_TOLERANCE_PX && b.top < a.bottom - OVERLAP_TOLERANCE_PX;
}

function overlappingPairs(titles) {
  const pairs = [];
  titles.forEach((title, index) => {
    for (const other of titles.slice(index + 1)) {
      if (overlaps(title, other)) pairs.push(`${title.text} × ${other.text}`);
    }
  });
  return pairs;
}

function checkTitles(check, label, geometry) {
  const pairs = overlappingPairs(geometry.titles);
  check(`${label}: no overlapping title pairs`, pairs.length === 0, pairs.join('; '));
  const outside = geometry.titles.filter((title) =>
    title.left < geometry.canvas.left || title.right > geometry.canvas.right
    || title.top < geometry.canvas.top || title.bottom > geometry.canvas.bottom);
  check(`${label}: titles stay inside the canvas`, outside.length === 0, outside.map((title) => title.text).join(', '));
  const underTools = geometry.titles.filter((title) => geometry.tools.some((tool) => overlaps(title, tool)));
  check(`${label}: titles clear of Key and zoom`, underTools.length === 0, underTools.map((title) => title.text).join(', '));
}

export default {
  name: 'graph-phone-layout',
  description: 'Graph on phones: two-row header, settings sheet slider, placed titles without overlaps',
  profiles: PHONE_PROFILE_NAMES,
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered } = context;
    const header = () => page.locator('.gv-root .page-header');
    const canvas = () => page.locator('.gv-canvas');

    await context.openBookFromPicker(BOOK_NAME);

    await step('clusters-header', async () => {
      await navigate('Graph');
      await expectViewRendered('Graph canvas', page.locator('.gv-canvas svg.gv-svg'));
      await context.selectGraphMode('clusters', 'Clusters');
      await expectViewRendered('Cluster methods', page.locator('.gv-method-row'));
      const headerBox = await header().boundingBox();
      const canvasBox = await canvas().boundingBox();
      check('header: two compact rows', headerBox.height <= MAX_HEADER_HEIGHT_PX, `${headerBox.height} px`);
      const headerOverflow = await header().evaluate((element) =>
        [...element.querySelectorAll('button, select')]
          .filter((control) => control.getClientRects().length > 0)
          .some((control) => control.getBoundingClientRect().right > window.innerWidth + 0.5));
      check('header: no control runs past the right edge', !headerOverflow);
      console.log(`[graph-phone-layout] toolbar ${headerBox.height} px, graph ${canvasBox.height} px`);
      checkTitles(check, 'clusters', await readTitleGeometry(page));
      await shot('10-clusters');
    });

    await step('select-a-note', async () => {
      const panel = page.getByRole('complementary', { name: 'Graph selection' });
      await panel.getByRole('list', { name: 'Clusters' }).getByRole('button').first().click();
      await settle();
      await panel.getByRole('listitem').getByRole('button').first().click();
      await settle();
      const strongTitles = await page.locator('.gv-svg .gv-nodes text.gv-node-label--strong').count();
      check('selection: the selected note has a bold title', strongTitles === 1, `${strongTitles} strong titles`);
      checkTitles(check, 'selected', await readTitleGeometry(page));
      await shot('20-selected');
    });

    await step('settings-sheet', async () => {
      await page.getByRole('button', { name: /^Graph settings/ }).click();
      await settle();
      const slider = page.getByRole('slider', { name: 'Similarity' });
      await expectViewRendered('Similarity slider', slider);
      const sliderBox = await slider.boundingBox();
      check('settings: similarity slider is usable', sliderBox.width >= MIN_SLIDER_WIDTH_PX, `${sliderBox.width} px`);
      console.log(`[graph-phone-layout] slider ${sliderBox.width} px`);
      check('settings: algorithm names wait behind Advanced',
        await page.getByText(/Advanced · (k-means|Louvain|HDBSCAN)/).count() === 1);
      await shot('30-settings');
      await page.getByRole('button', { name: 'Done' }).click();
      await settle();
    });

    await step('key-sheet', async () => {
      await page.getByRole('button', { name: 'Key' }).click();
      await settle();
      check('key: legend lists cluster marks', await page.getByRole('dialog', { name: 'Graph key' }).getByText('Cluster').count() > 0);
      await shot('40-key');
      await page.getByRole('button', { name: 'Done' }).click();
      await settle();
    });
  },
};
