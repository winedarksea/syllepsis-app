/** localStorage, or null where it is unavailable or access throws (privacy modes, some WebViews). */
export function browserStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}
