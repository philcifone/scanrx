// Light, dark, or the system's (CSS prefers-color-scheme). A choice is
// stored per browser (a display preference, photoRx SPEC D-23) and set on <html>
// as data-theme; System clears it. Copied from photoRx (itself glitchRx's),
// made reactive so the bar's toggle and the settings menu
// always agree.

export type Theme = 'dark' | 'light';
export type ThemeChoice = Theme | 'system';
const KEY = 'scanrx.theme';

/** Bar color per theme (--card), for the browser and iOS status bar. */
const BAR: Record<Theme, string> = { light: '#fbf7ec', dark: '#282828' };

const systemDark = () =>
  typeof matchMedia === 'function' && matchMedia('(prefers-color-scheme: dark)').matches;

/** What is chosen, and what is showing (the same unless System). */
export const theme = $state<{ choice: ThemeChoice; current: Theme }>({
  choice: 'system',
  current: 'light',
});

/** Point the browser's bar color(s) at the theme showing. With System,
 *  each media-specific tag gets its own scheme's color back. */
function syncThemeColor(): void {
  document.querySelectorAll('meta[name="theme-color"]').forEach((m) => {
    const media = m.getAttribute('media') ?? '';
    const own: Theme = media.includes('dark') ? 'dark' : 'light';
    m.setAttribute('content', BAR[theme.choice === 'system' ? own : theme.current]);
  });
}

function apply(): void {
  const root = document.documentElement;
  if (theme.choice === 'system') delete root.dataset.theme;
  else root.dataset.theme = theme.choice;
  theme.current = theme.choice === 'system' ? (systemDark() ? 'dark' : 'light') : theme.choice;
  syncThemeColor();
}

/** Before the app mounts: apply a stored choice, so nothing flashes, and
 *  follow the system while System is chosen. */
export function applySavedTheme(): void {
  try {
    const t = localStorage.getItem(KEY);
    if (t === 'dark' || t === 'light') theme.choice = t;
  } catch {
    // Storage blocked: follow the system.
  }
  apply();
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    if (theme.choice === 'system') apply();
  });
}

/** Light, dark, or back to following the system. */
export function setTheme(choice: ThemeChoice): void {
  try {
    if (choice === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch {
    // Not remembered; fine.
  }
  theme.choice = choice;
  apply();
}
