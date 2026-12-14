// One placed graph title: its lines centred in the box placement chose, relative to the anchor's
// scaled group (label-local units). The paint-order stroke in CSS keeps it legible over edges.

import type { PlacedGraphLabel } from './graphLabelPlacement';

/** Shifts a line's alphabetic baseline to its vertical centre (SVG has no reliable `central`). */
const LINE_CENTRE_BASELINE_SHIFT = '0.35em';

export function GraphLabelText({ label, className }: { label: PlacedGraphLabel; className: string }) {
  const centreX = label.left + label.width / 2;
  return (
    <text className={className} textAnchor="middle">
      {label.lines.map((line, index) => (
        <tspan
          key={index}
          x={centreX}
          y={label.top + label.lineHeight * (index + 0.5)}
          dy={LINE_CENTRE_BASELINE_SHIFT}
        >
          {line}
        </tspan>
      ))}
    </text>
  );
}
