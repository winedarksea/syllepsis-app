// jsdom has no 2D canvas: its getContext logs "Not implemented" and returns null on every call, and
// the Graph draws its similarity lines on a canvas each render. Return the same null quietly; the
// app treats it as a WebView that cannot give a context. Tests that need one stub it themselves.
if (typeof HTMLCanvasElement !== 'undefined') {
  HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;
}
