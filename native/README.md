# Tabwise native (Windows and Linux)

A new, fast Tabwise for Windows and Linux. No Ollama, no LM Studio, no web view: llama.cpp (`llama-server`, Vulkan)
runs the model on your GPU, and a small native app does the rest.

- **Windows:** a tray app (one `tabwise.exe`, about 15 MB of memory) with a keyboard hook, UI Automation and its own
  ghost-text window.
- **Linux (Omarchy, Hyprland, any Wayland):** an fcitx5 addon plus a daemon. On Wayland only the input method sees the
  keys and the text around the cursor, so the addon does the typing side and the daemon the model side.

**Tab** takes the next word, **Shift+Tab** the whole suggestion, **Esc** hides it, and typing what it says keeps the
rest. When a suggestion no longer fits where the cursor is, Tab simply goes to the app.

## Why it is fast

| | |
| --- | --- |
| Model on the GPU, loaded once | `llama-server` with Vulkan, warmed up at start so the first suggestion is not slow |
| Base model, no chat | the model continues your text; nothing to read but the text itself |
| Prompt cache | the prompt's start stays the same while you type, so llama.cpp only reads the newest characters |
| Token healing | a half word ("volg") is taken off the prompt and forced back with a short grammar, so the model picks the real word ("volgende") instead of an odd piece ("eling") |
| Cancel on every key | a request is dropped the moment you type on |
| Type-through | typing what the suggestion says needs no model call at all |

Measured on a laptop with an RTX 3050 Ti and Qwen3 1.7B Base: median ~60 ms per suggestion, ~100 ms with token
healing on a half word.

Without a graphics card Tabwise runs Qwen3 0.6B Base on the CPU: median ~130 ms on an Intel Core Ultra 5 225U. Its
integrated graphics are slower than its CPU here (~360 ms with the same model), so `auto` leaves them alone.

## How good it is

`tabwise eval` types the texts in `eval/corpus.txt` (Dutch and English mail, chat and prompts) position by position and
compares every suggestion with what really follows. Qwen3 4B Base on a laptop RTX 3050 Ti:

| Eagerness (tray: Hoeveel suggesties) | Shown at | Right | Wrong | First word | Whole suggestion |
| --- | --- | --- | --- | --- | --- |
| 0.0 | 60% of positions | 82% | 75 | 94 ms | 119 ms |
| 0.1 (Minder) | 63% | 80% | 88 | 90 ms | 115 ms |
| **0.3 (Normaal, default)** | 74% | 72% | 145 | 92 ms | 119 ms |
| 0.6 (Veel) | 86% | 64% | 214 | 103 ms | 146 ms |

At 0.1 chat messages and prompts (informal, hard to predict) rarely get a suggestion, so the default is 0.3.

Other models at eagerness 0.3: Qwen3.5 4B is right more often (score 3.67 against 3.19) but needs 185 ms for the first
word on this GPU; Gemma 4 E2B (2.93) and Gemma 3 4B (2.98) are slower and not better; Qwen3 1.7B (2.30) is the fast
choice at 65 ms. The CUDA build of llama.cpp was no faster than Vulkan, and speculative decoding gave nothing for
suggestions this short.

## Install

**Windows** (no admin rights):

```powershell
cd native
cargo build --release
powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1
```

It installs to `%LOCALAPPDATA%\Programs\Tabwise`, adds a Start menu shortcut and starts at sign-in. The first start
downloads llama.cpp (38 MB) and the model (about 1 GB). A Tabwise made for another llama.cpp release downloads that one at its first start, and goes on with the old one when that fails. `-Uninstall` removes it.

**Omarchy / Arch:**

```sh
bash native/scripts/install-omarchy.sh
```

It installs the packages it needs (Rust, CMake, the Vulkan driver), builds the daemon and the addon, enables a systemd
user service, adds `--enable-wayland-ime` to `~/.config/chromium-flags.conf` and restarts fcitx5. `--uninstall`
removes it. Check it with `tabwise status` and `tabwise ask "Zullen we morgen"`.

## Settings

`%APPDATA%\Tabwise\config.toml` or `~/.config/tabwise/config.toml` (the tray menu opens it on Windows). Changes apply
within a second.

| Setting | |
| --- | --- |
| `model` | `auto`, `qwen3-0.6b`, `qwen3-1.7b`, `gemma3-1b`, `qwen3-4b`, `gemma3-4b`, or a path to a `.gguf` |
| `gpu` | `auto` (a graphics card, or else the CPU, which is faster than integrated graphics), `cpu`, or a device such as `Vulkan1` (listed in `tabwise.log`) |
| `max_words`, `eagerness` | how long and how bold suggestions are |
| `about_me`, `instructions` | a few lines that go along with every suggestion |
| `disabled_apps` | programs where Tabwise stays quiet (`code.exe`, `kitty`, …) |
| `accept_word`, `accept_all` | Windows keys: `Tab`, `Shift+Tab`, `Right`, `End` |
| `linux_display` | `popup` (a small bubble at the cursor) or `inline` (in the text, as preedit) |

## Commands

```
tabwise              Windows: the tray app. Linux: the daemon (also: tabwise daemon)
tabwise bench        how fast suggestions come on this computer
tabwise status       Linux: what the daemon is doing
tabwise ask "text"   Linux: a suggestion from the daemon
```

`TABWISE_HOME` keeps everything in one folder, `TABWISE_MODEL` picks a model for one run, `TABWISE_DEBUG=1` prints the
log, `TABWISE_CAPTURE=1` keeps the Windows ghost text in screenshots.

## Layout

| Folder | |
| --- | --- |
| `engine` | llama.cpp download and process, model catalog and download, prompt, token healing, streaming client, suggestion rules (shared with Tabwise for Windows) |
| `app/src/windows` | hook, UI Automation, `SendInput`, ghost window, tray, controller |
| `app/src/linux` | the daemon and its Unix socket |
| `fcitx5` | the fcitx5 addon (C++) |
| `scripts` | installers |
