// window.devicePixelRatio, kept current. It changes without any resize when a window moves to a
// display of another density or the page is zoomed; a canvas sized for the old ratio would blur.
// A `(resolution: Ndppx)` query matches only the current ratio, so its change event fires on the
// next change, and the listener re-subscribes for the new ratio.

import { useEffect, useState } from 'react';

function currentDevicePixelRatio(): number {
  return typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;
}

export function useDevicePixelRatio(): number {
  const [devicePixelRatio, setDevicePixelRatio] = useState(currentDevicePixelRatio);
  useEffect(() => {
    if (typeof window.matchMedia !== 'function') return;
    const query = window.matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
    const update = () => setDevicePixelRatio(currentDevicePixelRatio());
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  }, [devicePixelRatio]);
  return devicePixelRatio;
}
