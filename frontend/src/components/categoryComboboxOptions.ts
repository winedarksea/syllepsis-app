// Pure option building for CategoryCombobox: normalises typed text the way category names are
// stored, ranks existing categories (prefix before substring), and appends an explicit
// "Create" entry only when the text names no existing category. Kept free of React so the
// ranking rules are testable on their own.

/** Existing-category matches shown at once; the Create entry is appended beyond this cap. */
export const CATEGORY_COMBOBOX_MAX_VISIBLE_MATCHES = 8;

export type CategoryComboboxOption =
  | { kind: 'existing'; name: string }
  | { kind: 'create'; name: string };

/** Typed text to a category name: trim and drop one leading `#` (as in `#work`). The second
 * trim keeps `# work` from becoming a name with a leading space. */
export function normaliseCategoryName(typedText: string): string {
  return typedText.trim().replace(/^#/, '').trim();
}

function compareCaseInsensitive(left: string, right: string): number {
  return left.localeCompare(right, undefined, { sensitivity: 'base' });
}

/**
 * Options for the current text. `excludedCategories` (already on the note) are never offered,
 * not even as Create. An empty query lists every available category (capped). Exact-match
 * comparison is case-sensitive because stored names are; a differently cased existing name
 * still ranks first as a prefix match.
 */
export function buildCategoryComboboxOptions(
  typedText: string,
  existingCategories: readonly string[],
  excludedCategories: readonly string[] = [],
  maxVisibleMatches: number = CATEGORY_COMBOBOX_MAX_VISIBLE_MATCHES,
): CategoryComboboxOption[] {
  const normalisedQuery = normaliseCategoryName(typedText);
  const loweredQuery = normalisedQuery.toLowerCase();
  const excluded = new Set(excludedCategories);
  const available = Array.from(new Set(existingCategories)).filter((name) => !excluded.has(name));

  const prefixMatches: string[] = [];
  const substringMatches: string[] = [];
  for (const name of available) {
    const loweredName = name.toLowerCase();
    if (loweredName.startsWith(loweredQuery)) prefixMatches.push(name);
    else if (loweredName.includes(loweredQuery)) substringMatches.push(name);
  }
  prefixMatches.sort(compareCaseInsensitive);
  substringMatches.sort(compareCaseInsensitive);

  const options: CategoryComboboxOption[] = [...prefixMatches, ...substringMatches]
    .slice(0, maxVisibleMatches)
    .map((name) => ({ kind: 'existing', name }));

  const namesAnExistingCategory = existingCategories.includes(normalisedQuery);
  if (normalisedQuery && !namesAnExistingCategory && !excluded.has(normalisedQuery)) {
    options.push({ kind: 'create', name: normalisedQuery });
  }
  return options;
}

/** The available existing category the text names exactly, if any (Enter with nothing active). */
export function findExactAvailableCategory(
  typedText: string,
  existingCategories: readonly string[],
  excludedCategories: readonly string[] = [],
): string | undefined {
  const normalisedQuery = normaliseCategoryName(typedText);
  if (!normalisedQuery || excludedCategories.includes(normalisedQuery)) return undefined;
  return existingCategories.includes(normalisedQuery) ? normalisedQuery : undefined;
}
