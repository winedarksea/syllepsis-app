// Starts the app's own Vite dev server (same vite.config.ts as `npm run dev`) on the first free
// port at or after the preferred one, so the harness never collides with a running dev server.
import { realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const FRONTEND_ROOT = fileURLToPath(new URL('../..', import.meta.url));
// A git worktree often symlinks node_modules from the main checkout; Vite serves files by their
// real path, so fonts there would 403 (a console error that fails every scenario) unless allowed.
const NODE_MODULES_REAL_PATH = realpathSync(new URL('../../node_modules', import.meta.url));

export async function startViteServer(preferredPort) {
  const server = await createServer({
    root: FRONTEND_ROOT,
    logLevel: 'warn',
    // HMR off: a reload mid-scenario would reset the mock backend. marked is pre-bundled so the
    // first request for the mock module does not trigger a dependency re-optimization reload.
    server: {
      port: preferredPort, strictPort: false, hmr: false,
      fs: { allow: [FRONTEND_ROOT, NODE_MODULES_REAL_PATH] },
    },
    optimizeDeps: { include: ['marked'] },
  });
  await server.listen();
  const baseUrl = server.resolvedUrls?.local?.[0];
  if (!baseUrl) {
    await server.close();
    throw new Error('Vite started but reported no local URL');
  }
  return { baseUrl, close: () => server.close() };
}
