// Evaluates one expression in the app's WebView over raw CDP and prints the (awaited) result.
// For WebViews where playwright's connectOverCDP fails ("Browser context management is not
// supported", seen on API 35 emulator images). Run `node cdp.mjs setup` or forward the socket first.
// usage: node cdp-raw-eval.mjs '<js expression>'
const pages = await (await fetch('http://127.0.0.1:9222/json')).json();
const page = pages.find((entry) => entry.type === 'page');
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve) => socket.addEventListener('open', resolve));
socket.send(JSON.stringify({
  id: 1,
  method: 'Runtime.evaluate',
  params: { expression: process.argv[2], awaitPromise: true, returnByValue: true, timeout: 1_800_000 },
}));
socket.addEventListener('message', (event) => {
  const message = JSON.parse(event.data);
  if (message.id !== 1) return;
  const result = message.result?.result;
  const value = result?.value ?? message.result?.exceptionDetails ?? message;
  console.log(typeof value === 'string' ? value : JSON.stringify(value, null, 2));
  socket.close();
});
