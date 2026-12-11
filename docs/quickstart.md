<a id="primer-proyecto-con-sql-server"></a>

<a id="quickstart"></a>

# First project with SQL Server

Create a table, insert a row, read it back, update its name and delete it. This walkthrough uses the library and CLI published as `0.2.0-rc.2`. To try an independent domain model on the development branch, follow the [main walkthrough](#first-project-on-main).

You need Cargo with Rust 2024 edition support and an existing, empty SQL Server test database. The account must be able to create schemas and tables and read and write rows. Both the CLI and the application read `DATABASE_URL`. Export it in the shell you will use, substituting your connection details.

```sh
export DATABASE_URL='server=tcp:HOST,1433;database=TEST_DATABASE;user=USERNAME;password=PASSWORD'
```

<a id="1-prepare-the-consumer-project"></a>

<a id="1-preparar-el-consumidor-publicado"></a>

## 1. Prepare the published example

Copy the example from the repository root to a new directory. Its manifest pins the crates.io release and its lockfile records the resolved dependencies. To install the ORM in your own project, see the [installation guide](use-without-downloading.md).

```sh
cp -R examples/quickstart ../orm-quickstart
cd ../orm-quickstart
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
cargo build --locked --bins
```

The `User` model maps to `sales.users`. SQL Server generates `id` and enforces unique email addresses. The context exposes `users: DbSet<User>`. Insert a `NewUser` with an email and a name. Use `UpdateUser` for the fields you want to change. [Model and context](../examples/quickstart/src/lib.rs) · [Manifest](../examples/quickstart/Cargo.toml)

<a id="2-generar-y-revisar-la-migración"></a>

## 2. Generate and review the migration

```sh
sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot
sql-orm-cli database update > database_update.sql
```

The `model_snapshot` binary exports the metadata for `AppDb`. Review the migration's `up.sql` and look for `CREATE TABLE [sales].[users]` in `database_update.sql`. At this point the changes exist only in local files. [Snapshot binary](../examples/quickstart/src/bin/model_snapshot.rs)

<a id="3-aplicar-el-esquema-y-ejecutar-el-crud"></a>

## 3. Apply the migration and run CRUD

```sh
sql-orm-cli database update --execute
cargo run --locked --bin orm-quickstart
```

The first command applies the schema change and records the migration. The application inserts Ana, reads the row by its generated key and looks it up by email.

```rust
let found = db.users.query()
    .filter(User::email.eq("ana@example.com".to_owned()))
    .order_by(User::id.asc())
    .first().await?;
```

It then updates the name to `Ana Perez`, reads it back, deletes the row and checks that `find` returns `None`. Expect this output.

```text
Found Ana (ana@example.com)
Verified update and delete
```

The table and migration history remain in the database. [CRUD assertions](../examples/quickstart/src/main.rs) · [Migration guide](migrations.md)

<a id="primer-proyecto-con-main"></a>

## First project on main

From the repository root, point `DATABASE_URL` at **a second empty database**. This example uses the library and CLI from the local workspace. Run the integration script.

```sh
bash .github/scripts/test-external-mapping.sh
```

The script builds the domain crate independently, generates and applies a migration for a mixed context, and runs the application. The application saves a department with one employee, loads the collection with `include(Department::Employees)`, edits the employee's name and reads it back. The output includes the generated keys and the name `Ana María`. Both rows remain in the database. [Step-by-step commands](../examples/external-mapping/README.md) · [Application source](../examples/external-mapping/src/main.rs)

<a id="si-el-primer-recorrido-falla"></a>

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| The application exits before connecting | Export `DATABASE_URL` in the shell that launches the application. |
| The connection is refused or times out | Verify the hostname and TCP port, and check whether SQL Server accepts connections from this machine. |
| SQL Server rejects the login or database | Check the credentials, the database name and the user's access to that database. |
| The application cannot find `sales.users` | Run `database update --execute` and check that the CLI and the application use the same database. Generating `database_update.sql` only writes a file. |
| Cargo cannot find a macro or feature | Check the dependency source in `Cargo.lock` and select the walkthrough for that revision. |
