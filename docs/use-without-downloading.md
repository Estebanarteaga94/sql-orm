<a id="instalar-sql-orm-en-otro-proyecto"></a>

# Install sql-orm in another project

Choose a dependency source before configuring entities. The [quickstart](quickstart.md) provides a runnable consumer for both the published release and the development branch.

## crates.io

For a new rc.3 consumer, use `sql-orm = "=0.2.0-rc.3"` and install the matching CLI with `cargo install sql-orm-cli --version '=0.2.0-rc.3' --locked`.

To reproduce the rc.2 quickstart, add these dependencies to a Rust 2024 edition project.

```toml
[dependencies]
sql-orm = "=0.2.0-rc.2"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

<a id="notes"></a>

For connection pooling with a derived context, configure the [consumer feature and pool](transactions.md#pool-support). Keep the application's `Cargo.lock`. [Tested manifest](../examples/quickstart/Cargo.toml) · [rc.2 rustdoc](https://docs.rs/sql-orm/0.2.0-rc.2/sql_orm/)

## CLI

Install the matching CLI to generate and apply migrations.

```sh
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
```

Cargo installs the executable in its binary directory. Run `command -v sql-orm-cli` to see which executable your shell resolves.

<a id="consumir-una-revisión-de-main"></a>

## Pin a development revision

To use external mappings, nested paths and navigation filters from another repository, pin the library and CLI to the same revision. This commit supports `where_missing` on nested paths.

```toml
[dependencies]
sql-orm = { git = "https://github.com/Estebanarteaga94/sql-orm.git", rev = "ece0c0103f6023a13a677dbbd02f065f416660c2" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```sh
cargo install --git https://github.com/Estebanarteaga94/sql-orm.git \
  --rev ece0c0103f6023a13a677dbbd02f065f416660c2 --locked sql-orm-cli
```

When working from a checkout, the [external mapping example](../examples/external-mapping/README.md) uses local path dependencies and runs the CLI with `cargo run`. This also works when a different CLI version is installed.

<a id="basic-consumer-code"></a>

<a id="declarar-el-contexto"></a>

## Declare the context

```rust
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "dbo")]
struct User {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(length = 180)]
    email: String,
}

#[derive(DbContext)]
struct AppDb {
    users: DbSet<User>,
}
```

<a id="migration-snapshot-export"></a>

<a id="exportar-el-modelo-para-migraciones"></a>

## Export the model for migrations

The runnable example exposes its context from the `orm_quickstart` library. Its snapshot binary imports the context and writes the JSON that the CLI consumes.

```rust
use orm_quickstart::AppDb;

fn main() -> Result<(), sql_orm::core::OrmError> {
    println!("{}", sql_orm::model_snapshot_json_from_source::<AppDb>()?);
    Ok(())
}
```

Adjust the import to your library name. From the application directory, run `sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot`. [Snapshot binary](../examples/quickstart/src/bin/model_snapshot.rs) · [Apply and verify the migration](quickstart.md)
