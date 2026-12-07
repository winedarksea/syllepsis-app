// Excalidraw fetches its hand-drawn fonts at runtime from EXCALIDRAW_ASSET_PATH and otherwise
// falls back to a CDN, which the CSP blocks (and which would leak usage offline-first users don't
// expect). The fonts are copied to `<app root>/excalidraw-assets/` by the Vite plugin in
// vite.config.ts. This module must be imported before anything that imports Excalidraw.
//
// An absolute URL is used because Excalidraw resolves "./"/"/" prefixed paths against
// location.origin, which isn't reliable for the Tauri custom scheme (tauri://localhost).

declare global {
  interface Window {
    EXCALIDRAW_ASSET_PATH?: string | string[];
  }
}

const EXCALIDRAW_ASSET_DIRECTORY_NAME = 'excalidraw-assets/';

window.EXCALIDRAW_ASSET_PATH = new URL(EXCALIDRAW_ASSET_DIRECTORY_NAME, document.baseURI).href;

export {};
