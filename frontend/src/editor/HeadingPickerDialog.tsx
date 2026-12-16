// The outline for phones, which have no rail: the note's headings in a sheet, each a jump, with a
// split beside it.

import { useMemo, type CSSProperties } from 'react';
import { Dialog } from '../components/Dialog';
import { Icon } from '../components/Icon';
import type { OutlineHeadingRequest } from './outlineHeadingSplitPoint';
import { EDITOR_RAIL_CONFIG } from './rail/editorRailConfig';
import { noteOutlineHeadings, type NoteOutlineHeading } from './rail/noteOutline';
import './HeadingPickerDialog.css';

const SPLIT_ICON_SIZE = 18;

export function HeadingPickerDialog({ bodyMarkdown, jumpDisabledReason, splitDisabledReason, onJump, onSplit, onClose }: {
  bodyMarkdown: string;
  /** Why headings cannot be jumped to in this mode, or null when they can. */
  jumpDisabledReason: string | null;
  splitDisabledReason: string | null;
  onJump: (heading: NoteOutlineHeading) => void;
  onSplit: (heading: OutlineHeadingRequest) => void;
  onClose: () => void;
}) {
  const headings = useMemo(() => noteOutlineHeadings(bodyMarkdown), [bodyMarkdown]);
  const minimumLevel = headings.reduce((lowest, heading) => Math.min(lowest, heading.level), Infinity);
  return (
    <Dialog
      open
      sheet
      title="Headings"
      className="heading-picker"
      onClose={onClose}
      actions={<button type="button" className="btn btn--ghost" onClick={onClose}>Close</button>}
    >
      {headings.length === 0 && (
        <p className="heading-picker__hint">No headings yet. In Edit, use Format to turn a line into one.</p>
      )}
      {headings.length > 0 && [jumpDisabledReason, splitDisabledReason].map((reason) => (
        reason && <p key={reason} className="heading-picker__hint">{reason}</p>
      ))}
      {headings.length > 0 && (
        <ol className="heading-picker__list">
          {headings.map((heading, headingIndex) => {
            const label = heading.text || 'Untitled heading';
            const indentLevel = Math.min(heading.level - minimumLevel, EDITOR_RAIL_CONFIG.maximumOutlineIndentLevel);
            return (
              <li key={heading.slug} className="heading-picker__item" style={{ '--heading-picker-indent': indentLevel } as CSSProperties}>
                <button
                  type="button"
                  className="heading-picker__jump"
                  aria-label={`Jump to ${label}`}
                  disabled={jumpDisabledReason !== null}
                  onClick={() => onJump(heading)}
                >
                  {label}
                </button>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  aria-label={`Split before ${label}`}
                  disabled={splitDisabledReason !== null}
                  onClick={() => onSplit({ headingIndex, outlinedBody: bodyMarkdown })}
                >
                  <Icon name="call_split" size={SPLIT_ICON_SIZE} />
                  Split…
                </button>
              </li>
            );
          })}
        </ol>
      )}
    </Dialog>
  );
}
