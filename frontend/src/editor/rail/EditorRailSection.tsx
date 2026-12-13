// One collapsible section of the editor rail: a heading button that shows or hides the body, so a
// reader can fold away what they do not use. The count is part of the button's name, so a folded
// section still says how much it holds.

import { useId, useState, type ReactNode } from 'react';
import { EDITOR_RAIL_SECTION_LABELS, type EditorRailSectionId } from './editorRailConfig';

interface Props {
  sectionId: EditorRailSectionId;
  /** Shown after the label; omitted while the section is still loading. */
  count?: number;
  children: ReactNode;
}

export function EditorRailSection({ sectionId, count, children }: Props) {
  const [expanded, setExpanded] = useState(true);
  const bodyId = useId();
  const label = EDITOR_RAIL_SECTION_LABELS[sectionId];
  return (
    <section className={`editor-rail-section editor-rail-section--${sectionId}`} aria-label={label}>
      <h2 className="editor-rail-section-heading">
        <button
          type="button"
          className="editor-rail-section-toggle"
          aria-expanded={expanded}
          aria-controls={bodyId}
          onClick={() => setExpanded((wasExpanded) => !wasExpanded)}
        >
          <span className="editor-rail-section-chevron" aria-hidden="true">{expanded ? '▾' : '▸'}</span>
          <span>{label}</span>
          {count !== undefined && <span className="editor-rail-section-count">{count}</span>}
        </button>
      </h2>
      <div id={bodyId} className="editor-rail-section-body" hidden={!expanded}>
        {children}
      </div>
    </section>
  );
}
