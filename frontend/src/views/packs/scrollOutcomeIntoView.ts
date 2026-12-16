/** A ref for the line saying how a save or import went: it appears under the button that was pressed,
 * which on a phone is often the last thing on screen. A stable function, so it runs once per line. */
export function scrollOutcomeIntoView(line: HTMLElement | null): void {
  line?.scrollIntoView?.({ block: 'nearest' });
}
