#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
# SPDX-License-Identifier: MIT

# Professional release script for cargo-quality
# Runs all local checks, bumps version, creates tag, and pushes

set -euo pipefail

DRY_RUN="${DRY_RUN:-0}"

is_dry_run() {
    case "${DRY_RUN,,}" in
        1|true|yes|on) return 0 ;;
        *) return 1 ;;
    esac
}

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_ok() { echo -e "${GREEN}[OK]${NC} $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; }
log_err() { echo -e "${RED}[ERR]${NC} $*"; }

usage() {
    cat <<EOF
Usage: $0 [patch|minor|major|<version>]

Bumps version, runs all checks, creates tag, and pushes to trigger CI release.

Examples:
  $0 patch          # 0.6.0 -> 0.6.1
  $0 minor          # 0.6.0 -> 0.7.0
  $0 major          # 0.6.0 -> 1.0.0
  $0 0.6.5          # explicit version

Environment:
  DRY_RUN=1         # Show what would be done without executing
EOF
}

get_current_version() {
    grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/'
}

bump_version() {
    local current=$1
    local bump_type=$2

    IFS='.' read -r major minor patch <<< "$current"

    case $bump_type in
        patch)  patch=$((patch + 1)) ;;
        minor)  minor=$((minor + 1)); patch=0 ;;
        major)  major=$((major + 1)); minor=0; patch=0 ;;
        *)      # explicit version
            if [[ $bump_type =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
                echo "$bump_type"
                return
            else
                log_err "Invalid version format: $bump_type"
                exit 1
            fi
            ;;
    esac
    echo "${major}.${minor}.${patch}"
}

run_checks() {
    log_info "Running local quality checks..."

    log_info "cargo +nightly fmt --check"
    cargo +nightly fmt --all -- --check

    log_info "cargo clippy --all-targets --all-features -- -D warnings"
    cargo clippy --all-targets --all-features -- -D warnings -W clippy::pedantic -W clippy::nursery 2>/dev/null

    log_info "cargo test --all-features"
    cargo test --quiet --all-features 2>/dev/null

    if command -v cargo-nextest >/dev/null 2>&1; then
        log_info "cargo nextest run --all-features"
        cargo nextest run --all-features 2>/dev/null
    fi

    log_info "cargo doc --no-deps --all-features"
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features 2>/dev/null

    log_info "cargo audit"
    cargo audit 2>/dev/null

    log_info "cargo qual check src/"
    cargo run --quiet --bin cargo-qual -- check src/ 2>/dev/null

    log_ok "All checks passed"
}

update_cargo_toml() {
    local new_version=$1
    log_info "Updating Cargo.toml to version $new_version"
    if is_dry_run; then
        log_warn "DRY RUN: would update Cargo.toml version to $new_version"
        return
    fi
    sed -i.bak "s/^version = \".*\"/version = \"$new_version\"/" Cargo.toml
    rm -f Cargo.toml.bak
}

generate_changelog() {
    log_info "Generating changelog with git-cliff"
    if is_dry_run; then
        log_warn "DRY RUN: would run git-cliff"
        return
    fi
    cargo install git-cliff --locked 2>/dev/null || true
    git cliff --config cliff.toml --verbose -o CHANGELOG.md
}

commit_and_tag() {
    local version=$1
    local tag="v$version"

    log_info "Committing changes and creating tag $tag"

    if is_dry_run; then
        log_warn "DRY RUN: would commit Cargo.toml CHANGELOG.md and create tag $tag"
        return
    fi

    git add Cargo.toml CHANGELOG.md
    git commit -m "chore(release): $version"
    git tag -a "$tag" -m "Release $tag"
    log_ok "Created tag $tag"
}

push_changes() {
    local tag="v$1"

    log_info "Pushing to origin..."
    if is_dry_run; then
        log_warn "DRY RUN: would push commit and tag $tag"
        return
    fi

    git push origin main
    git push origin "$tag"
    log_ok "Pushed commit and tag $tag"
}

main() {
    local bump_arg=${1:-patch}

    if [[ $bump_arg == "-h" || $bump_arg == "--help" ]]; then
        usage
        exit 0
    fi

    log_info "Starting release process..."

    # Check we're on main
    local branch
    branch=$(git branch --show-current)
    if [[ $branch != "main" ]]; then
        log_err "Not on main branch (current: $branch). Switch to main first."
        exit 1
    fi

    # Check working tree is clean
    if [[ -n $(git status --porcelain) ]]; then
        log_err "Working tree not clean. Commit or stash changes first."
        git status --short
        exit 1
    fi

    local current_version
    current_version=$(get_current_version)
    log_info "Current version: $current_version"

    local new_version
    new_version=$(bump_version "$current_version" "$bump_arg")
    log_info "New version: $new_version"

    if is_dry_run; then
        log_warn "=== DRY RUN MODE ==="
    fi

    # Run all checks
    run_checks

    # Update version
    update_cargo_toml "$new_version"

    # Generate changelog
    generate_changelog

    # Commit and tag
    commit_and_tag "$new_version"

    # Push
    push_changes "$new_version"

    log_ok "Release $new_version initiated!"
    log_info "CI will now build, create GitHub Release, and publish to crates.io"
    log_info "Monitor: https://github.com/RAprogramm/cargo-quality/actions"
}

main "$@"