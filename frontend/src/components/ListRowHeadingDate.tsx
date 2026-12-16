// The date at the end of a list row's title line (styles/list-row.css, "Heading date"). A wide row
// names the field ("Updated Dec 3, 2026"); a narrow one keeps only the day, since the sort menu
// above the list names it.

import type { ListRowDate } from '../lib/listRowDate';

export function ListRowHeadingDate({ id, date }: { id: string; date: ListRowDate }) {
  return (
    <time className="list-row__heading-date" id={id} dateTime={date.iso} title={date.text}>
      <span className="list-row__date-full">{date.text}</span>
      <span className="list-row__date-compact">{date.compactText}</span>
    </time>
  );
}
