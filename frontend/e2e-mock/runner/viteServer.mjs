// Starts the app's own Vite dev server (same vite.config.ts as `npm run dev`) on the first free
// port at or after the preferred one, so the harness never collides with a running dev server.
import { realpathSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer, searchForWorkspaceRoot } from 'vite';

const FRONTEND_ROOT = fileURLToPath(new URL('../..', import.meta.url));
// Agent worktrees symlink node_modules from the main checkout; its real path is outside the
// workspace, so Vite would refuse the font files (403, a console error that fails the run).
const SERVED_ROOTS = [searchForWorkspaceRoot(FRONTEND_ROOT), realpathSync(join(FRONTEND_ROOT, 'node_modules'))];

export async function startViteServer(preferredPort) {
  const server = await createServer({
    root: FRONTEND_ROOT,
    logLevel: 'warn',
    // HMR off: a reload mid-scenario would reset the mock backend. marked is pre-bundled so the
    // first request for the mock module does not trigger a dependency re-optimization reload.
    server: { port: preferredPort, strictPort: false, hmr: false, fs: { allow: SERVED_ROOTS } },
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
