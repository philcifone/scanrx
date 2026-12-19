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

# Then `systemctl --user enable --now scanrx.service`; the token is in
# ~/.local/share/scanrx/token.
# Install for daily use: the binary in ~/.local/bin, a token and the systemd user service (not started).
install: build-all
    install -Dm755 target/release/scanrx ~/.local/bin/scanrx
    install -d -m700 ~/.local/share/scanrx
    [ -s ~/.local/share/scanrx/token ] || (umask 077 && head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n' > ~/.local/share/scanrx/token)
    install -Dm644 packaging/systemd/scanrx.service ~/.config/systemd/user/scanrx.service
    systemctl --user daemon-reload
    @echo "installed; start it with: systemctl --user enable --now scanrx.service"
