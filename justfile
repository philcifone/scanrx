# Command runner recipes (https://github.com/casey/just), as photoRx's.

# The gate: format, lints (warnings denied), tests, audit, then the web
# checks. Quiet: one line per step; `VERBOSE=1 just check` for all.
check:
    scripts/check.sh

# Build the web GUI (web/dist), which the next cargo build embeds.
web:
    cd web && npm ci && npm run build

# Release binary (target/release/scanrx).
build:
    cargo build --release

# Release binary with the web GUI embedded.
build-all: web build

# Serve on the LAN at :7171 with a token kept in ./data/token, so the
# address stays the same across restarts. Data goes to ./data.
serve: build-all
    mkdir -p data
    [ -s data/token ] || (head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n' > data/token && chmod 600 data/token)
    target/release/scanrx serve --data ./data --host 0.0.0.0 --port 7171 --token-file data/token

# Frontend hot-reload server on :5176 (0.0.0.0); needs `just serve` on :7171.
web-dev:
    cd web && npm run dev

# The options-round mockups on :5180 (0.0.0.0).
mockups round="main-screen":
    cd docs/options/{{round}} && python -m http.server 5180 --bind 0.0.0.0

# What could move to rx-ui: every `RX-UI:` comment in the apps' web code.
shared:
    @grep -rn --include='*.svelte' --include='*.ts' --include='*.css' 'RX-UI:' web/src ../photoraxia/web/src ../glitcharaxia/web/src ../guiraxia/web/src 2>/dev/null || true

# Run the desktop app (debug build) on a data folder; prints its internal
# address. Leave `data` out for the real one (~/.local/share/scanrx),
# where Keep running is offered.
desktop data="./data": web
    cargo build -p scanrx -p scanrx-desktop
    SCANRX_BIN=target/debug/scanrx target/debug/scanrx-desktop --data {{data}}

# After a release: the pacman package set to it, in ~/aur/scanrx
# (scripts/aur.sh). As photoRx's; nothing is pushed to the AUR.
aur version:
    scripts/aur.sh {{version}}

# Build the desktop app and install it for this user (~/.local), with its
# launcher entry, icon and .snrx type; `just uninstall-desktop` removes
# it. As photoRx's.
install-desktop:
    scripts/install-desktop.sh

uninstall-desktop:
    scripts/install-desktop.sh --remove

# Install the server alone, for a computer that only serves: the binary in
# ~/.local/bin and the systemd user service (not started), the desktop
# app's Keep running unit with this path. It listens on this computer
# only until `open_to_other_devices = true` is in
# ~/.local/share/scanrx/settings.toml (or the desktop app's Settings says
# so); the token is made in ~/.local/share/scanrx/token at its first start.
install: build-all
    install -Dm755 target/release/scanrx ~/.local/bin/scanrx
    install -d -m700 ~/.local/share/scanrx
    install -d ~/.config/systemd/user
    sed "s|/usr/bin/scanrx|$HOME/.local/bin/scanrx|" packaging/systemd/scanrx.service > ~/.config/systemd/user/scanrx.service
    systemctl --user daemon-reload
    @echo "installed; start it with: systemctl --user enable --now scanrx.service"
