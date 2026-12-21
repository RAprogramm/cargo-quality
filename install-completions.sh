#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
# SPDX-License-Identifier: MIT

set -e

SHELL_NAME="${1:-}"

if [ -z "$SHELL_NAME" ]; then
    echo "Usage: $0 <shell>"
    echo "Supported shells: bash, fish, zsh, powershell, elvish, nushell"
    exit 1
fi

case "$SHELL_NAME" in
    bash)
        COMP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions"
        mkdir -p "$COMP_DIR"
        cargo qual completions bash > "$COMP_DIR/cargo-qual"
        echo "✓ Bash completions installed to: $COMP_DIR/cargo-qual"
        echo "  Restart your shell or run: source $COMP_DIR/cargo-qual"
        ;;
    fish)
        COMP_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/fish/completions"
        mkdir -p "$COMP_DIR"
        cargo qual completions fish > "$COMP_DIR/cargo.fish"
        echo "✓ Fish completions installed to: $COMP_DIR/cargo.fish"
        echo "  Completions will be available in new fish sessions"
        ;;
    zsh)
        COMP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/zsh/site-functions"
        mkdir -p "$COMP_DIR"
        cargo qual completions zsh > "$COMP_DIR/_cargo-qual"
        echo "✓ Zsh completions installed to: $COMP_DIR/_cargo-qual"
        echo "  Restart your shell or run: autoload -U compinit && compinit"
        ;;
    powershell)
        if command -v pwsh &> /dev/null; then
            # shellcheck disable=SC2016
            PROFILE_DIR=$(pwsh -NoProfile -Command 'Split-Path $PROFILE')
            mkdir -p "$PROFILE_DIR"
            cargo qual completions powershell > "$PROFILE_DIR/cargo-qual.ps1"
            echo "✓ PowerShell completions installed to: $PROFILE_DIR/cargo-qual.ps1"
            echo "  Add this to your \$PROFILE:"
            echo "    . $PROFILE_DIR/cargo-qual.ps1"
        else
            echo "❌ PowerShell (pwsh) not found"
            exit 1
        fi
        ;;
    elvish)
        COMP_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/elvish/lib"
        mkdir -p "$COMP_DIR"
        cargo qual completions elvish > "$COMP_DIR/cargo-qual.elv"
        echo "✓ Elvish completions installed to: $COMP_DIR/cargo-qual.elv"
        echo "  Add this to your rc.elv:"
        echo "    use cargo-qual"
        ;;
    nu|nushell)
        COMP_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/nushell/completions"
        mkdir -p "$COMP_DIR"
        cargo qual completions nushell > "$COMP_DIR/cargo-qual.nu"
        echo "✓ Nushell completions installed to: $COMP_DIR/cargo-qual.nu"
        echo "  Add this line to your nushell config (nu -c '\$env.config-path'):"
        echo "    use $COMP_DIR/cargo-qual.nu"
        ;;
    *)
        echo "❌ Unsupported shell: $SHELL_NAME"
        echo "Supported: bash, fish, zsh, powershell, elvish, nushell"
        exit 1
        ;;
esac
