#!/bin/sh
# Keep the CLI and the host on the same protocol revision, local to this checkout.
set -eu
cd "$(dirname "$0")/.."
rev=$(sed -n 's/^tear-host = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
[ "${#rev}" -eq 40 ] || { echo "Missing tear-host revision in Cargo.toml" >&2; exit 3; }
root=target/tear-tools
if [ ! -x "$root/bin/tear" ] || ! grep -Fq "$rev" "$root/.crates.toml" 2>/dev/null; then
    cargo install --locked --git https://github.com/anomalyco/tear --rev "$rev" --root "$root" tear-cli
fi
# Compile before Tear starts its host timeout. The protocol uses a dedicated channel.
cargo test --locked --bin runeshot --no-run
exec "$root/bin/tear" test --host 'cargo test --locked --quiet --bin runeshot -- --ignored --exact tear::serve' "$@"
