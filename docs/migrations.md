# Migrations

A migration captures the difference between two **local model snapshots**. The CLI writes editable SQL to Git. SQL Server enters the workflow when you apply that SQL and record the migration in the database history.

The migration commands below apply to `0.2.0-rc.2` and to the development CLI. The directory example uses the external mappings on `main`. Install the CLI from the same release or revision as the library. [Installation](use-without-downloading.md#cli) · [First project](quickstart.md)

<a id="current-surface"></a>

## Recommended flow

1. Change the entity or external mapping and register it in the context.
2. From the project directory that owns `migrations/`, run `migration add` with a snapshot exporter or a JSON file. The working directory determines where the CLI reads and writes migrations, even when the exporter lives elsewhere.
3. Review the generated files, including the rollback, and commit them with the model change.
4. Generate the update script, apply it to a disposable database, inspect its schema and rehearse the downgrade before deploying.

## Snapshot binary

A consumer binary can print the JSON for its registered context. Replace `Directory` with your context type.

```rust
fn main() -> Result<(), sql_orm::core::OrmError> {
    println!(
        "{}",
        sql_orm::model_snapshot_json_from_source::<directory_storage::Directory>()?
    );
    Ok(())
}
```

The exporter must write only snapshot JSON to standard output. A mixed context can export derived entities and external maps together. [Complete exporter](../examples/external-mapping/src/bin/model_snapshot.rs) · [Verify a registered map](configuracion.md#4-verify-the-map-before-migrating)

<a id="recreating-the-todo-app-migration-flow"></a>

## Migration artifact

To reproduce this walkthrough, start in the ORM checkout with the development CLI on your path. Use an empty temporary directory to keep the example's migrations separate from your own.

```sh
manifest="$PWD/examples/external-mapping/Cargo.toml"
cd "$(mktemp -d)"
sql-orm-cli migration add CreateDirectory --manifest-path "$manifest" --snapshot-bin model_snapshot
first=$(basename migrations/*)
```

Open `migrations/$first/`. Review `up.sql` for the SQL that creates the mapped objects, `down.sql` for the SQL that removes them, and `model_snapshot.json` for the baseline used by the next diff. The directory model creates three tables in `dbo` and a foreign key from employees to departments. **Remove the generated `DROP SCHEMA [dbo];` from the initial `down.sql` before using it.** SQL Server owns this schema and rejects that statement. Keep the constraint and table drops.

For the next migration, an application would add a nullable nickname to its employee mapping and run the exporter again. To reproduce the same schema change from this checkout, use `jq` to prepare a second snapshot as a separate input file. This also exercises the file-based CLI workflow.

```sh
jq '(.schemas[].tables[] | select(.name == "employees").columns) |=
    . + [(.[] | select(.name == "name") | .name = "nickname" | .nullable = true)]' \
    "migrations/$first/model_snapshot.json" > current.json
sql-orm-cli migration add AddNickname --model-snapshot current.json
sql-orm-cli migration list
```

Expect two local migration IDs and paths. The second `up.sql` adds one nullable column. Its `down.sql` drops that column. Providing neither snapshot option to `migration add` creates an editable scaffold with a default snapshot. Use an explicit snapshot for model-driven diffs.

## Destructive changes

The CLI rejects a destructive diff before writing its migration directory. Examples include dropping a table or column, narrowing a length, changing a column type, or making a column required without a default. Check whether a rename needs explicit rename metadata and whether existing rows need a data migration. Once the change is intentional, rerun the same `migration add` command with `--allow-destructive`, then review the resulting SQL.

## `down.sql`

The CLI writes reverse operations when it has enough information to reverse the entire plan. Removing a table, column, index or foreign key can leave a manual rollback scaffold. Replace its template with executable SQL before relying on downgrade. Recreating a dropped column cannot restore its previous values. Even an automatically generated rollback can discard data or refer to a pre-existing schema, as in the directory example.

## Listing migrations

`migration list` reads local directories in ID order. Use the database history below to see which of those migrations have run on a particular database.

## Database update

Set `DATABASE_URL` to the connection string for an empty SQL Server database. Generate the script first, then execute it from the same migration directory.

```sh
sql-orm-cli database update > update.sql
sql-orm-cli database update --execute
sql-orm-cli database update --execute
```

The second execution skips both previously applied migrations when their checksums match. Both update and downgrade accept an explicit `--connection-string` with `--execute`. Otherwise execution checks `DATABASE_URL`, then `SQL_ORM_TEST_CONNECTION_STRING`. Script generation works offline.

## Migration history

Run these queries in the target database after each step.

```sql
SELECT id, name, checksum FROM dbo.__sql_orm_migrations ORDER BY id;
SELECT OBJECT_ID(N'dbo.employees', N'U') AS employees_object_id,
       COL_LENGTH(N'dbo.employees', N'nickname') AS nickname_bytes;
```

After the update, expect two history rows and two non-null values in the second query. Each migration's transaction stores its history row along with its schema changes. The checksum covers the bytes of `up.sql`, so even a formatting edit after deployment can trigger a mismatch. Make subsequent changes in a new migration.

## Database downgrade

The target is the **last migration to keep**. Use the full local ID captured above to remove only the nickname column.

```sh
sql-orm-cli database downgrade --target "$first" > rollback.sql
sql-orm-cli database downgrade --target "$first" --execute
```

The history query now returns one row. The employee table still exists and `nickname_bytes` is null. To undo the initial migration too, first verify that its reviewed rollback preserves `dbo`, then run:

```sh
sql-orm-cli database downgrade --target 0 --execute
```

Expect zero history rows. The employee, department and office tables are gone. The history table remains.

### Downgrade safety rules

- The CLI requires an explicit known local ID or `0`. During script generation it reads every local migration newer than the target and requires a readable `up.sql` and an executable `down.sql` for each, even if that database has never applied it.
- At execution, the script rejects history IDs missing locally. If a later migration is applied, the specified nonzero target must also appear in history. The script skips rollback blocks for unapplied migrations.
- Applied migrations are processed newest first. Each block checks the stored checksum against local `up.sql`, executes `down.sql`, and deletes the history row in one transaction. A failed block preserves that migration and its row. Earlier successful blocks in the same invocation have already committed.

<a id="limits"></a>

## SQL script parsing

The CLI splits editable SQL at semicolons outside literals, quoted identifiers and comments. A line containing only `GO` (case-insensitive, surrounding whitespace allowed) separates batches. Comment-only units are ignored. Each executable unit is wrapped in its own `EXEC(N'…')`. Keep statements that require shared batch scope together and review the emitted script. The parser does not implement sqlcmd directives or `GO <count>`.

For offline SQL validation catalogs, see the [raw SQL guide](raw-sql.md).
