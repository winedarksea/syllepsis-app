// A pack's identity across versions. Importers recognize a new version by its id, so once a pack is
// saved its name, id and version are kept (per book, on this device) and offered again: the same
// name keeps its id, with the next version. Nothing about locked notes is remembered; including
// readable copies is decided for each file.

import { browserStorage } from '../../lib/browserStorage';

export const FIRST_PACK_VERSION = '1.0.0';
const REMEMBERED_PACKS_KEY_PREFIX = 'syllepsis.savedPacks';
const MAXIMUM_REMEMBERED_PACKS_PER_BOOK = 20;
const MAXIMUM_PACK_ID_LENGTH = 60;
/** For a name with no letter or digit to build an id from. */
const FALLBACK_PACK_ID = 'pack';

export interface SavedPack {
  id: string;
  name: string;
  version: string;
  description: string;
  wholeBook: boolean;
  categories: string[];
}

const LATIN_ACCENTS = /[\u0300-\u036f]/g;

/** "Field handbook" → "field-handbook". Letters of any script stay; accents on Latin ones go. */
export function suggestPackId(name: string): string {
  const hyphenated = name
    .normalize('NFKD')
    .replace(LATIN_ACCENTS, '')
    .normalize('NFC')
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, '-');
  return hyphenated.slice(0, MAXIMUM_PACK_ID_LENGTH).replace(/^-+|-+$/g, '') || FALLBACK_PACK_ID;
}

/** The version after `version`: its last number plus one ("1.0.0" → "1.0.1"). One without a
 * number at the end is the author's own scheme and is left for them to change. */
export function nextPackVersion(version: string): string {
  return version.replace(/\d+$/, (lastNumber) => String(Number(lastNumber) + 1));
}

/** Why `id` cannot name a pack, or null. Core stores the import record under it, as a file name. */
export function packIdProblem(id: string): string | null {
  const trimmed = id.trim();
  if (trimmed === '') return 'Enter a pack ID.';
  if (/[/\\:]/.test(trimmed) || /^\.+$/.test(trimmed)) return 'A pack ID cannot contain / \\ or :.';
  return null;
}

function rememberedPacksKey(bookId: string): string {
  return `${REMEMBERED_PACKS_KEY_PREFIX}.${bookId}`;
}

function isSavedPack(candidate: unknown): candidate is SavedPack {
  if (typeof candidate !== 'object' || candidate === null) return false;
  const pack = candidate as Record<keyof SavedPack, unknown>;
  return typeof pack.id === 'string' && typeof pack.name === 'string' && typeof pack.version === 'string'
    && typeof pack.description === 'string' && typeof pack.wholeBook === 'boolean'
    && Array.isArray(pack.categories) && pack.categories.every((category) => typeof category === 'string');
}

/** Packs saved from this book on this device, latest first. */
export function readSavedPacks(bookId: string | null): SavedPack[] {
  if (bookId === null) return [];
  try {
    const parsed: unknown = JSON.parse(browserStorage()?.getItem(rememberedPacksKey(bookId)) ?? '[]');
    return Array.isArray(parsed) ? parsed.filter(isSavedPack) : [];
  } catch {
    return [];
  }
}

export function rememberSavedPack(bookId: string, saved: SavedPack): void {
  const others = readSavedPacks(bookId).filter((pack) => pack.id !== saved.id);
  try {
    browserStorage()?.setItem(
      rememberedPacksKey(bookId),
      JSON.stringify([saved, ...others].slice(0, MAXIMUM_REMEMBERED_PACKS_PER_BOOK)),
    );
  } catch {
    // Quota or privacy-mode refusal: the next version's id is suggested from its name instead.
  }
}

/** The identity to offer for a pack called `name`: a saved pack of that name keeps its id. */
export function suggestPackIdentity(name: string, savedPacks: readonly SavedPack[]): { id: string; version: string } {
  const comparableName = name.trim().toLocaleLowerCase();
  const saved = savedPacks.find((pack) => pack.name.trim().toLocaleLowerCase() === comparableName);
  return saved
    ? { id: saved.id, version: nextPackVersion(saved.version) }
    : { id: suggestPackId(name), version: FIRST_PACK_VERSION };
}
