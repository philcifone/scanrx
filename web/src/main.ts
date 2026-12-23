// Entry point: fonts, global styles, then the app. All fonts are bundled
// and embedded in the binary (no network calls): Young Serif for headings,
// Outfit for text, Courier Prime for monospace, as in glitchRx.
import '@fontsource/young-serif/400.css';
import '@fontsource-variable/outfit/wght.css';
import '@fontsource/courier-prime/400.css';
import './app.css';
import 'rx-ui/depth.css';
import './depth-scanrx.css';

import { mount } from 'svelte';
import App from './App.svelte';
import { applySavedTheme } from './lib/theme.svelte';
import { sendDesktopKey } from './lib/desktop';

applySavedTheme();
// In the desktop app's window, every request carries its key; elsewhere
// this does nothing.
sendDesktopKey();
// iOS shows :active, a key going down, only on a page that listens for touches.
document.addEventListener('touchstart', () => {}, { passive: true });
// Whether someone is moving by Tab, for the flat buttons' focus (depth.css).
addEventListener('keydown', (e) => {
  if (e.key === 'Tab') document.documentElement.dataset.tabbing = '';
});
addEventListener('pointerdown', () => delete document.documentElement.dataset.tabbing, { passive: true });
mount(App, { target: document.getElementById('app')! });
