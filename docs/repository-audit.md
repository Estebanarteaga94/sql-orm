# Repository Audit

This inventory describes the ORM on `main`. The [stability audit](stability-audit.md) summarizes the release boundary and links to the hosted checks.

## Workspace Crates

The workspace currently contains all target crates defined by the architecture:

- `sql-orm-core`: core contracts, metadata, SQL Server type mapping, neutral row/value abstractions and shared errors.
- `sql-orm-macros`: procedural derives for entities, contexts, persistence models and entity policies.
- `sql-orm-query`: query AST and builder primitives. This crate carries query structure and does not emit SQL strings.
- `sql-orm-sqlserver`: SQL Server-specific quoting, query compilation and migration DDL generation.
- `sql-orm-tiberius`: Tiberius connection, execution, row adaptation, transactions, operational options and optional `bb8` pooling.
- `sql-orm-migrate`: model snapshots, diff operations, migration filesystem helpers and update script assembly.
- `sql-orm-cli`: command-line tooling for `migration add`, `migration list`, `database update` and explicit-target `database downgrade`.
- `sql-orm`: public facade crate that reexports the consumer API and selected advanced internals.

The separation still matches the intended boundaries: `core` does not depend on Tiberius, `query` does not generate SQL, SQL emission belongs to `sqlserver`, execution belongs to `tiberius`, and the normal consumer entry point is the root crate.

## Public API Verified In Code

The root crate exposes the normal consumer surface through `sql_orm::prelude::*`.

Verified public derives:

- `Entity`
- `DbContext`
- `Insertable`
- `Changeset`
- `FromRow`
- `AuditFields`
- `SoftDeleteFields`
- `TenantContext`

Verified model and metadata contracts:

- `Entity`, `EntityMetadata`, `ColumnMetadata`, `EntityColumn`
- `PrimaryKeyMetadata`, `IdentityMetadata`, `IndexMetadata`, `ForeignKeyMetadata`
- `NavigationMetadata`, `NavigationKind`
- `EntityPolicy`, `EntityPolicyMetadata`
- `SqlServerType`, `SqlTypeMapping`, `SqlValue`, `ColumnValue`
- `Row`, `FromRow`, `Insertable`, `Changeset`, `OrmError`

Verified runtime/query API in the root crate:

- `DbContext`, `DbSet<T>`, `DbSetQuery<T>`, `DbContextEntitySet<T>`, `SharedConnection`
- `connect_shared`, `connect_shared_with_config`, `connect_shared_with_options`
- `DbContext::raw<T>(...)`, `DbContext::raw_exec(...)`
- `DbContext::health_check()`
- `DbContext::transaction(...)`
- `DbContext::save_changes()`
- `DbSet::find`, `insert`, `update`, `delete`, `query`, `query_with`
- `DbSet::find_tracked`, `add_tracked`, `remove_tracked`
- `DbSet::load_collection`, `load_collection_tracked`
- `DbSetQuery::filter`, `order_by`, `limit`, `take`, `paginate`, `count`
- `DbSetQuery::exists`, `any`, `sum`, `avg`, `min`, `max`, `group_by`
- `DbSetQuery::inner_join`, `left_join`, `join`
- `DbSetQuery::try_inner_join_navigation`, `try_left_join_navigation` with typed descriptors and optional aliases
- `DbSetQuery::include` with plain or joined relationship descriptors
- `DbSetQuery::select`, `all_as::<T>()`, `first_as::<T>()`
- `DbSetQuery::with_deleted`, `only_deleted`
- `DbSetGroupedQuery::select_aggregate`, `try_select_aggregate`, `having`, `order_by`, `all_as::<T>()`, `first_as::<T>()`
- `ActiveRecord`, `EntityPersist`, `EntityPrimaryKey`
- `MigrationModelSource`, `model_snapshot_from_source`, `model_snapshot_json_from_source`
- `SoftDeleteProvider`, `SoftDeleteContext`, `SoftDeleteRequestValues`
- `AuditProvider`, `AuditContext`, `AuditRequestValues`
- `TenantScopedEntity`, `ActiveTenant`

Verified advanced module exports:

- `sql_orm::core`
- `sql_orm::query`
- `sql_orm::sqlserver`
- `sql_orm::tiberius`
- `sql_orm::migrate`
- `sql_orm::macros`

## Implemented Features

The following features are implemented in code and have tests or implementation modules backing them:

- Code-first entity metadata via `#[derive(Entity)]`, including table/schema names, primary keys, identity columns, nullability, length, defaults, explicit SQL type hints, precision/scale, indexes, unique indexes, computed columns, rowversion and rename hints.
- Generated static column symbols such as `User::email` for typed predicates, ordering and projections.
- Generated `FromRow` for derived entities and external row materialization through `#[entity_mapping]`.
- Generated `Insertable` and `Changeset` models.
- `DbContext` and typed `DbSet<T>` access from the public crate.
- Simple-key CRUD and named composite-key CRUD for derived entities. [Examples](api.md#composite-keys-in-dbset-crud)
- Query builder over an AST with filters, logical predicate composition, ordering, pagination, limits, joins, counts, scalar aggregates and grouped aggregates.
- SQL Server compiler for select, insert, update, delete, count, exists, scalar aggregates, grouped aggregates, joins, projection aliases, parameters and migration operations.
- Tiberius execution adapter with connection-string parsing, parameter binding, row mapping, health checks, transactions, timeouts, tracing, slow-query options, retry options and optional pooling.
- Typed runtime SQL through `raw<T>()` and `raw_exec()`, plus offline literal SELECT validation through `sql!` with `static-sql`.
- Typed projections through `select(...)`, `all_as::<T>()` and `first_as::<T>()`.
- Typed scalar aggregations through `count()`, `exists()`, `any()`, `sum()`, `avg()`, `min()` and `max()`.
- Grouped aggregate DTOs through `group_by(...).select_aggregate(...).all_as::<T>()`.
- Active Record convenience methods built over `DbSet`.
- Explicit tracking of scalar changes for simple and composite keys, including rollback. Writable external maps support tracked aggregates.
- Optimistic concurrency conflict reporting through `OrmError::ConcurrencyConflict` for rowversion-aware routes.
- Entity policies for audit metadata/schema, soft-delete runtime behavior and opt-in tenant filtering.
- Typed relationship paths with nested `then`, independent includes, batched reads and joined loading.
- Migration snapshots, diff operations, SQL Server DDL generation, scaffold filesystem helpers, update scripts and explicit-target downgrade scripts.
- `examples/todo-app` as a real external example crate with domain, context, HTTP wiring, snapshot exporter and migration artifacts.

## Incomplete Or Explicitly Limited Features

These items exist only with explicit limits or partial scope:

- Graph mutation requires simple foreign keys. Scalar composite-key operations use the named-key APIs.
- Tracking is explicit. Select `first_tracked()` when edits to an included graph should participate in `save_changes()`.
- `db.transaction(...)` supports contexts created from a pool under
  `pool-bb8` by pinning one physical connection for the whole closure.
- `raw<T>()` and `raw_exec()` do not apply ORM filters for `tenant` or `soft_delete`. The caller must write those predicates manually.
- Soft-delete automatic read filters apply to the root entity of `DbSetQuery<E>`, not to every manually joined entity.
- Query aliases for multiple references to the same table are supported through explicit aliases. Fully automatic alias assignment is still not implemented.
- Navigation properties expose metadata, explicit navigation joins, single-navigation includes, join-based and batched collection includes for simple keys, explicit collection loading and a validated simple-FK graph-persistence slice for tracked relationship mutations. Direct many-to-many, automatic lazy loading and composite relationship persistence remain limited or deferred.
- Typed aggregations are implemented for scalar and grouped DTO queries. Use `count_distinct` for a single expression. Window functions, rollups and cubes remain outside the grouped API.
- Audit policy columns are not visible entity fields and do not generate column symbols. Audited entities expose audit-owned columns through `AuditEntity::audit_policy()`.
- `AuditProvider` has a public runtime contract, is transported through contexts, and is applied to insert/update paths when audited entities have missing audit-owned values.
- Migration rollback generation is available only when operation payloads are reversible. Some destructive operations still require manual `down.sql`.
- `migration.rs` is explicitly deferred from the migration artifact MVP.
- Multi-database support is intentionally out of scope.

## Planned-Only Or Deferred Features

The following should not be documented as available behavior:

- Field-level access or generated symbols for policy-contributed audit columns such as `Todo::created_at`.
- Direct many-to-many navigation, automatic lazy loading and graph persistence beyond the validated simple-FK tracking slice.
- Fully automatic table alias assignment for self-joins or repeated table joins.
- Window functions, rollups and cubes in the fluent report builder.
- A Rust `migration.rs` migration API parallel to the current SQL/snapshot artifact flow.
- Database backends other than SQL Server.

## Application guides

Start with [configuration](configuracion.md) for a mixed context, [query composition](query-builder.md) for reads and [graph persistence](relaciones-y-escritura-de-grafos.md) for tracked edits and inserts.

## Dependency Audit

The CI workflow installs `cargo-audit` and runs `cargo audit` against the workspace `Cargo.lock` before the normal formatting, check, test and clippy gates.

`sql-orm-tiberius` uses Tiberius with `native-tls` in this audit cut. The previous `rustls` feature path pulled vulnerable `rustls-webpki` versions through `tiberius 0.12.3`.

Local verification for dependency advisories can be reproduced with:

```sh
cargo install cargo-audit --locked
cargo audit
```

## Related Documents

- [Revisión de la documentación pública del ORM](revision-documentacion-orm.md) — five findings on versioning, the quickstart, queries, policies, and persistence.
- Core concepts: [core-concepts.md](core-concepts.md)
- Public API guide: [api.md](api.md)
- Quickstart: [quickstart.md](quickstart.md)
- Code-first guide: [code-first.md](code-first.md)
- Project README: [../README.md](../README.md)

## Verification Commands Used

- `rg --files`
- `sed -n ... docs/instructions.md docs/tasks.md docs/worklog.md docs/context.md docs/plan_orm_sqlserver_tiberius_code_first.md`
- `sed -n ... Cargo.toml crates/*/Cargo.toml`
- `rg -n "^pub (use|trait|struct|enum|fn|mod)|^pub\\([^)]+\\)" crates/...`
- `rg -n "TODO|todo!|unimplemented!|placeholder|Pending verification|deferred|planned|future|not supported|unsupported" README.md docs crates examples --glob '!target'`
- `rg -n "raw\\(|raw_exec|all_as|first_as|transaction\\(|save_changes|with_tenant|soft_delete|health_check|from_pool|MigrationModelSource|model_snapshot" crates/sql-orm/src crates/sql-orm/tests docs README.md`
