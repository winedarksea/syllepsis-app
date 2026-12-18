// The heading section of a markdown draft around a position, for "Compare with draft" in Source
// mode: from the nearest ATX heading at or above it (included) to the next heading of the same or
// a higher level, or from the top of the note when no heading is above. Lines inside fenced code
// are never headings.

const ATX_HEADING_LINE = /^ {0,3}(#{1,6})(?:[ \t]|$)/;
const CODE_FENCE_LINE = /^ {0,3}(`{3,}|~{3,})/;

interface HeadingLine {
  start: number;
  level: number;
}

function headingLines(markdown: string): HeadingLine[] {
  const headings: HeadingLine[] = [];
  let openFence: string | null = null;
  let lineStart = 0;
  for (const line of markdown.split('\n')) {
    const fence = CODE_FENCE_LINE.exec(line)?.[1];
    if (fence && (openFence === null || (fence[0] === openFence[0] && fence.length >= openFence.length))) {
      openFence = openFence === null ? fence : null;
    } else if (openFence === null) {
      const heading = ATX_HEADING_LINE.exec(line);
      if (heading) headings.push({ start: lineStart, level: heading[1].length });
    }
    lineStart += line.length + 1;
  }
  return headings;
}

/** `[start, end)` of the section holding `index`, trailing blank lines left out. */
export function markdownSectionAround(markdown: string, index: number): { start: number; end: number } {
  const headings = headingLines(markdown);
  const owning = headings.filter((heading) => heading.start <= index).at(-1) ?? null;
  const start = owning?.start ?? 0;
  const next = headings.find((heading) => heading.start > start
    && (owning === null || heading.level <= owning.level));
  let end = next?.start ?? markdown.length;
  while (end > Math.max(start, index) && /\s/.test(markdown[end - 1])) end -= 1;
  return { start, end };
}
