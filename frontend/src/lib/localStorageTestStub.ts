/** jsdom here exposes no usable localStorage. Call from `beforeEach` for a fresh, empty one. */
export function stubInMemoryLocalStorage(stubGlobal: (name: string, value: unknown) => unknown) {
  const storedValues = new Map<string, string>();
  stubGlobal('localStorage', {
    getItem: (key: string) => storedValues.get(key) ?? null,
    setItem: (key: string, value: string) => storedValues.set(key, value),
  });
}
