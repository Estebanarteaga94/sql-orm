#!/usr/bin/env bash
set -euo pipefail
: "${DATABASE_URL:?Set DATABASE_URL to an empty disposable SQL Server database}"
root=$(git rev-parse --show-toplevel)
manifest="$root/examples/external-mapping/Cargo.toml"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
run_dir=$(mktemp -d)
trap 'rm -rf "$run_dir"' EXIT
cd "$run_dir"
cargo check --locked --manifest-path "$manifest" -p directory-domain
cli=(cargo run --locked --manifest-path "$root/Cargo.toml" -p sql-orm-cli --)
"${cli[@]}" migration add CreateDirectory --snapshot-bin model_snapshot --manifest-path "$manifest"
"${cli[@]}" database update --execute
cargo run --locked --manifest-path "$manifest" --bin directory-storage
