#!/usr/bin/env bash
# Installs Tabwise on Omarchy (Arch + Hyprland) or another Arch system with fcitx5:
#   - the daemon (`tabwise daemon`, Rust) in ~/.local/bin, started by a systemd user service
#   - the fcitx5 addon (C++) in /usr/lib/fcitx5 (needs sudo)
#   - Chromium's Wayland input-method flags, so suggestions also work in the browser
# Run from the repository: bash native/scripts/install-omarchy.sh        (bash … --uninstall to remove it)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
unit="$HOME/.config/systemd/user/tabwise.service"
flags="$HOME/.config/chromium-flags.conf"

restart_fcitx() {
    local cmd pid unit
    pid="$(pgrep -xo fcitx5 || true)"
    # Omarchy runs fcitx5 as a systemd user service (omarchy-fcitx5.service, Restart=always): restart that. A second
    # fcitx5 with --replace would make the service's one exit, and systemd would start it again and replace ours.
    unit="$(sed -n 's|^0::.*/\([^/]*\.service\)$|\1|p' "/proc/$pid/cgroup" 2>/dev/null || true)"
    if [[ -n "$unit" ]] && systemctl --user restart "$unit" 2>/dev/null; then
        return
    fi
    cmd="$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null || true)"
    [[ -z "$cmd" ]] && cmd="fcitx5 -d"
    [[ "$cmd" != *" -d"* ]] && cmd="$cmd -d"
    [[ "$cmd" != *"--replace"* && "$cmd" != *" -r"* ]] && cmd="$cmd --replace"
    # Started by Hyprland, so fcitx5 gets the session's environment and outlives this script. Hyprland 0.57+ has a Lua
    # config and `hyprctl dispatch` takes Lua there; older versions take `dispatch exec <command>`.
    if command -v hyprctl >/dev/null && hyprctl version >/dev/null 2>&1; then
        if [[ "$(hyprctl eval "hl.exec_cmd([[$cmd]])" 2>&1)" != ok* ]]; then
            hyprctl dispatch exec "$cmd" >/dev/null
        fi
    else
        setsid $cmd >/dev/null 2>&1 &
    fi
}

if [[ "${1:-}" == "--uninstall" ]]; then
    systemctl --user disable --now tabwise.service 2>/dev/null || true
    rm -f "$unit" "$HOME/.local/bin/tabwise"
    sudo rm -f /usr/lib/fcitx5/libtabwise.so /usr/share/fcitx5/addon/tabwise.conf
    restart_fcitx
    echo "Tabwise removed. Models and settings stay in ~/.local/share/tabwise and ~/.config/tabwise."
    exit 0
fi

echo "==> packages"
need=(cmake gcc pkgconf)
command -v cargo >/dev/null || need+=(rust)
gpu="$(lspci -nn 2>/dev/null | grep -Ei 'vga|3d|display' || true)"
grep -qi intel <<<"$gpu" && need+=(vulkan-intel)
grep -qiE 'amd|ati' <<<"$gpu" && need+=(vulkan-radeon)
grep -qi nvidia <<<"$gpu" && need+=(nvidia-utils)
sudo pacman -S --needed --noconfirm "${need[@]}" vulkan-icd-loader

echo "==> daemon (cargo build --release)"
(cd "$here" && cargo build --release -p tabwise)
install -Dm755 "$here/target/release/tabwise" "$HOME/.local/bin/tabwise"

echo "==> fcitx5 addon"
cmake -S "$here/fcitx5" -B "$here/fcitx5/build" -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_BUILD_TYPE=Release >/dev/null
cmake --build "$here/fcitx5/build" -j"$(nproc)"
sudo cmake --install "$here/fcitx5/build" >/dev/null

echo "==> service"
mkdir -p "$(dirname "$unit")"
cat > "$unit" <<EOF
[Unit]
Description=Tabwise (suggestions as you type)
After=graphical-session.target
PartOf=graphical-session.target

[Service]
ExecStart=%h/.local/bin/tabwise daemon
Restart=on-failure
RestartSec=2
Nice=-2

[Install]
WantedBy=graphical-session.target
EOF
systemctl --user daemon-reload
systemctl --user enable tabwise.service >/dev/null 2>&1
systemctl --user restart tabwise.service

echo "==> chromium input method flags"
touch "$flags"
grep -q -- '--enable-wayland-ime' "$flags" || echo '--enable-wayland-ime' >> "$flags"
grep -q -- '--wayland-text-input-version' "$flags" || echo '--wayland-text-input-version=3' >> "$flags"

echo "==> restarting fcitx5"
restart_fcitx

echo
echo "Tabwise is installed. The first start downloads llama.cpp and a model (about 1 GB):"
echo "  journalctl --user -u tabwise -f      # or: tail -f ~/.local/share/tabwise/tabwise.log"
echo "Restart Chromium once so it picks up the input method flags."
echo "Tab: next word   Shift+Tab: whole suggestion   Esc: away   Settings: ~/.config/tabwise/config.toml"
