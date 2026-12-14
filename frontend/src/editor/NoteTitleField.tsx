// The note title, editable in exactly one place at a time: the heading over the body (wrapping,
// so long titles stay readable) or, on phones in Read, the header's first row (one clipped line).
import { useLayoutEffect, useRef } from 'react';

/** Titles are one line on disk; a pasted or typed line break would split the frontmatter title. */
function withoutLineBreaks(text: string): string {
  return text.replace(/[\r\n]+/g, ' ');
}

export function NoteTitleField({
  title,
  readOnly,
  wrapping,
  onTitleChange,
}: {
  title: string;
  readOnly: boolean;
  /** Wrap onto as many lines as the title needs instead of scrolling inside one line. */
  wrapping: boolean;
  onTitleChange: (nextTitle: string) => void;
}) {
  if (!wrapping) {
    return (
      <input
        className="editor-title"
        aria-label="Note title"
        value={title}
        readOnly={readOnly}
        onChange={(event) => onTitleChange(withoutLineBreaks(event.target.value))}
        placeholder="Note title…"
      />
    );
  }
  return <WrappingTitleField title={title} readOnly={readOnly} onTitleChange={onTitleChange} />;
}

function WrappingTitleField({
  title,
  readOnly,
  onTitleChange,
}: {
  title: string;
  readOnly: boolean;
  onTitleChange: (nextTitle: string) => void;
}) {
  const fieldRef = useRef<HTMLTextAreaElement>(null);

  // A textarea does not grow with its text, so its height follows its scroll height: on every
  // edit, and when the column width changes (rotation, sidebar, rail) and the title rewraps.
  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!field) return;
    field.style.height = 'auto';
    field.style.height = `${field.scrollHeight}px`;
  }, [title]);

  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!field || typeof ResizeObserver === 'undefined') return;
    let lastWidth = field.clientWidth;
    const observer = new ResizeObserver(() => {
      // Our own height writes also fire the observer; only a width change can rewrap the title.
      if (field.clientWidth === lastWidth) return;
      lastWidth = field.clientWidth;
      field.style.height = 'auto';
      field.style.height = `${field.scrollHeight}px`;
    });
    observer.observe(field);
    return () => observer.disconnect();
  }, []);

  return (
    <textarea
      ref={fieldRef}
      className="editor-title editor-title--wrapping"
      aria-label="Note title"
      rows={1}
      value={title}
      readOnly={readOnly}
      onChange={(event) => onTitleChange(withoutLineBreaks(event.target.value))}
      onKeyDown={(event) => {
        if (event.key === 'Enter' && !event.nativeEvent.isComposing) event.preventDefault();
      }}
      placeholder="Note title…"
    />
  );
}

/** The phone header's title while the heading holds the editable field: plain text, one line. */
export function CompactHeaderTitleText({ title }: { title: string }) {
  return (
    <span className="editor-header-title-text" title={title || undefined}>
      {title || 'Untitled'}
    </span>
  );
}
