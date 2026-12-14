import type { Overlay } from '../types';

export interface WorldPinListEntry {
  key: string;
  label: string;
  target: { kind: 'note'; id: string } | { kind: 'category'; name: string };
}

const UNTITLED_PIN_LABEL = '(untitled)';

export function worldPinLabel(target: Overlay['pins'][number]['target']): string {
  return (target.kind === 'note' ? target.title : target.name) || UNTITLED_PIN_LABEL;
}

/** Rows for the list under the map: the filtered pins when a group was chosen, otherwise every
 * pin plus region categories (regions are not clustered on the map, so they never filter). */
export function worldPinListEntries(overlay: Overlay, pinFilter: number[] | null): WorldPinListEntry[] {
  const pinEntries = (pinFilter ?? overlay.pins.map((_, index) => index)).map((pinIndex): WorldPinListEntry => {
    const { target } = overlay.pins[pinIndex];
    return {
      key: `pin-${pinIndex}`,
      label: worldPinLabel(target),
      target: target.kind === 'note' ? { kind: 'note', id: target.id } : { kind: 'category', name: target.name },
    };
  });
  const regionEntries = pinFilter ? [] : overlay.regions.map((region, index): WorldPinListEntry => ({
    key: `region-${index}`,
    label: region.category,
    target: { kind: 'category', name: region.category },
  }));
  return [...pinEntries, ...regionEntries]
    .sort((first, second) => first.label.localeCompare(second.label, undefined, { sensitivity: 'base' }));
}
