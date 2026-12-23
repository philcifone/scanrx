// Vite config for the ScanRx web GUI (copied from photoRx).
//
// `npm run build` writes dist/, which build.rs in crates/scanrx embeds into
// the binary. `npm run dev` serves the UI with hot reload on :5176 and
// proxies /api to the development server (`just serve`, port 7171).
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const api = process.env.SCANRX_API ?? 'http://127.0.0.1:7171';

export default defineConfig({
  plugins: [svelte()],
  // rx-ui, the family's shared web package, ships its source: compiled
  // with the app's own code, not pre-bundled as a dependency.
  optimizeDeps: { exclude: ['rx-ui'] },
  build: {
    target: 'es2022',
    // Browsers to build CSS for; the minifier adds the vendor prefixes
    // (Safari's -webkit-backdrop-filter) itself. See glitchRx's note.
    cssTarget: ['chrome111', 'firefox113', 'safari16.2', 'ios16.2'],
    // Fonts as files, not inlined data URIs.
    assetsInlineLimit: 0,
  },
  server: {
    host: '0.0.0.0',
    port: 5176,
    proxy: { '/api': api },
  },
});
