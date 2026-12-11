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

[features]
pool-bb8 = ["storage/pool-bb8"]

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
sql-orm-test-domain = { path = "$root/tests/fixtures/domain" }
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
cp "$root/crates/sql-orm/tests/ui/support/employee_policy_map.rs" models/src/employee_config.rs
echo 'pub mod employee_config;' >> models/src/lib.rs
cat > src/lib.rs <<'RUST'
extern crate storage as sql_orm;
use models::employee_config::{Employee, EmployeeFields};
use storage::FieldPredicateExt;

use models::employee_config::EmployeeMap;
use storage::prelude::*;

#[derive(DbContext)]
pub struct MixedDb {
    pub employees: MappedDbSet<EmployeeMap>,
    pub items: DbSet<models::Item>,
}

pub async fn employees(db: &MixedDb, id: i64) -> Result<Vec<Employee>, OrmError> {
    db.employees.query().filter(Employee::id.gte(id)).order_by(Employee::name.asc()).all().await
}

pub fn employee_filter(id: i64) -> storage::query::Predicate {
    Employee::id.eq(id)
}

pub mod alternate {
    use models::employee_config::Employee;
    use storage::prelude::*;

    pub struct DirectoryMap;
    #[entity_mapping(Employee)]
    impl EntityConfiguration<Employee> for DirectoryMap {
        fn configure(b: &mut EntityBuilder<Employee>) {
            b.has_key::<i64>(Employee::id).column_name("directory_id");
            b.property::<Option<String>>(Employee::name);
            b.property::<bool>(Employee::active);
        }
    }
}

pub fn directory_filter(id: i64) -> storage::query::Predicate {
    use alternate::DirectoryFields;
    <Employee as DirectoryFields>::id.eq(id)
}

pub fn items(set: &storage::DbSet<models::Item>, id: i64) -> storage::DbSetQuery<models::Item> {
    storage::query! {
        from item: models::Item in (set.query());
        where item.id >= @id && (item.label is null || item.label is not null);
        order by item.id asc;
        take 1;
    }
}
RUST
mkdir -p src/bin
{ echo 'extern crate storage as sql_orm;'; cat "$root/crates/sql-orm/tests/ui/relationship_methods_valid.rs"; } > src/bin/relationship_methods.rs
cargo check --offline --bins --lib

cat > src/bin/model_snapshot.rs <<'RUST'
fn main() {
    print!("{}", storage::model_snapshot_json_from_source::<query_consumer::MixedDb>().unwrap());
}
RUST
cargo run --offline --locked --manifest-path "$root/Cargo.toml" -p sql-orm-cli -- \
    migration add MixedPolicies --snapshot-bin model_snapshot --manifest-path "$consumer/Cargo.toml"
up_sql=(migrations/*/up.sql)
grep -Fq 'CREATE TABLE [dbo].[sql_orm_map006_employees]' "${up_sql[@]}"
grep -Fq 'CREATE TABLE [dbo].[items]' "${up_sql[@]}"
for column in tenant_id created_by updated_by deleted_by; do
    grep -Fq "[$column]" "${up_sql[@]}"
done
