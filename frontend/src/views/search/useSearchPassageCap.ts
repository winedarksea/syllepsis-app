// The book's `search.max_passages_per_hit`: a row that shows that many passages may have more
// matches the backend trimmed, so its label says "Showing n passages" rather than claim a total.

import { useEffect, useState } from 'react';
import { api } from '../../lib/api';

/** The passage cap, or null until the config is read (or when it cannot be). */
export function useSearchPassageCap(): number | null {
  const [passageCap, setPassageCap] = useState<number | null>(null);
  useEffect(() => {
    let mounted = true;
    api.getBookConfig()
      .then((config) => { if (mounted) setPassageCap(config.search.max_passages_per_hit); })
      // Without the cap the label gives the plain count, which is what the row shows.
      .catch(() => undefined);
    return () => { mounted = false; };
  }, []);
  return passageCap;
}
