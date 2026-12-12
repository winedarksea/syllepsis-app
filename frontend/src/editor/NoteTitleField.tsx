// The note title input. Rendered in the compact header or the heading, never both.

export function NoteTitleField({
  title,
  readOnly,
  onTitleChange,
}: {
  title: string;
  readOnly: boolean;
  onTitleChange: (nextTitle: string) => void;
}) {
  return (
    <input
      className="editor-title"
      aria-label="Note title"
      value={title}
      readOnly={readOnly}
      onChange={(event) => onTitleChange(event.target.value)}
      placeholder="Note title…"
    />
  );
}
