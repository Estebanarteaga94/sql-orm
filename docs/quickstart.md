# Quickstart

This walk-through uses the published `sql-orm` and `sql-orm-cli`
`0.2.0-rc.2` packages. Start with an empty SQL Server **database** and an
account that can create schemas and tables and perform CRUD. The migration
creates `sales.users` and the migration history table. Supply the connection
string in `DATABASE_URL` for both the CLI and the application.

## 1. Prepare the consumer project

From the ORM repository root, copy the standalone consumer into a new
directory. These commands also install the matching migration CLI.

```bash
cp -R examples/quickstart ../orm-quickstart
cd ../orm-quickstart
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
cargo build --locked --bins
```

The [manifest](../examples/quickstart/Cargo.toml) pins the published ORM
and enables Tokio's async entry point. The [model](../examples/quickstart/src/lib.rs)
defines `User`, `NewUser`, `UpdateUser` and `AppDb`. The database generates
the numeric primary key and enforces uniqueness on the email address.

## 2. Generate and review the migration

```bash
sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot
sql-orm-cli database update > database_update.sql
```

The [snapshot binary](../examples/quickstart/src/bin/model_snapshot.rs)
exports the schema from the same `AppDb` that the application uses. Inspect
the migration's `up.sql` and the generated `database_update.sql`. Look for the
`sales` schema and `CREATE TABLE [sales].[users]`. Both commands can run
before connecting to a server.

## 3. Apply the migration and run CRUD

With `DATABASE_URL` set to your empty test database, run:

```bash
sql-orm-cli database update --execute
cargo run --locked --bin orm-quickstart
```

The executable inserts Ana, reads the row back by its generated ID, and then
runs this query while the row still exists:

```rust
let found = db
    .users
    .query()
    .filter(User::email.eq("ana@example.com".to_owned()))
    .order_by(User::id.asc())
    .first()
    .await?;
```

It checks that both reads returned the inserted entity, changes the name to
`Ana Perez`, reads the updated row, deletes it and verifies that looking up
the same key now returns `None`. A successful run prints:

```text
Found Ana (ana@example.com)
Verified update and delete
```

The migration remains applied after the example deletes its row.
[Executable CRUD assertions](../examples/quickstart/src/main.rs) ·
[Migration guide](migrations.md) · [Query builder](query-builder.md)
