# Typed Raw SQL

Typed raw SQL is an explicit escape hatch for queries and commands that do not fit the public query builder.

This API does not change the architecture:

- `sql-orm-query` remains an AST crate and does not parse raw SQL.
- `sql-orm-sqlserver` remains the normal compiler for ORM queries.
- raw SQL execution still goes through the public root crate and the Tiberius adapter.

See also [Core concepts](core-concepts.md).

## Choose an entry point

| Entry point | Availability | What gets checked and when |
| --- | --- | --- |
| [`query!`](macro-consultas.md) | Main, default features | The compiler checks the query DSL and typed selectors. The builder applies its policies and executes when you await a terminal. |
| `sql!(db, Dto, literal, args...)` | Main, `static-sql` feature | During compilation, checks one supported SELECT, its names against an offline catalog and its placeholder count. At execution, SQL Server evaluates it and `FromRow` reads the DTO. |
| `db.raw::<Dto>(text)` | Published rc.2 and main | Accepts SQL text at runtime. The ORM validates binds before sending the statement. SQL Server resolves the query and the DTO reads the returned columns. |
| `db.raw_exec(text)` | Published rc.2 and main | Binds command parameters at runtime. Await `execute()` and inspect the affected-row count with `total()`. |

For all three raw SQL entry points, supply tenant and soft-delete predicates explicitly for the tables involved. A snapshot describes the schema used for compilation. It does not supply request-specific visibility rules. [Read policies](entity-policies.md#read-policies-by-query-path)

## When to Use It

Prefer `DbSetQuery` when you can express the operation with filters, ordering, joins, pagination, projections, and `count`.

Use raw SQL when you need:

- SQL Server-specific syntax not modeled in the AST;
- hand-written reporting queries;
- administrative commands;
- temporary compatibility while the query builder grows.

## Public API

```rust
let rows = db
    .raw::<UserDto>("SELECT id, email FROM dbo.users WHERE email LIKE @P1")
    .param("%@example.com")
    .all()
    .await?;
```

```rust
let result = db
    .raw_exec("UPDATE dbo.users SET active = @P1 WHERE id = @P2")
    .params((false, 7_i64))
    .execute()
    .await?;
```

`RawQuery<T>` materializes rows with `FromRow`. `RawCommand` returns `ExecuteResult`.

Raw SQL has an explicit execution classification for retry safety:

- `RawQuery<T>` defaults to `RawNoRetry`;
- `RawQuery<T>::read_only()` marks a raw query as read-only and eligible for the configured read retry policy;
- `RawQuery<T>::no_retry()` forces the default no-retry behavior;
- `RawCommand` defaults to `Write`;
- `RawCommand::migration()` marks command SQL as migration or schema-management SQL;
- `RawCommand::no_retry()` forces command SQL to bypass retry.

The ORM does not inspect the SQL text to decide retry safety. A string that starts with `SELECT` is still not retried unless the raw query is explicitly marked with `read_only()`.

Read-only raw query with retry opt-in:

```rust
let rows = db
    .raw::<UserDto>("SELECT id, email FROM dbo.users WHERE active = @P1")
    .param(true)
    .read_only()
    .all()
    .await?;
```

## Query Hints

`RawQuery<T>` supports SQL Server query hints through `query_hint(...)`.

The first supported hint is `QueryHint::Recompile`, which appends `OPTION (RECOMPILE)` to the raw SQL before execution:

```rust
let rows = db
    .raw::<UserDto>("SELECT id, email FROM dbo.users WHERE id = @P1")
    .param(7_i64)
    .query_hint(QueryHint::Recompile)
    .all()
    .await?;
```

Use this when a parametrized raw query gets a poor cached or generic SQL Server plan and recompiling per execution is an acceptable tradeoff. Query hints do not change retry classification: add `read_only()` separately when the SQL is safe to retry. The parameter rules remain unchanged: values are still bound through `@P1..@Pn`.

Do not write `OPTION (...)` manually in the SQL when using `query_hint(...)`. The ORM rejects that combination before execution to avoid duplicating or mixing API-managed hints with hand-written hints.

## DTOs

```rust
struct UserDto {
    id: i64,
    email: String,
}

impl FromRow for UserDto {
    fn from_row<R: Row>(row: &R) -> Result<Self, OrmError> {
        Ok(Self {
            id: row.get_required_typed("id")?,
            email: row.get_required_typed("email")?,
        })
    }
}
```

Column names used in `get_required_typed` must match the columns or aliases returned by the `SELECT`.

## Parameters

Raw SQL uses SQL Server placeholders `@P1`, `@P2`, ..., `@Pn`.

Rules:

- placeholders must be continuous from `@P1` to `@Pn`;
- the number of provided parameters must match the highest placeholder index;
- repeated placeholders reuse the same value;
- placeholders inside string literals, bracketed identifiers, double-quoted identifiers, `--` line comments, and `/* ... */` block comments are ignored by validation;
- values are bound as parameters, not interpolated strings.

Valid repeated placeholder:

```rust
db.raw::<UserDto>(
    "SELECT id, email FROM dbo.users WHERE id = @P1 OR manager_id = @P1",
)
.param(7_i64)
.all()
.await?;
```

Ignored placeholder-like text:

```rust
db.raw::<UserDto>(
    "SELECT '@P1 is text' AS note, id, email FROM dbo.users -- @P2 ignored
     WHERE id = @P1",
)
.param(7_i64)
.all()
.await?;
```

This query expects one parameter because only the `@P1` in `WHERE id = @P1` is in executable SQL.

## Retry Contract

Configured retry applies only to materialized read paths whose compiled execution classification is `ReadOnly`.

For normal ORM queries, `sql-orm-sqlserver` assigns that classification when it compiles read-only ASTs such as `SELECT`, `COUNT`, `EXISTS`, and aggregations. For raw SQL, the caller must classify the query explicitly with `RawQuery<T>::read_only()`.

Raw SQL retry rules:

- `RawQuery<T>` is `RawNoRetry` by default, even if the SQL starts with `SELECT`;
- `RawQuery<T>::read_only()` opts into retry for idempotent read-only SQL;
- `RawCommand` is `Write` by default and is not retried automatically;
- `RawCommand::migration()` documents schema-management intent and is not retried automatically;
- no raw SQL is retried inside `db.transaction(...)`, because transaction scopes disable retry.

Only mark raw SQL as read-only when rerunning the exact statement is safe. Do not use `read_only()` for statements with side effects, non-idempotent stored procedures, mutation hidden behind `SELECT`, temporary table setup, lock acquisition with side effects, or any operation that depends on running exactly once.

## Security

Do not interpolate user input into SQL strings:

```rust
// Do not do this.
let sql = format!("SELECT id FROM dbo.users WHERE email = '{email}'");
```

Use parameters instead:

```rust
db.raw::<UserDto>("SELECT id, email FROM dbo.users WHERE email = @P1")
    .param(email)
    .all()
    .await?;
```

Raw SQL does not automatically quote identifiers. If dynamic schema, table, or column names are required, use an application-level allowlist before building the SQL string.

## Tenant and Soft Delete

Raw SQL does not automatically apply ORM filters.

If an entity uses `#[orm(tenant = CurrentTenant)]`, public `DbSetQuery` and CRUD routes apply mandatory tenant filters. Raw SQL bypasses that path; you must write the tenant predicate yourself.

The same applies to `soft_delete`: raw SQL does not add `deleted_at IS NULL`, `is_deleted = 0`, or any equivalent predicate.

## Navigation Boundaries

Raw SQL is not integrated with navigation loading. It does not inspect
`EntityMetadata.navigations`, infer joins, apply include aliases, or attach
`Navigation<T>` / `Collection<T>` wrappers. If a raw query returns related data,
map it into a DTO with `FromRow` and explicit column aliases.

## Transactions

Raw SQL can run inside `db.transaction(...)` when using the transaction context passed to the closure. The same transaction limits documented in [transactions.md](transactions.md) apply.

## Limits

These limits describe plain `raw` and `raw_exec`. The optional checked macro adds the offline SELECT analysis described below.

- No identifier builder or automatic identifier quoting.
- No safe format-string interpolation.
- No semantic validation of columns, tables, aliases, or DTOs before execution.
- No special support for multiple result sets.
- No public streaming API; `all()` materializes `Vec<T>`.
- No automatic application of `tenant`, `soft_delete`, or other policies.
- No automatic integration with migrations, `DbSetQuery`, or query-builder projections.
- Query hints are currently available only on `RawQuery<T>`, not on `RawCommand` or the public query builder.
- Retry for raw queries is opt-in via `read_only()`; it is never inferred from the SQL text.

## Validation

Coverage includes:

- raw parameter unit tests;
- repeated `@P1` behavior;
- continuous placeholder validation;
- ignored placeholder-like text in strings, delimited identifiers, and comments;
- explicit raw SQL execution classification for retry;
- public real SQL Server tests behind `SQL_ORM_TEST_CONNECTION_STRING`.

## Offline SELECT analysis (development)

SQL-001 adds `sql_orm_sqlserver::static_sql::analyze(sql, parameter_count)`
behind the `static-sql` Cargo feature. This is the analysis stage for the
public `sql!` macro. The input SQL is borrowed unchanged. Successful
analysis returns half-open UTF-8 byte ranges into that input for each
projection, source (including its alias), and occurrence of a parameter.
Diagnostics distinguish syntax, unsupported constructs and parameter binding.
For column existence and projected types, use the snapshot check below. DTO row mapping remains the responsibility of the execution layer.

The initial grammar accepts one SELECT with an optional trailing semicolon:

- A comma-separated projection of columns, positional parameters, unsigned
  integer literals, SQL strings (including `N'…'`), `NULL`, or `*`. Named
  projections and table aliases use explicit `AS`.
- An optional FROM with one- or two-part table names and `JOIN`, `INNER JOIN`,
  `LEFT JOIN` or `LEFT OUTER JOIN`. Each join requires an `ON` comparison.
  WHERE and ON accept binary comparisons combined with AND.
- Ordinary identifiers and bracket-quoted names, including escaped `]]`.
  Use brackets for keyword names. Use LF or CRLF for line comments and plain
  block comments. CTEs, subqueries, SELECT INTO, functions, sorting, batches
  and writes fall outside this cut.

For example, the following input takes **one** bound value:

```sql
SELECT u.[name] AS [label], o.id
FROM dbo.users AS u
LEFT JOIN dbo.orders AS o ON o.user_id = u.id AND o.id > @P1
WHERE u.id = @P1
```

The analyzer uses the MSSQL tokenizer from `sqlparser` 0.55 for quoting,
comments and source locations, with a restricted grammar for accepted reads.
The dialect parser alone accepts a broader language, including statements
outside the read subset. The existing raw placeholder scanner alone cannot
check SELECT or JOIN structure. Both entry points share the positive,
continuous `@P1..@Pn` binding and argument-count checks. The public `raw()`
and `raw_exec()` paths retain their own statement and execution contracts.

Run the [dialect corpus](../crates/sql-orm-sqlserver/tests/static_select.rs)
with `cargo test --locked -p sql-orm-sqlserver --features static-sql --test static_select`.

### Checking a versioned model snapshot

A consumer build script can check SQL against a specific migration's
`model_snapshot.json`. Add `sql-orm-sqlserver` from the development checkout
to `[build-dependencies]` with the `static-sql` feature. For example, given
a snapshot containing `sales.customers` with an `id` column:

```rust
// build.rs
use sql_orm_sqlserver::static_sql::Catalog;

fn main() {
    let catalog = Catalog::from_json(include_str!("schema/model_snapshot.json"))
        .expect("invalid model snapshot");
    let sql = "SELECT c.id FROM sales.customers AS c WHERE c.id = @P1";
    if let Err(error) = catalog.check(sql, 1, "dbo") {
        panic!("{} at {:?} in {sql}", error.message, error.range);
    }
}
```

Commit the snapshot alongside the consumer. The path in `include_str!` is
relative to `build.rs`. Cargo tracks it as an input to the build script, so a
snapshot-only change reruns validation. Each successful result records the
migration-format FNV-1a fingerprint of the exact JSON bytes. The snapshot has
no embedded release number. Its path and fingerprint identify the revision
used for the check.

- Name matching uses the snapshot's exact spelling. The last argument to
  `check` is the schema for unqualified table names. An explicit schema
  overrides it. Missing objects produce a catalog diagnostic, including
  external views or tables omitted from the file.
- A table alias becomes its name in the query. Each ON can reference sources
  through its own join. Projections and WHERE can see every source. An
  unqualified column must match exactly one visible source.
- The returned columns are in projection order. A star expands the sources
  in join order and each table's columns in snapshot order. Output aliases
  rename columns. Repeated output labels remain separate entries.
- Column references retain their base SQL type and declared nullability.
  A left join makes every column on its right nullable. WHERE predicates do
  not narrow this metadata. For literals, nullability is known; for an
  untyped NULL the type is unresolved. A projected parameter has unknown
  type and nullability until it is bound. Argument types, SQL Server implicit
  conversions and DTO field compatibility are outside this check.

The [offline consumer regression](../.github/scripts/test-static-catalog.sh)
runs a valid build, edits only the snapshot and requires the next build to
diagnose the renamed column.

### Using the checked SQL macro

Enable the `static-sql` feature on the development version of `sql-orm`.
The macro is exported as `sql_orm::sql!` and in the prelude. It takes a
context expression, a result type, a SQL string literal and the arguments
in `@P1`, `@P2`, … order. For example, with the checked-in snapshot
containing `sales.orders`:

```rust
use sql_orm::prelude::*;

#[derive(FromRow)]
struct OrderId { id: i64 }

async fn lookup(db: &impl DbContext, customer_id: i64) -> Result<Vec<OrderId>, OrmError> {
    sql!(db, OrderId, r#"
        SELECT o.id FROM sales.orders AS o WHERE o.customer_id = @P1
    "#, customer_id).all().await
}
```

Place `model_snapshot.json` at the consumer manifest root, or set
`SQL_ORM_SNAPSHOT` for the compiler. A query can override either setting with
`snapshot = "schema/model_snapshot.json",` immediately before the SQL literal.
Relative paths use the consumer's `CARGO_MANIFEST_DIR`. Unqualified tables
use `dbo`. Cargo tracks the selected file on a successful expansion.

At compile time, the macro checks the SQL subset, catalog names and the number
of arguments. A repeated placeholder reuses its bound value. Stable Rust
highlights the literal and the diagnostic prints the SQL line, character
column and an indicator within the decoded text. Rust escapes such as
`\n` count as their SQL characters. Raw Rust literals preserve their text.

The expression produces a deferred `RawQuery<OrderId>`. Each argument is
evaluated once and converted through `RawParam`. Calling `.first().await`
or `.all().await` executes it. `FromRow` maps returned column names and types
at execution time. The macro does not check DTO field compatibility or
server-side implicit type conversions. As with `raw()`, write tenant and
soft-delete predicates explicitly. Retry behavior follows the raw query default.

### Reproduce a binding error

In the lookup above, add `AND o.id = @P2` to the SQL while supplying only `customer_id`. With the same snapshot and `static-sql` enabled, `cargo check` reports `SQL expects 2 parameter(s), received 1` and marks the location of `@P2` in the diagnostic excerpt. Pass the order ID as the second Rust argument to fix it. The compiler can reproduce this error without a database connection.

From the ORM checkout, run the compile-test suite. It checks a valid expansion and the diagnostics for missing arguments, unknown columns, dynamic strings and invalid syntax.

```sh
cargo test --locked -p sql-orm --features static-sql --test sql_macro_ui
```

At runtime the integration fixture binds `41_i64 + 1`, a label containing both a quote and the text `@P3`, and `42_i64`. Selecting `@P1` twice returns 42 in both columns and preserves the label verbatim. The same test module also runs an ordinary parameterized update, checks that it affects one row, and reads the changed value into a DTO. [Expected compile error](../crates/sql-orm/tests/ui/sql003_missing_parameter.stderr) · [SQL Server reads and writes](../crates/sql-orm/tests/stage17_raw_sql.rs)

### Highlight SQL errors in the editor

To underline the offending SQL token on save, configure rust-analyzer to run
the repository's Python 3 adapter. For example, in VS Code workspace settings,
replace the script path with its absolute path on your machine.

```json
{
  "rust-analyzer.check.overrideCommand": [
    "python3", "/absolute/path/to/tools/sql-orm-editor-check.py",
    "--workspace", "--all-targets"
  ]
}
```

The adapter runs `cargo check` from the workspace root. Append any Cargo flags
your project uses for checking, including required features. The adapter
translates the macro's decoded SQL byte offsets back to Rust source positions,
including raw literals, escaped characters and line continuations. For example,
a diagnostic for SQL column `bad` in a cooked literal spelled `b\u{61}d`
underlines that entire spelling. Other compiler messages pass through. If a
source excerpt has changed since compilation, the adapter preserves the
original diagnostic. Correct the query and save to refresh the result.

### External view and table catalogs

The optional CLI commands read the declared result columns of named SQL Server
objects. Set `DATABASE_URL` in the command environment. Supply every view or
table referenced by queries that will use this catalog, including ordinary
tables joined to a view.

```bash
sql-orm-cli catalog describe reporting.open_orders sales.customers > external_catalog.new.json &&
    mv external_catalog.new.json external_catalog.json
sql-orm-cli catalog check external_catalog.json
```

Commit the generated file with the consumer. Select it in the macro with
`snapshot = "external_catalog.json",` before the SQL literal. Compilation reads
the saved file offline. Keep this read catalog separate from migration
snapshots, since the migration planner treats table entries as managed objects.

`catalog check` returns a nonzero exit status on drift. Refresh by running
`describe` again and reviewing the JSON diff. Schema and object order are
deterministic. Column order, names, mapped SQL types, nullability, length,
precision and scale participate in comparison. Supply two-part names with a
literal dot between schema and object. The command describes a parameterized,
identifier-quoted SELECT using SQL Server result metadata and retrieves no
application rows. Unavailable objects, insufficient description permissions and
unsupported result types fail the command. Diagnostics omit connection strings,
statement text and server error details.
