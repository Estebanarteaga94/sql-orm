#!/usr/bin/env bash
# Run after the static-sql tests, which populate Cargo's offline cache.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
consumer=$(mktemp -d)
trap 'rm -rf "$consumer"' EXIT
cd "$consumer"
mkdir src
echo 'fn main() {}' > src/main.rs
cp "$root/Cargo.lock" .
cp "$root/crates/sql-orm-sqlserver/tests/fixtures/static_catalog/model_snapshot.json" .
cat > Cargo.toml <<TOML
[package]
name = "static-catalog-consumer"
version = "0.1.0"
edition = "2024"

[build-dependencies]
sql-orm-sqlserver = { path = "$root/crates/sql-orm-sqlserver", features = ["static-sql"] }
TOML
cat > build.rs <<'RUST'
use sql_orm_sqlserver::static_sql::Catalog;

fn main() {
    let catalog = Catalog::from_json(include_str!("model_snapshot.json")).unwrap();
    catalog.check("SELECT c.[apellído] FROM sales.customers AS c", 0, "dbo").unwrap();
}
RUST
verify_rebuild() {
    cargo check --offline
    # Change only the snapshot. A cached success would miss the renamed column.
    sed -i 's/apellído/surname/g' model_snapshot.json
    if cargo check --offline > build.log 2>&1; then
        echo "expected the catalog change to invalidate the build" >&2
        exit 1
    fi
    grep -Fq "unknown column 'c.apellído'" build.log || { cat build.log >&2; exit 1; }
}
verify_rebuild

# Check the public macro independently: no build script tracks the file here.
rm build.rs
cp "$root/crates/sql-orm-sqlserver/tests/fixtures/static_catalog/model_snapshot.json" .
sed -i '/^\[build-dependencies\]/,$d' Cargo.toml
cat >> Cargo.toml <<TOML
[dependencies]
sql-orm = { path = "$root/crates/sql-orm", features = ["static-sql"] }
TOML
cat > src/main.rs <<'RUST'
use sql_orm::prelude::*;

#[derive(FromRow)]
struct Customer { surname: String }

fn query(db: &impl DbContext) -> RawQuery<Customer> {
    sql!(db, Customer, "SELECT c.[apellído] AS surname FROM sales.customers AS c")
}

fn main() {}
RUST
verify_rebuild
