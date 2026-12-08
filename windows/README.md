# Nook Autocomplete for Windows

Suggestions as you type, in any Windows app. A model on your PC, served by [Ollama](https://ollama.com) or
[LM Studio](https://lmstudio.ai), reads the sentence you are writing and shows how it goes on as gray text at the
cursor. **Tab** takes the next word, **Shift+Tab** the whole suggestion, and typing what it says keeps the rest.
Nothing you type leaves your PC.

This is the Windows version of [Nook](https://github.com/IAMichan/Nook)'s Autocomplete Anywhere as an app of its own:
a tray icon and a Settings window, built with Tauri 2, Rust and Svelte 5. The code came from Nook's `apps/tauri` with
its history; Nook keeps its own copy.

> **Status:** compiled and unit-tested in CI on Windows, but not yet tried on a real Windows PC.

## Requirements

- Windows 10 or 11 with the WebView2 runtime (part of Windows 11).
- [Rust](https://rustup.rs) (stable, MSVC toolchain) and Node.js 22 or later.
- Ollama or LM Studio with a small model, for example Qwen 3 (4B): `ollama pull qwen3:4b`.

## Build and run

```powershell
cd windows
npm ci
npm run tauri dev      # runs the app with the Vite dev server
npm run tauri build    # an installer (NSIS) under target/release/bundle
```

On first launch the Settings window opens. Turn autocomplete on; the app finds a model on Ollama (or LM Studio) by
itself. Closing the window keeps the app in the tray; quit it from the tray menu.

## Settings

- **Server:** Automatic (Ollama when it answers, otherwise LM Studio), Ollama or LM Studio.
- **Model:** Automatic picks a small chat model from the server, or choose one.
- **Addresses:** Ollama defaults to `OLLAMA_HOST` or `http://localhost:11434`, LM Studio to `http://localhost:1234`.
  Both can be changed in Settings.
- Per-app and per-website rules, instructions, learning from your writing, emoji, spelling, keys and statistics, as in
  Nook.

Settings and data live in `%APPDATA%\Nook Autocomplete` (set `NOOK_AUTOCOMPLETE_HOME` to use another folder). Writing
samples are encrypted with a key in the Windows Credential Manager (`nl.imdigital.nook-autocomplete`).

## Test

```sh
cd windows
npm ci && npm run check && npm test && npm run build   # the frontend; build it before cargo
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The Rust workspace also builds and tests on macOS and Linux: there the Windows platform layer (keyboard hook, UI
Automation, `SendInput`, the ghost window) is replaced by a stub that reports that autocomplete in other apps only
works on Windows, so the core logic and the Playground can be tested anywhere. `cargo` needs `dist/` from
`npm run build`, since Tauri embeds the frontend.

## Layout

| Folder | What is in it |
| --- | --- |
| `core` | `autocomplete-core`: the platform-free logic (suggestions, prompt, privacy, rules, stats, session, emoji, spelling, learning, the Ollama/LM Studio engine) and the small parts of Nook it needs (paths, secrets, texts in five languages, model profiles). |
| `src-tauri` | The Tauri host: tray icon, Settings window, commands, the autocomplete controller and the Windows platform layer (`src/platform/windows`). |
| `src` | The Svelte frontend: the Settings pages, the Playground and the ghost-text window, in en, nl, de, fr and es. |
