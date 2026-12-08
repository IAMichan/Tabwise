// The interface's shared state (Svelte 5 runes): the settings and what the app knows about this computer. Each window
// has its own copy; the truth lives in Rust and comes in through the "settings-changed" event.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AutocompleteSettings } from "./autocomplete";

export interface Settings {
  /// "" follows the system; otherwise en, nl, de, fr or es.
  appLanguage: string;
  autocomplete: AutocompleteSettings;
  /// A newer release installs by itself when the PC is left alone for two minutes; off, it waits in the tray menu.
  installUpdates: boolean;
}

export interface AppInfo {
  version: string;
  /// True when autocomplete in other apps works on this computer (Windows).
  autocomplete: boolean;
  /// Why it does not, when it does not.
  autocompleteNote: string;
}

class AppState {
  info = $state<AppInfo | null>(null);
  settings = $state<Settings | null>(null);
  error = $state<string | null>(null);

  async start() {
    try {
      [this.info, this.settings] = await Promise.all([invoke<AppInfo>("app_info"), invoke<Settings>("settings_get")]);
    } catch (e) {
      this.error = String(e);
    }
    listen<Settings>("settings-changed", (e) => (this.settings = e.payload));
  }

  /// Saves a change to the settings and keeps what Rust made of it.
  async saveSettings(patch: Partial<Settings>) {
    if (!this.settings) return;
    this.settings = await invoke<Settings>("settings_save", { settings: { ...this.settings, ...patch } });
  }
}

export const appState = new AppState();
