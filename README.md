<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.png">
    <img src="docs/logo.png" width="128" height="128" alt="Tabwise">
  </picture>
</p>

# Tabwise

[![macOS](https://github.com/IAMichan/Tabwise/actions/workflows/macos.yml/badge.svg)](https://github.com/IAMichan/Tabwise/actions/workflows/macos.yml)
[![Windows](https://github.com/IAMichan/Tabwise/actions/workflows/windows.yml/badge.svg)](https://github.com/IAMichan/Tabwise/actions/workflows/windows.yml)
[![Release](https://img.shields.io/github/v/release/IAMichan/Tabwise?include_prereleases)](https://github.com/IAMichan/Tabwise/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

Suggestions as you type, in any Mac app (and on Windows). A model on your Mac reads the sentence you are writing and shows how it goes
on as gray text at the cursor. **Tab** takes the next word, **⇧Tab** the whole suggestion, and typing what it says keeps
the rest. By default nothing you type leaves your Mac; a model API or your subscription only runs when you choose one.

Tabwise is the autocomplete of [Nook](https://github.com/IAMichan/Nook) as an app of its own: a small menu bar
app without the rest of Nook. Nook keeps its own copy.

## What it does

- Inline suggestions in any app, with the font, size and color of the text you type in.
- Local by default: a GGUF model through `llama.cpp` on Metal, or an MLX model. It finds the models already on your Mac
  (Nook's GGUF and MLX models, LM Studio's, the Hugging Face and llama.cpp caches), or downloads a recommended one in
  Settings.
- Or a model outside this Mac, when you choose one: a model API with your own key (Anthropic, OpenAI, Gemini, Mistral,
  OpenRouter and more), Ollama or LM Studio, or your Claude or ChatGPT subscription through Claude Code or Codex.
- Instructions for all apps, per app and per website; apps and sites can be turned off one by one.
- Context from the window you write in (the mail you reply to, the chat), the window title, and optionally the
  clipboard.
- **About you**: facts you write about yourself; the ones that fit what you are writing go along.
- Learns from your own writing, encrypted on this Mac (the key lives in your Keychain), and can train a personal model
  (a LoRA adapter) on it, on this Mac.
- An emoji picker (`:smile`), typo fixes, other words for a selected word, and statistics.
- Pauses on battery by default, or runs lighter there.

See [docs/AUTOCOMPLETE.md](docs/AUTOCOMPLETE.md) for how it works.

## Windows

[`windows/`](windows/README.md) holds the Windows version: a tray app built with Tauri 2, Rust and Svelte, taken from
Nook's Windows app with its history. It uses a model served by Ollama or LM Studio on your PC instead of `llama.cpp`,
and is built and tested on Windows in CI. See [windows/README.md](windows/README.md) to build, run and test it.

## Download

Ready builds are on the [Releases](https://github.com/IAMichan/Tabwise/releases) page: a `.dmg` (and `.zip`) for Macs
with Apple silicon and a Windows installer. No Xcode needed. The release notes say how to open a build the first time.

Once installed, Tabwise keeps itself up to date: it checks every six hours, downloads a new version in the background
and installs it when you have not used your computer for two minutes, then starts again. Updating needs no click and
keeps your permissions. Want it right away? **Update to …** in the menu bar menu (Mac) or the tray menu (Windows). To
choose for yourself, turn off **Install updates automatically** in Settings › General; new versions then wait in that
menu. Each update is checked against the key it was signed with before it installs (Mac:
[Sparkle](https://sparkle-project.org), Windows: Tauri's updater).

Releases make themselves. Every pull request merged into `main` that changes the apps becomes a release: one patch up
(0.2.0 › 0.2.1), or a minor or major step with the label `release: minor` or `release: major`; `release: skip` ships
nothing, and changes to docs, scripts or `.github` never do. The workflow tests and builds both apps on GitHub, signs
the Mac app, lists the merged pull requests in the notes and publishes everything with checksums
(`.github/workflows/release.yml`). By hand: **Actions › Release › Run workflow**, with a version (`0.3.0-beta.1` for a
pre-release) or empty for the next patch.

Release builds are signed with one stable self-signed identity (the secrets `MACOS_SIGNING_P12` and
`MACOS_SIGNING_P12_PASSWORD`, made with `scripts/make-release-identity.sh --upload`), so updates keep the permissions
you granted. With a Developer ID and notary secrets it is notarized instead; see the top of the workflow.

## Requirements

- macOS 15 or later, Apple silicon recommended.
- Xcode 27 and [XcodeGen](https://github.com/yonaskolb/XcodeGen) (`brew install xcodegen`).

## Build and run

```sh
xcodegen
open Tabwise.xcodeproj
```

Or from the command line:

```sh
xcodegen
xcodebuild -project Tabwise.xcodeproj -scheme Tabwise -configuration Release \
  -derivedDataPath .build/DerivedData -skipMacroValidation build
open ".build/DerivedData/Build/Products/Release/Tabwise.app"
```

MLX's Hugging Face loader is a Swift macro: Xcode asks once to trust it, and `xcodebuild` needs
`-skipMacroValidation`.

`xcodegen` runs `Config/local-signing.sh` first: with an Apple Development certificate in your keychain, builds are
signed with it, so macOS keeps the permissions you grant across builds. Without one the app is signed ad hoc and macOS
asks again after every build.

On first launch, Settings opens. Turn autocomplete on and allow:

- **Accessibility** — to read the field you type in and type the words you take.
- **Input Monitoring** — to follow your keys (listen only; it never holds a key back).
- **Screen Recording** (optional) — to read the text around the field, such as the message you reply to.

Tabwise was called Nook Autocomplete before. Its first launch takes that version's data along
(`Application Support/Nook Autocomplete` moves to `Application Support/Tabwise`, settings are copied, Keychain items are
read once and saved under the new name; `LegacyData`). macOS ties permissions to the bundle id, so they have to be
granted again; the old `Nook Autocomplete` entries in System Settings can be removed.

## Test

```sh
xcodegen
xcodebuild -project Tabwise.xcodeproj -scheme Tabwise -derivedDataPath .build/DerivedData \
  -skipMacroValidation test
```

The tests compile the sources straight into the test bundle, so no app is launched: they never start the key listener
or open a window.

## Layout

| Folder | What is in it |
| --- | --- |
| `Sources/App` | The menu bar app: its icon and menu, and the Settings window. |
| `Sources/Engine` | Autocomplete itself: key listener, field reader, prompt, `llama.cpp` engine, overlay, learning. |
| `Sources/MLX` | MLX models: downloading and loading them, the MLX engine, and training the personal adapter. |
| `Sources/Remote` | Models outside this Mac: model APIs, servers on this Mac, and your subscription through its agent. |
| `Sources/Settings` | The Settings pages. |
| `Sources/Support` | Texts in five languages (en, nl, de, fr, es), theme and settings components, permissions, storage. |
| `Tests` | Unit tests for the engine and the texts. |
| `windows` | The Windows app (Tauri 2): see [windows/README.md](windows/README.md). |

## Contributing

Issues and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md). Report security problems privately, as [SECURITY.md](SECURITY.md) describes.

## License

MIT, like Nook. `llama.cpp` (via [llama.swift](https://github.com/mattt/llama.swift)) and
[MLX Swift LM](https://github.com/ml-explore/mlx-swift-lm) are MIT licensed; Hugging Face's
[swift-huggingface](https://github.com/huggingface/swift-huggingface) and
[swift-transformers](https://github.com/huggingface/swift-transformers) are Apache-2.0.
