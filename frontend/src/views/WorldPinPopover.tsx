import { useEffect, useRef, useState } from 'react';
import { copyTextToClipboard } from '../lib/clipboard';
import { useBackLayer } from '../lib/backLayers';

interface Props {
  token: string;
  /** Viewport position of the tap that dropped the pin. */
  anchor: { clientX: number; clientY: number };
  onClose: () => void;
}

/** Floating card for a temporary map pin: shows its `loc:` token and copies it. */
export function WorldPinPopover({ token, anchor, onClose }: Props) {
  const popoverRef = useRef<HTMLDivElement>(null);
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  // Android Back closes the pin card like Escape.
  useBackLayer(true, onClose);

  useEffect(() => {
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    const closeOnOutsidePointer = (event: PointerEvent) => {
      if (!popoverRef.current?.contains(event.target as Node)) onClose();
    };
    document.addEventListener('keydown', closeOnEscape);
    document.addEventListener('pointerdown', closeOnOutsidePointer);
    return () => {
      document.removeEventListener('keydown', closeOnEscape);
      document.removeEventListener('pointerdown', closeOnOutsidePointer);
    };
  }, [onClose]);

  const copy = async () => {
    setCopyState(await copyTextToClipboard(token) ? 'copied' : 'failed');
  };

  return (
    <div
      ref={popoverRef}
      className="wv-pin-popover"
      role="dialog"
      aria-label="Map location"
      style={{ left: anchor.clientX, top: anchor.clientY }}
    >
      <code>{token}</code>
      <button onClick={copy}>
        {copyState === 'copied' ? 'Copied' : copyState === 'failed' ? 'Copy failed' : 'Copy'}
      </button>
    </div>
  );
}
