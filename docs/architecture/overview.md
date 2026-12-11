# ORM Architecture

## Goal

The project builds a code-first ORM for SQL Server. The architecture is split into layers so metadata, query composition, SQL compilation, and execution do not collapse into one module.

## Expected Flow

1. A context registers derived entities or infrastructure maps for domain models. Both contribute metadata to queries and migration snapshots.
2. `sql-orm-macros` generates static metadata and auxiliary contracts.
3. `sql-orm-query` builds a typed SQL-free AST.
4. `sql-orm-sqlserver` compiles that AST to parameterized SQL Server SQL.
5. `sql-orm-tiberius` executes the query and adapts rows and errors.
6. `sql-orm-migrate` uses metadata for snapshots and migrations.
7. `sql-orm` exposes the supported public surface.

## Crate Boundaries

### `sql-orm-core`

- Defines stable shared contracts.
- Owns metadata, common types, and errors.
- Does not know Tiberius or execution details.

### `sql-orm-macros`

- Implements derives, external mapping declarations and query macro expansion. With `static-sql`, it validates supported literal SELECT queries against an offline catalog.
- Generates metadata and compile-time auxiliary code.
- Must not assume SQL generation or network access.

### `sql-orm-query`

- Represents the AST and typed query builder.
- Models selection, filtering, ordering, pagination, and composition.
- Does not emit SQL directly.

### `sql-orm-sqlserver`

- Converts the AST into parameterized SQL Server SQL.
- Centralizes identifier quoting, `@P1..@Pn` placeholders, and dialect decisions.
- Does not open connections or execute queries.

### `sql-orm-tiberius`

- Encapsulates connections, execution, rows, and transactions.
- Translates driver errors into ORM errors.
- Does not define metadata or compile ASTs into SQL.

### `sql-orm-migrate`

- Computes model snapshots and diffs.
- Produces migration operations and SQL Server migration SQL.
- Depends on model metadata and the SQL compiler, not on the public query builder.

### `sql-orm-cli`

- Orchestrates migration commands and operational tasks.
- Must rely on internal crates rather than duplicating domain logic.

### `sql-orm`

- Provides the consolidated public surface.
- Reexports supported types, derives, and modules for consumers.

## Current Decisions

- Only SQL Server is supported in this phase.
- Crate separation is structural and must not be collapsed for convenience.
- The CLI uses migration metadata for DDL and can export external catalogs for checked SQL.

## Current State

For a working context that combines both mapping styles, see the [directory example](../../examples/external-mapping/README.md). The [stability audit](../stability-audit.md) covers runtime limits and links to verification.
