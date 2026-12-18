/// <reference types="vitest/config" />
import { cpSync, createReadStream, existsSync, statSync } from 'node:fs'
import { join, normalize, resolve, sep } from 'node:path'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'

// Must match EXCALIDRAW_ASSET_DIRECTORY_NAME in src/excalidrawAssetPath.ts.
const EXCALIDRAW_ASSET_DIRECTORY_NAME = 'excalidraw-assets'
const EXCALIDRAW_FONTS_PACKAGE_DIRECTORY = 'node_modules/@excalidraw/excalidraw/dist/prod/fonts'
const BUILD_OUTPUT_DIRECTORY = 'dist'

// Excalidraw loads its fonts by URL at runtime; without local copies it falls back to a CDN,
// which the app's CSP blocks. Serve them in dev and copy them into the build output.
function excalidrawLocalFontsPlugin(): Plugin {
  let excalidrawFontsSourceDirectory = resolve(EXCALIDRAW_FONTS_PACKAGE_DIRECTORY)
  let resolvedBuildOutputDirectory = resolve(BUILD_OUTPUT_DIRECTORY)
  const servedFontsUrlPrefix = `/${EXCALIDRAW_ASSET_DIRECTORY_NAME}/fonts/`

  return {
    name: 'syllepsis-excalidraw-local-fonts',
    configResolved(config) {
      excalidrawFontsSourceDirectory = resolve(config.root, EXCALIDRAW_FONTS_PACKAGE_DIRECTORY)
      resolvedBuildOutputDirectory = resolve(config.root, config.build.outDir)
    },
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const requestPath = request.url?.split('?')[0] ?? ''
        if (!requestPath.startsWith(servedFontsUrlPrefix)) return next()
        const relativeFontPath = normalize(decodeURIComponent(requestPath.slice(servedFontsUrlPrefix.length)))
        const fontFilePath = join(excalidrawFontsSourceDirectory, relativeFontPath)
        // Refuse path traversal out of the fonts directory.
        if (!fontFilePath.startsWith(excalidrawFontsSourceDirectory + sep)) return next()
        if (!existsSync(fontFilePath) || !statSync(fontFilePath).isFile()) return next()
        response.setHeader('Content-Type', 'font/woff2')
        createReadStream(fontFilePath).pipe(response)
      })
    },
    // writeBundle, not closeBundle: vitest also fires closeBundle (with a dummy outDir) when it
    // shuts down its dev server, which would litter the frontend directory.
    writeBundle() {
      cpSync(
        excalidrawFontsSourceDirectory,
        join(resolvedBuildOutputDirectory, EXCALIDRAW_ASSET_DIRECTORY_NAME, 'fonts'),
        { recursive: true, dereference: true },
      )
    },
  }
}

// https://vite.dev/config/
export default defineConfig({
  plugins: [react(), excalidrawLocalFontsPlugin()],
  // Tauri dev server: don't open the browser and disable HMR polling on macOS.
  server: {
    port: 5173,
    strictPort: true,
    open: false,
    watch: {
      // Use polling on macOS to avoid inotify issues within the Tauri dev runner.
      usePolling: false,
    },
  },
  // Ensure the app loads assets correctly from the Tauri webview.
  base: './',
  build: {
    outDir: BUILD_OUTPUT_DIRECTORY,
  },
  test: {
    setupFiles: ['./src/test/configureTestingLibrary.ts', './src/test/quietJsdomCanvas.ts'],
  },
})
