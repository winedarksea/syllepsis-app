// Starts the app's own Vite dev server (same vite.config.ts as `npm run dev`) on the first free
// port at or after the preferred one, so the harness never collides with a running dev server.
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const FRONTEND_ROOT = fileURLToPath(new URL('../..', import.meta.url));

export async function startViteServer(preferredPort) {
  const server = await createServer({
    root: FRONTEND_ROOT,
    logLevel: 'warn',
    // HMR off: a reload mid-scenario would reset the mock backend. marked is pre-bundled so the
    // first request for the mock module does not trigger a dependency re-optimization reload.
    server: { port: preferredPort, strictPort: false, hmr: false },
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
