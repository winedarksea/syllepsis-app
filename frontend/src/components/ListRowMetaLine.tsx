// A list row's meta line where some facts must stay readable at any width (styles/list-row.css,
// "Facts line"). As space runs out the categories shorten, then the date goes, and then facts wrap
// to another line; a fact such as a due date is never cut.

import type { ReactNode } from 'react';
import type { ListRowDate } from '../lib/listRowDate';

interface ListRowMetaLineProps {
  id: string;
  /** Facts, most important first: one element each. */
  children: ReactNode;
  categories: readonly string[];
  date: ListRowDate | null;
}

export function ListRowMetaLine({ id, children, categories, date }: ListRowMetaLineProps) {
  return (
    <span className="list-row__meta-line list-row__meta-line--facts" id={id}>
      <span className="list-row__facts">
        {children}
        {categories.length > 0 && (
          <span className="list-row__fact--shortens">{categories.map((category) => `#${category}`).join(' ')}</span>
        )}
        {date && (
          <time className="list-row__date" dateTime={date.iso} title={date.text}>
            <span className="list-row__date-full">{date.text}</span>
            <span className="list-row__date-compact">{date.compactText}</span>
          </time>
        )}
      </span>
    </span>
  );
}
