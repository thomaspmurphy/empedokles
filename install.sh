#!/bin/sh
# Installs empedokles on macOS: https://github.com/thomaspmurphy/empedokles
# Options are passed on to `empedokles setup`, e.g. `sh -s -- --yes`.
set -eu

main() {
    if [ "$(uname -s)" != Darwin ]; then
        echo "This installer is for macOS. On Windows, use install.ps1." >&2
        exit 1
    fi

    url="${EMPEDOKLES_DOWNLOAD_URL:-https://github.com/thomaspmurphy/empedokles/releases/latest/download}/empedokles-macos"
    dir="${EMPEDOKLES_INSTALL_DIR:-$HOME/.local/bin}"
    mkdir -p "$dir"
    new="$dir/.empedokles.new"
    trap 'rm -f "$new"' EXIT

    echo "Downloading empedokles to $dir"
    curl -fsSL "$url" -o "$new"
    chmod +x "$new"
    "$new" --version
    mv -f "$new" "$dir/empedokles"

    # Piped into sh, stdin is this script, so ask questions on the terminal.
    if (: </dev/tty) 2>/dev/null; then
        "$dir/empedokles" setup "$@" </dev/tty
    else
        "$dir/empedokles" setup "$@"
    fi

    case ":$PATH:" in
        *":$dir:"*) ;;
        *) echo "To run empedokles from a terminal, add $dir to your PATH." ;;
    esac
}

main "$@"
