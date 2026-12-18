// A stand-in for core's render_note_markdown in tests that render a note twice (search passage
// landing marks the passage via a sentinel-marked second render): blank-line blocks, `## `
// headings, `*emphasis*`, `%%comments%%` dropped. Any text, sentinels included, passes through.

export function renderMiniMarkdown(markdown: string): string {
  return markdown.replace(/%%[\s\S]*?%%/g, '').split(/\n\n+/).map((block) => block.trim()).filter(Boolean)
    .map((block) => {
      const inline = block.replace(/\*(.+?)\*/g, '<em>$1</em>');
      return inline.startsWith('## ') ? `<h2>${inline.slice(3)}</h2>` : `<p>${inline}</p>`;
    })
    .join('\n');
}
