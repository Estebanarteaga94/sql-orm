#!/usr/bin/env bash
set -euo pipefail
root=$(git rev-parse --show-toplevel)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
consumer=$(mktemp -d)
trap 'rm -rf "$consumer"' EXIT
cd "$consumer"
mkdir -p src models/src
cp "$root/Cargo.lock" .
cat > Cargo.toml <<TOML
[package]
name = "query-consumer"
version = "0.1.0"
edition = "2024"

[dependencies]
storage = { package = "sql-orm", path = "$root/crates/sql-orm" }
models = { path = "models" }
TOML
cat > models/Cargo.toml <<TOML
[package]
name = "models"
version = "0.1.0"
edition = "2024"

[dependencies]
sql-orm = { path = "$root/crates/sql-orm" }
TOML
cat > models/src/lib.rs <<'RUST'
use sql_orm::prelude::*;

#[derive(Entity, Clone, Debug)]
pub struct Item {
    #[orm(primary_key)]
    pub id: i64,
    pub label: Option<String>,
}
RUST
cat > src/lib.rs <<'RUST'
pub fn items(set: &storage::DbSet<models::Item>, id: i64) -> storage::DbSetQuery<models::Item> {
    storage::query! {
        from item: models::Item in (set.query());
        where item.id >= @id && (item.label is null || item.label is not null);
        order by item.id asc;
        take 1;
    }
}
RUST
cargo check --offline
