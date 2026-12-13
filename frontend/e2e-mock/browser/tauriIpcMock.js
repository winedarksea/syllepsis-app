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

  // Android system Back, as Tauri's AppPlugin delivers it: plugin listeners register a Channel
  // per event; a press with any `back-button` channel registered is sent to each of them (with
  // the per-channel message index the Channel class orders by), and with none the activity's
  // default runs, which leaves the app. Scenarios press Back with
  // window.__E2E_MOCK_ANDROID.pressBack() and read the recorded `events`.
  const BACK_BUTTON_EVENT = 'back-button';
  const pluginListenerChannels = new Map();
  const androidEvents = [];
  const registerPluginListener = ({ event, handler }) => {
    const channelId = typeof handler === 'object' ? handler.id : Number(String(handler).replace(/^__CHANNEL__:/, ''));
    if (!pluginListenerChannels.has(event)) pluginListenerChannels.set(event, new Map());
    pluginListenerChannels.get(event).set(channelId, { nextMessageIndex: 0 });
  };
  const removePluginListener = ({ event, channelId }) => pluginListenerChannels.get(event)?.delete(channelId);
  window.__E2E_MOCK_ANDROID = {
    events: androidEvents,
    backListenerCount: () => pluginListenerChannels.get(BACK_BUTTON_EVENT)?.size ?? 0,
    pressBack() {
      const channels = pluginListenerChannels.get(BACK_BUTTON_EVENT);
      if (!channels?.size) {
        androidEvents.push('app exited');
        return 'app exited';
      }
      for (const [channelId, channel] of channels) {
        window[`_${channelId}`]?.({ index: channel.nextMessageIndex++, message: { canGoBack: false } });
      }
      androidEvents.push('back dispatched');
      return 'back dispatched';
    },
  };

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
      if (command === 'plugin:app|register_listener') return registerPluginListener(args);
      if (command === 'plugin:app|remove_listener') return removePluginListener(args);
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
