// Classic init script, injected by the runner before any page script: replaces the Tauri IPC
// bridge so the real frontend runs in a plain browser. Handlers live in an ES module so they can
// import npm packages and be unit-tested in Node; invokes wait until it has loaded.
(() => {
  // Init scripts also run in about:blank and other non-app frames; only the app gets the mock.
  if (!/^https?:$/.test(location.protocol)) return;
  const BACKEND_MODULE_PATH = '/e2e-mock/browser/installMockBackend.js';
  const LOGGED_ARGS_MAX_CHARS = 300;
  let nextCallbackId = 1;
  const missingCommands = new Set();
  window.__E2E_MOCK_MISSING_COMMANDS = missingCommands;
  const backendReady = import(BACKEND_MODULE_PATH).then((module) => module.installMockBackend(window));

  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) {
      const id = nextCallbackId++;
      window[`_${id}`] = callback;
      return id;
    },
    unregisterCallback(id) {
      delete window[`_${id}`];
    },
    convertFileSrc(path) {
      return `asset://${path}`;
    },
    async invoke(command, args) {
      // Event listeners only need an id back; the mock never emits backend events.
      if (command.startsWith('plugin:event|')) return nextCallbackId++;
      const backend = await backendReady;
      if (!backend.handles(command)) {
        if (!missingCommands.has(command)) {
          missingCommands.add(command);
          console.warn(`MOCK_MISSING ${command} ${JSON.stringify(args ?? {}).slice(0, LOGGED_ARGS_MAX_CHARS)}`);
        }
      }
      return backend.dispatch(command, args);
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
})();
