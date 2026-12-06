// "Hidden by category X" badge (decision 8): shown wherever a note hidden by a category's
// hide_tagged_notes flag appears, so the user knows which category to change to show it again.
import { hiddenByCategoryLabel } from '../lib/categoryPrivacyText';
import type { NoteDto } from '../types';
import './HiddenByCategoryBadge.css';

export function HiddenByCategoryBadge({ note }: { note: Pick<NoteDto, 'hidden_by_categories'> }) {
  const categoryNames = note.hidden_by_categories ?? [];
  if (categoryNames.length === 0) return null;
  const label = hiddenByCategoryLabel(categoryNames);
  return (
    <span
      className="hidden-by-category-badge"
      title={`${label}. Turn off "Hide tagged notes" on the category to show it again.`}
    >
      {label}
    </span>
  );
}
