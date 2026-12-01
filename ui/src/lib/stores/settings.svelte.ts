import { getSettings, setSettings } from '../api/hosts';

export type ThemePref = 'system' | 'light' | 'dark';

class SettingsStore {
  theme = $state<ThemePref>('system');
  sidebarOpen = $state(true);
  systemDark = $state(true);

  resolved = $derived<'light' | 'dark'>(this.theme === 'system' ? (this.systemDark ? 'dark' : 'light') : this.theme);

  constructor() {
    if (typeof window !== 'undefined' && window.matchMedia) {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      this.systemDark = mq.matches;
      mq.addEventListener('change', (e) => (this.systemDark = e.matches));
    }
  }

  async load() {
    try {
      const s = await getSettings();
      if (s.theme === 'light' || s.theme === 'dark' || s.theme === 'system') this.theme = s.theme;
      if (typeof s.sidebar_open === 'boolean') this.sidebarOpen = s.sidebar_open;
    } catch {
      /* defaults */
    }
  }

  setTheme(t: ThemePref) {
    this.theme = t;
    setSettings({ theme: t }).catch(() => {});
  }
  cycleTheme() {
    this.setTheme(this.theme === 'system' ? 'light' : this.theme === 'light' ? 'dark' : 'system');
  }
  toggleSidebar() {
    this.sidebarOpen = !this.sidebarOpen;
    setSettings({ sidebar_open: this.sidebarOpen }).catch(() => {});
  }
}

export const settings = new SettingsStore();
