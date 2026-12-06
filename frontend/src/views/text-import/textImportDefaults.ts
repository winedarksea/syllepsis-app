// Static inputs for the text-import view: file-dialog filter, default split options, and the
// frontmatter summary line.

import type { TextImportFrontmatter, TextImportOptions } from '../../types';

/// One-line summary of the file-level frontmatter applied to every imported note, e.g.
/// "created 2024-01-02 · 3 tags · status done · 2 aliases". Empty string when nothing applies.
export function frontmatterSummary(fm: TextImportFrontmatter | null | undefined): string {
  if (!fm) return '';
  const parts: string[] = [];
  if (fm.created) parts.push(`created ${fm.created.slice(0, 10)}`);
  if (fm.updated) parts.push(`updated ${fm.updated.slice(0, 10)}`);
  if (fm.tags.length) parts.push(`${fm.tags.length} tag${fm.tags.length === 1 ? '' : 's'}`);
  if (fm.status) parts.push(`status ${fm.status.replace(/_/g, ' ')}`);
  if (fm.aliases.length) parts.push(`${fm.aliases.length} alias${fm.aliases.length === 1 ? '' : 'es'}`);
  return parts.join(' · ');
}

export const TEXT_FILTER = [
  { name: 'Text or Markdown', extensions: ['txt', 'md', 'markdown'] },
  { name: 'All files', extensions: ['*'] },
];

export const DEFAULT_OPTIONS: TextImportOptions = {
  split_mode: 'smart',
  detect_headings: true,
  detect_lists: true,
  detect_tables: true,
  detect_code_blocks: true,
  convert_indented_lists: false,
  outline_promote_min_lines: 6,
  outline_promote_min_chars: 400,
  outline_promote_max_depth: 3,
  outline_category_min_children: 2,
  outline_group_loose_lines: true,
};
