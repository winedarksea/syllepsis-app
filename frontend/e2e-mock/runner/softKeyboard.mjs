// Simulated Android soft keyboard. Headless Chromium has none, and resizing the page would shrink
// layout too, which the WebView does not. Instead the visual viewport's height is overridden on the
// live object and a resize is dispatched, which is what the app's visual-viewport listener reads.

export async function simulateSoftKeyboard(page, keyboardHeightPixels) {
  await page.evaluate((keyboardHeight) => {
    const viewport = window.visualViewport;
    const visibleHeight = window.innerHeight - keyboardHeight;
    Object.defineProperty(viewport, 'height', { configurable: true, get: () => visibleHeight });
    viewport.dispatchEvent(new Event('resize'));
  }, keyboardHeightPixels);
}

export async function hideSoftKeyboard(page) {
  await page.evaluate(() => {
    const viewport = window.visualViewport;
    delete viewport.height;
    viewport.dispatchEvent(new Event('resize'));
  });
}
