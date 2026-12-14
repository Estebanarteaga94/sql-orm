#!/usr/bin/env bash
set -euo pipefail
: "${DATABASE_URL:?Set DATABASE_URL to an empty disposable SQL Server database}"
root=$(git rev-parse --show-toplevel)
manifest="$root/examples/customer/Cargo.toml"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

cargo test --locked --workspace --manifest-path "$manifest"
cli=(cargo run --locked --manifest-path "$root/Cargo.toml" -p sql-orm-cli --)
"${cli[@]}" migration add CreateCustomers --snapshot-bin model_snapshot --manifest-path "$manifest"
"${cli[@]}" database update --execute
cargo run --locked --manifest-path "$manifest" --bin customer-storage
cargo test --locked --manifest-path "$manifest" --test materialization -- --ignored
cargo test --locked --manifest-path "$manifest" -p customer-rc3 -- --ignored
