# sql-orm

<p align="center">
  <strong>A code-first ORM for Rust and Microsoft SQL Server</strong>
</p>

<p align="center">
  Typed models · Query builder · Migrations · Relationships · Transactions · SQL Server-first design
</p>

<p align="center">
  <img alt="Status" src="https://img.shields.io/badge/status-experimental-orange">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-blue">
  <img alt="Database" src="https://img.shields.io/badge/database-SQL%20Server-red">
  <a href="https://crates.io/crates/sql-orm"><img alt="Crates.io" src="https://img.shields.io/crates/v/sql-orm"></a>
  <a href="https://docs.rs/sql-orm"><img alt="Docs.rs" src="https://img.shields.io/docsrs/sql-orm"></a>
  <a href="https://crates.io/crates/sql-orm"><img alt="License" src="https://img.shields.io/crates/l/sql-orm"></a>
</p>

---

## What is `sql-orm`?

`sql-orm` is a code-first ORM for Rust applications that use Microsoft SQL Server.

A `DbContext` gives your application a typed set for each table. On `main`, you can derive `Entity` on a Rust struct or keep the domain crate independent and declare its table, keys and relationships in an infrastructure crate. Both approaches build parameterized SQL for SQL Server, materialize Rust values and contribute to the same migration snapshot.

Browse the [complete ORM guide](docs/README.md) for the topic menu and examples.

- **Start with a published package.** The quickstart uses `0.2.0-rc.2` and walks through creating a table, inserting a row and reading it back. [Published quickstart](docs/quickstart.md)
- **Start with the API on main.** The directory example depends on this checkout by path. It applies a migration for a mixed context, inserts a department with its employees and saves an edit to one employee. [Runnable external mapping example](examples/external-mapping/README.md)

---

## Table of Contents

- [Highlights](#highlights)
- [When Should You Use It?](#when-should-you-use-it)
- [Installation](#installation)
- [Published Crates](#published-crates)
- [Quick Example](#quick-example)
- [Query Builder](#query-builder)
- [DTO Projections](#dto-projections)
- [Relationships](#relationships)
- [Entity Policies](#entity-policies)
- [Raw SQL](#raw-sql)
- [Migrations](#migrations)
- [Transactions and Pooling](#transactions-and-pooling)
- [Architecture](#architecture)
- [Current Limits](#current-limits)
- [Documentation](#documentation)
- [Examples](#examples)
- [Local Validation](#local-validation)
- [Project Documents](#project-documents)

---

## Highlights

| Feature | Description |
|---|---|
| Code-first models | Rust structs define database metadata, schema snapshots, and migrations |
| SQL Server-first | Designed specifically for SQL Server syntax, parameters, DDL, and `rowversion` |
| Typed queries | Build filters, ordering, pagination, joins, includes, and projections safely |
| External mapping on main | Keep domain structs in a separate crate and configure their columns, relationships and policies in infrastructure |
| Derive-based API | Use `Entity`, `Insertable`, `Changeset`, `DbContext`, and `FromRow` |
| Safe raw SQL | Execute manual SQL using parameters and typed result mapping |
| Migrations | Generate reviewable SQL from Rust metadata snapshots |
| Entity policies | Declare audit, soft delete, and tenant behavior from model metadata |
| Layered design | Clear separation between metadata, AST, SQL generation, execution, and migrations |

---

## When Should You Use It?

Use `sql-orm` if you want:

- A Rust-first development experience for SQL Server.
- Code-first schema metadata.
- Typed query construction instead of scattered SQL strings.
- SQL Server-specific behavior instead of a generic multi-database abstraction.
- A clean public API over Tiberius.
- Reviewable migrations generated from model snapshots.

> [!NOTE]
> SQL Server is currently the only supported backend.

> [!WARNING]
> This project is currently published as the `0.2.0-rc.2` pre-release. That version supports explicit
> single-key tracking, pooled transactions and migration downgrade. Features added
> after the tag are listed under [Unreleased](CHANGELOG.md#unreleased).

---

## Installation

Use the public root crate from crates.io:

```toml
[dependencies]
sql-orm = "0.2.0-rc.2"
```

With optional `bb8` pooling support:

```toml
[dependencies]
sql-orm = { version = "0.2.0-rc.2", features = ["pool-bb8"] }
```

To use the API described here for `main` in another Cargo project, pin the integrated revision:

```toml
[dependencies]
sql-orm = { git = "https://github.com/Estebanarteaga94/sql-orm", rev = "6af6893ec7f0a88b92fb319b253d14169d1551a2" }
```

Use the CLI from the same revision when generating migrations for external maps. The directory example shows how to run both components from a checkout. [Example commands](examples/external-mapping/README.md)

Import the prelude:

```rust
use sql_orm::prelude::*;
```

Install the migration CLI from crates.io when you need migration commands:

```bash
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
```

<details>
<summary>What does the prelude include?</summary>

The prelude exposes the normal user-facing API:

- Public derives
- `DbContext`
- `DbSet`
- Query extensions
- Error types
- Metadata contracts
- Common SQL values
- Mapping traits

</details>

---

## Published Crates

All workspace crates are published on crates.io. Application code should normally depend only on `sql-orm`; the other crates are documented for advanced use and architecture visibility.

| Crate | crates.io | API docs | Purpose |
|---|---|---|---|
| `sql-orm` | [package](https://crates.io/crates/sql-orm) | [docs](https://docs.rs/sql-orm) | Public facade for applications |
| `sql-orm-cli` | [package](https://crates.io/crates/sql-orm-cli) | [docs](https://docs.rs/sql-orm-cli) | Migration and database commands, plus external SQL catalog export and drift checks on main |
| `sql-orm-core` | [package](https://crates.io/crates/sql-orm-core) | [docs](https://docs.rs/sql-orm-core) | Contracts, metadata, SQL values, errors, and neutral rows |
| `sql-orm-macros` | [package](https://crates.io/crates/sql-orm-macros) | [docs](https://docs.rs/sql-orm-macros) | Derives and metadata generation |
| `sql-orm-query` | [package](https://crates.io/crates/sql-orm-query) | [docs](https://docs.rs/sql-orm-query) | Query AST and query-builder primitives |
| `sql-orm-sqlserver` | [package](https://crates.io/crates/sql-orm-sqlserver) | [docs](https://docs.rs/sql-orm-sqlserver) | SQL Server query and DDL compilation |
| `sql-orm-tiberius` | [package](https://crates.io/crates/sql-orm-tiberius) | [docs](https://docs.rs/sql-orm-tiberius) | Connections, execution, transactions, rows, and pooling |
| `sql-orm-migrate` | [package](https://crates.io/crates/sql-orm-migrate) | [docs](https://docs.rs/sql-orm-migrate) | Snapshots, diffs, operations, and migration helpers |

---

## Quick Example

### 1. Define an entity

```rust
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "users", schema = "sales")]
pub struct User {
    #[orm(primary_key)]
    #[orm(identity)]
    pub id: i64,

    #[orm(length = 180)]
    #[orm(unique)]
    pub email: String,

    #[orm(length = 120)]
    pub name: String,
}
```

### 2. Define write models

```rust
#[derive(Insertable)]
#[orm(entity = User)]
pub struct NewUser {
    pub email: String,
    pub name: String,
}

#[derive(Changeset)]
#[orm(entity = User)]
pub struct UpdateUser {
    pub email: Option<String>,
    pub name: Option<String>,
}
```

### 3. Define a context

```rust
#[derive(DbContext)]
pub struct AppDb {
    pub users: DbSet<User>,
}
```

### 4. Migrate the database and run the example

The [quickstart](docs/quickstart.md) creates `sales.users` from the context
snapshot before the first insert. Its executable inserts Ana, looks her up by
ID, runs the filtered query below, updates her name and then deletes the row.
[Complete consumer code](examples/quickstart/src/main.rs)

<details>
<summary>What happens behind the scenes?</summary>

The ORM reads the generated entity metadata, builds the SQL Server statement, binds parameters safely, executes it through Tiberius, and materializes the result back into your Rust type.

</details>

---

## Query Builder

Generated columns are typed query symbols.

```rust
let found = db
    .users
    .query()
    .filter(User::email.eq("ana@example.com".to_owned()))
    .order_by(User::id.asc())
    .first()
    .await?;
```

In the published rc.2, use `is_null()` for a nullable column and an explicit
order with `take(n)`. To have SQL Server return at most one ordered row on
that version, use `.order_by(User::id.asc()).take(1).first()`. The development
version adds a SQL limit to `first()` itself. [Rust and SQL examples](docs/query-builder.md#read-guarantees-by-version) · [Read policies by query path](docs/entity-policies.md#read-policies-by-query-path)

On `main`, a query stays composable after an include. For example, a sales report needs the first page of orders containing a product named “shared”, with lines, products and payments loaded for each matching order. The macro expresses both the condition for selecting orders and the paths to load:

```rust
let orders = query! {
    from o: Order in (db.orders.query());
    include o.lines.product, o.payments;
    where exists o.lines.product as product (product.name == "shared");
    order by o.id asc;
    page 1 size 20;
}
.all().await?;
```

The page counts orders. Each matching order carries all its visible lines, including lines for other products. The fluent builder expresses the same operations with `where_has(Order::Lines.then(Line::Product), Product::fields().name.eq("shared"))?`, `include`, `order_by` and `paginate`. The fluent API also supports `where_missing` for absence and `include_filtered` to restrict a specific loaded edge. The macro supports the positive `where exists` clause shown above. Use the fluent API for nested absence and a path-specific load filter. [Navigation methods on main](docs/query-builder.md#navigation-composition-on-main) · [Fluent and macro versions tested together](crates/sql-orm/tests/stage20/nested_paths.rs)

The query builder produces a neutral AST. SQL Server SQL is generated only by `sql-orm-sqlserver`.

```mermaid
flowchart LR
    A[Typed Rust Query] --> B[Query AST]
    B --> C[SQL Server Compiler]
    C --> D[Parameterized SQL]
    D --> E[Tiberius Execution]
    E --> F[Entity / DTO]
```

---

## DTO Projections

Use DTO projections when you do not need full entities.

```rust
use sql_orm::prelude::*;

#[derive(Debug, FromRow)]
struct UserSummary {
    id: i64,

    #[orm(column = "email_address")]
    email: String,
}

let summaries = db
    .users
    .query()
    .select((
        User::id,
        SelectProjection::expr_as(
            sql_orm::query::Expr::from(User::email),
            "email_address",
        ),
    ))
    .all_as::<UserSummary>()
    .await?;
```

<details>
<summary>Projection support</summary>

On main, `select_as::<UserSummary>((User::id, User::email.as_("email_address"))).all().await?` binds the DTO type when selecting columns. [Typed projections](docs/projections.md)

DTO projections can use:

- Entity columns
- Aliased expressions
- Explicit joins
- Selected subsets of columns
- Custom `FromRow` mappings

</details>

---

## Relationships

On `main`, declare a foreign key for the database relationship and add a navigation field for each direction your application needs to load. An order can expose its lines even when a line stores only the order ID.

```rust
use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Order {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(has_many(foreign_key = order_id))]
    lines: Vec<Line>,
}

#[derive(Entity, Clone)]
struct Line {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
    title: String,
}
```

```rust
let orders = db.orders.query()
    .include(Order::Lines)
    .order_by(Order::id.asc())
    .all().await?;
```

A reference can use `Option<T>` and a collection can use `Vec<T>`. A declared navigation provides the typed selector for `include`; chain `then` for a nested path. A structured foreign key without a navigation still supports existence filters and inferred joins. [Navigation fields and queries](docs/navigation.md) · [External relationships](docs/mapeo-externo-de-entidades.md#relationships-with-optional-navigation-fields)

To filter or project through a relationship, use `inner_join_relation` or `left_join_relation` with either a structured FK or a navigation. To load the lines of an order you already have, use `db.entry(&mut order).load(Order::Lines).await?`. On a derived set this works with a plain order or its tracked handle. [Relationship method migration table](docs/relationships.md#migrating-existing-calls)

For writes, choose the operation by when you want SQL to run:

| Intent | Operation on main |
| --- | --- |
| Insert an order and its lines immediately | Define a derived `Insertable` input with `#[orm(relation = Order::Lines)]` on the child inputs and call `db.orders.insert(input).await?`. |
| Stage a new aggregate in the context | Call `db.orders.add_tracked(order)`, then `db.save_changes().await?`. The context propagates the generated parent key to new children. |
| Edit a loaded child | Load the relevant path with `include(...).first_tracked().await?`, edit the child through the returned handle and call `save_changes()`. |

The order example implements all three paths. For external maps, `MappedDbSet::insert` writes a single model; use `add_tracked` with writable maps for a new aggregate. [Order example](crates/sql-orm/examples/order_graph.rs) · [External graph writes](docs/mapeo-externo-de-entidades.md#track-and-write-external-graphs)

---

## Entity Policies

Entity policies let you declare cross-cutting behavior from metadata.

```mermaid
flowchart TD
    A[Entity Metadata] --> B[Audit Policy]
    A --> C[Soft Delete Policy]
    A --> D[Tenant Policy]
    B --> E[Runtime Inserts / Updates]
    C --> F[Query Filters / Delete Behavior]
    D --> G[Fail-Closed Tenant Scope]
```

### Auditing

```rust
use chrono::{DateTime, Utc};
use sql_orm::prelude::*;

#[derive(AuditFields)]
pub struct Audit {
    #[orm(created_at)]
    #[orm(unsafe_default_sql = "SYSUTCDATETIME()")]
    pub created_at: DateTime<Utc>,

    #[orm(created_by)]
    #[orm(length = 120)]
    pub created_by: String,

    #[orm(updated_at)]
    pub updated_at: DateTime<Utc>,

    #[orm(updated_by)]
    #[orm(length = 120)]
    pub updated_by: String,
}

#[derive(Entity)]
#[orm(table = "todos", schema = "todo", audit = Audit)]
pub struct Todo {
    #[orm(primary_key)]
    #[orm(identity)]
    pub id: i64,

    pub title: String,
}
```

Audit columns are part of schema metadata. They do not need to appear as fields on the entity itself.

### Soft Delete

`#[orm(soft_delete = SoftDelete)]` converts public delete operations into logical-delete updates.

Normal queries hide deleted rows by default.

### Tenant Scoping

`#[orm(tenant = CurrentTenant)]` enables fail-closed tenant filters for opt-in entities.

Supply the active tenant when creating the context for a request. You can install audit and soft-delete providers on that same instance. Given the application's `CurrentTenant` and its providers, the generated methods compose as follows:

```rust
let db = AppDb::connect(url).await?
    .with_tenant(current_tenant)
    .with_audit_provider(audit_provider)
    .with_soft_delete_provider(soft_delete_provider);
```

Each registered entity or external map opts in to the policies it needs. Context values affect reads and writes at runtime. The policy declarations supply the column definitions when generating migrations. [Complete request factory, provider types and overrides](docs/entity-policies.md#configure-policies-when-creating-a-context)

> [!CAUTION]
> Raw SQL and manual joins require explicit tenant and visibility predicates.

---

## Raw SQL

Use `raw::<Dto>()` for SQL supplied at runtime. On `main`, the optional `static-sql` feature also provides `sql!` for supported literal SELECT queries. The macro checks the SQL against a model snapshot during compilation and binds the arguments at execution. [Checked SQL and editor diagnostics](docs/raw-sql.md#using-the-checked-sql-macro)

```rust
let rows = db
    .raw::<UserSummary>(
        "SELECT id, email AS email_address FROM dbo.users WHERE email LIKE @P1",
    )
    .param("%@example.com")
    .all()
    .await?;
```

Execute a command:

```rust
let result = db
    .raw_exec("UPDATE dbo.users SET active = @P1 WHERE id = @P2")
    .params((false, 7_i64))
    .execute()
    .await?;
```

| API | Purpose |
|---|---|
| `raw<T>()` | Query rows and map them into a typed result |
| `raw_exec()` | Execute commands such as `UPDATE`, `DELETE`, or custom SQL |
| `.param(...)` | Bind a single parameter |
| `.params(...)` | Bind multiple parameters |

---

## Migrations

### Generate a migration from AppDb

Start with the `User` and `AppDb` from the [quick example](#quick-example). Registering `users: DbSet<User>` tells the ORM to include `sales.users` in this context's schema. The derive implements `MigrationModelSource` for `AppDb`. It collects keys, column types, nullability, indexes, foreign keys and declared policy columns from the registered models.

**Once per context**, expose its metadata through a Cargo binary. The [quickstart exporter](examples/quickstart/src/bin/model_snapshot.rs) is the complete file. For another application, replace the import with your crate and context name.

```rust
// src/bin/model_snapshot.rs
use orm_quickstart::AppDb;

fn main() -> Result<(), sql_orm::core::OrmError> {
    println!("{}", sql_orm::model_snapshot_json_from_source::<AppDb>()?);
    Ok(())
}
```

From the directory that will own the application's `migrations/`, generate the initial schema:

```sh
sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot
```

The CLI runs the exporter and writes three files under `migrations/<id>_createusers/`: `model_snapshot.json` captures the context schema, `up.sql` creates the database objects, and `down.sql` contains the reverse SQL when the change is reversible. Review and commit this directory with the Rust model. If the exporter is in a different project, pass its `--manifest-path path/to/Cargo.toml`.

### Generate the next migration after a model change

Add a field to the existing `User` struct:

```rust
#[orm(length = 100)]
pub nickname: Option<String>,
```

Keep the same context and exporter. Run the command again with a new migration name:

```sh
sql-orm-cli migration add AddUserNickname --snapshot-bin model_snapshot
sql-orm-cli migration list
```

The CLI compares the current `AppDb` metadata with the snapshot saved by `CreateUsers`. It creates a second migration directory, writes the new snapshot and generates this incremental `up.sql`:

```sql
ALTER TABLE [sales].[users] ADD [nickname] nvarchar(100) NULL;
```

### Review, apply and roll back

```sh
sql-orm-cli database update > update.sql
sql-orm-cli database update --execute --connection-string "$DATABASE_URL"
```

The first command generates the accumulated script offline. The second applies pending migrations and records their checksums in `dbo.__sql_orm_migrations`. To undo the nickname change, set `first_id` to the full ID printed by `migration list` for `CreateUsers`:

```sh
sql-orm-cli database downgrade --target "$first_id" > rollback.sql
sql-orm-cli database downgrade --target "$first_id" --execute --connection-string "$DATABASE_URL"
```

The target migration stays applied. Use `--target 0` to roll back all applied migrations. Review each `down.sql` before deployment, especially for destructive changes that require a hand-authored rollback. [Complete walkthrough and history checks](docs/migrations.md) · [Behavior by CLI version](docs/migrations.md#which-workflow-applies-to-my-version)

---

## Transactions and Pooling

For a worked example of mapping an entity, registering its set and setting connection and query timeouts, see the [configuration guide](docs/configuracion.md).

`db.transaction(...)` is available on contexts created from a direct connection.

With the optional `pool-bb8` feature, `db.transaction(...)` is also supported
for contexts created from `from_pool(...)`. The runtime checks out one physical
pooled SQL Server connection, pins it for the full closure, runs `BEGIN`,
`COMMIT` or `ROLLBACK` on that same connection, and then returns it to the
pool. Runtime tenant, audit, soft-delete and tracking state stay on the shared
context handle, and `save_changes()` reuses the active transaction instead of
opening a nested one.

<details>
<summary>Operational features</summary>

The Tiberius layer exposes configuration for:

- Timeouts
- Retry
- Tracing
- Slow-query logging
- Health checks
- Optional pooling

</details>

---

## Architecture

The workspace is split by responsibility.

| Crate | Responsibility |
|---|---|
| [`sql-orm-core`](https://docs.rs/sql-orm-core) | Contracts, metadata, SQL values, errors, and neutral rows |
| [`sql-orm-macros`](https://docs.rs/sql-orm-macros) | Derives and metadata generation |
| [`sql-orm-query`](https://docs.rs/sql-orm-query) | Query AST and query-builder primitives |
| [`sql-orm-sqlserver`](https://docs.rs/sql-orm-sqlserver) | SQL Server query and DDL compilation |
| [`sql-orm-tiberius`](https://docs.rs/sql-orm-tiberius) | Connections, execution, transactions, rows, and pooling |
| [`sql-orm-migrate`](https://docs.rs/sql-orm-migrate) | Snapshots, diffs, operations, and migration helpers |
| [`sql-orm-cli`](https://docs.rs/sql-orm-cli) | Migration and database commands |
| [`sql-orm`](https://docs.rs/sql-orm) | Public facade for applications |

```mermaid
flowchart TB
    A[sql-orm] --> B[sql-orm-core]
    A --> C[sql-orm-macros]
    A --> D[sql-orm-query]
    D --> E[sql-orm-sqlserver]
    E --> F[sql-orm-tiberius]
    B --> G[sql-orm-migrate]
    G --> H[sql-orm-cli]
```

This separation keeps each layer focused:

```text
core      -> contracts and metadata
query     -> AST only
sqlserver -> SQL generation
tiberius  -> execution
migrate   -> schema evolution
sql-orm -> public API
```

---

## Current Limits

See [docs/stability-audit.md](docs/stability-audit.md) for the updated stability boundaries.

| Area | Current status |
|---|---|
| Backend support | SQL Server only |
| `Tracked<T>` | Tracks scalar changes for simple or named composite keys on main |
| `save_changes()` | Persists staged entity changes and supported simple-key graph operations on main |
| Composite primary keys | DbSet, Active Record and explicit tracking support named composite keys. Graph mutations require simple keys. [Examples](docs/api.md#composite-keys-in-dbset-crud) |
| Tracking ownership | Pending `Added`, `Modified`, and `Deleted` work is registry-owned after wrapper drop/consume; detached loaded identities can reattach to registry snapshots; one live tracked handle per persisted identity is allowed per context |
| Relationship graph persistence | On main, insert a derived aggregate with a relationship-aware input, stage an aggregate with `add_tracked`, or edit loaded children through `first_tracked`. Graph writes require simple keys. See [when writes occur](docs/api.md#when-writes-occur). |
| Many-to-many navigation | Use an explicit join entity |
| Lazy loading | No automatic I/O from field access |
| `include(relation)` | The development branch loads children in key batches and preserves root order. [Split collection guide](docs/query-builder.md#split-collection-loading). |
| Query construction | Typed fields check operands at compilation. The builder validates alias scope and pagination before executing SQL. Use explicit SQL for window functions, CTEs and set unions. [Query builder](docs/query-builder.md) · [Extension scope](docs/extensiones-consultas.md) |
| Raw SQL filters | Tenant and soft-delete filters must be written manually |
| `database downgrade` | Available through explicit `--target`; requires local checksums and executable `down.sql` |
| `migration.rs` | Deferred |
| Pooled transactions | Supported with `pool-bb8`; one physical connection is pinned for the closure |

---

## Documentation

Browse the [ORM guide by topic](docs/README.md) for installation, modeling, queries, writes and operations. Check the [version reference](docs/version-compatibility.md) when upgrading from the published package. For type signatures, open the [published API reference](https://docs.rs/sql-orm/0.2.0-rc.2/sql_orm/).

The workspace crates share this README. The [crate overview](docs/architecture/overview.md#crate-boundaries) identifies the crate responsible for each layer. Contributors can find [design proposals](docs/README.md#design-and-history), [audits](docs/README.md#audits-and-planning) and the [local guide preview](CONTRIBUTING.md#preview-the-guide).

---

## Examples

- [Published quickstart](docs/quickstart.md) creates a table and exercises CRUD.
- [Order graph](crates/sql-orm/examples/order_graph.rs) inserts, loads and edits an order with its lines.
- [External mapping](examples/external-mapping/README.md) keeps domain types independent of the ORM.
- [Examples overview](examples/README.md) lists the application examples and their setup.

---

## Local Validation

Run standard checks:

```bash
cargo fmt --all --check
cargo check --workspace
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
```

With `SQL_ORM_TEST_CONNECTION_STRING` set to a disposable SQL Server database, run `bash .github/scripts/test-sqlserver.sh`. The script checks each expected integration case by name. The external mapping consumer uses a separate empty database supplied in `DATABASE_URL`. [Consumer setup](examples/external-mapping/README.md) · [Verified CI run](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48722418078)

---

## Project Documents

- [Contributing](CONTRIBUTING.md)
- [Security](SECURITY.md)
- [License](LICENSE)
