# rgl – tiny Windows game launcher (GTK3, Rust)

## Install deps (CachyOS)
    sudo pacman -S --needed rust gtk3 wine
    sudo pacman -S umu-launcher     # optional: Proton-GE via umu (preferred if present)

## Build & install
    cargo build --release
    install -Dm755 target/release/rgl ~/.local/bin/rgl
    install -Dm644 rgl.desktop ~/.local/share/applications/rgl.desktop

## Use
Add -> pick a .exe -> double-click (or Play).
Each game gets its own prefix in ~/.local/share/rgl/prefixes/<name>.
Game list: ~/.config/rgl/games.json (optional "prefix" field per game to override).
Uses `umu-run` (Proton-GE) if installed, otherwise `wine`.
