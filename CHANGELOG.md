# Changelog

All relevant `sql-orm` changes are documented in this file.

The project follows an incremental release strategy. This changelog records the
initial `0.1.0` experimental release and the `0.2.0-rc.1` / `0.2.0-rc.2`
pre-release surfaces.

## Unreleased

- Context-generated SQL Server migrations can add, change and remove default constraints on existing columns. Downgrades restore the previous default. [Migration walkthrough](docs/migrations.md#change-a-default-constraint-from-the-context)

- Derived entities and external maps accept typed literal defaults, including exact decimals, Unicode text and binary values. The macros check the SQL storage range, scale and length during compilation. [Default compatibility matrix](docs/code-first.md#literal-defaults-and-storage-limits)

- Writable mapped sets accept partial changesets with domain value objects, nullable edits, composite keys and rowversion checks. [Mapped write inputs](docs/api.md#insert-and-partially-update-an-externally-mapped-model)

- External selectors with a named converter or an explicitly typed function pair accept domain values in parameterized comparisons and membership predicates. [Converted fields](docs/query-builder.md#filter-by-a-converted-domain-value)

- External maps can store domain value objects in scalar columns using a pair of conversion functions or a reusable converter. [Value objects](docs/mapeo-externo-de-entidades.md#map-a-single-column-value-object)

- External maps infer built-in scalar types in `property(Model::field)` and `has_key(Model::id)`, including private fields exposed by getters. [External mapping guide](docs/mapeo-externo-de-entidades.md#generate-the-mapping)

- Derived entities and writable external maps support SQL Server-generated UUIDs and UTC timestamps. Mapped sets accept scalar insert inputs that omit defaulted columns. [Insert examples](docs/api.md#database-generated-values-on-insert)

## [0.2.0-rc.3] - 2026-12-11

- The workspace requires Rust 1.88 or later. The CLI uses Rust 2024 let chains.

- Navigation predicates `where_has` and `where_missing` accept nested paths. `include_filtered(path, predicate)` restricts a specific loaded edge. Existing method signatures for fallible joins retain their error timing. [Navigation composition](docs/query-builder.md#navigation-composition-on-main)

- Derived contexts support `entry(&mut entity).load(collection)` for ordinary and tracked entities. For inferred joins, `inner_join_relation` and `left_join_relation` accept navigation paths and structured FKs. Existing loaders and caller-scoped navigation joins retain their behavior. [Migration guide](docs/relationships.md#migrating-existing-calls)

- Added a [runnable external mapping consumer and adoption guide](examples/external-mapping/README.md) covering a dependency-free domain crate, private keys, mixed contexts, migrations and tracked graph writes.

- Writable external maps support `first_tracked()` and `add_tracked()`. A context can save an aggregate and reconcile edits to the same child across loaded navigation paths. [Tracked external graphs](docs/mapeo-externo-de-entidades.md#track-and-write-external-graphs)

- External maps load declared reference and collection fields through `include` and nested `then`. Graph terminals return the domain model. Generic consumers that decode `IncludePath::Target` can use `GraphEntity::read_graph_row`; derived entities delegate to their existing `FromRow` implementation. [External graph reads](docs/mapeo-externo-de-entidades.md#load-domain-navigations)

- Structured foreign keys on derived entities and external mappings support `where_has`, `where_missing`, and inferred inner and left joins. Destination policies apply even when the domain only stores a scalar FK. [Foreign key queries](docs/mapeo-externo-de-entidades.md#query-by-foreign-key-without-a-navigation)

- External mappings can declare a foreign key with zero, one or two navigation fields. A unique foreign key supports one-to-one relationships. [External relationships](docs/mapeo-externo-de-entidades.md#relationships-with-optional-navigation-fields)

- External entity configurations support `has_tenant`, `has_audit` and `has_soft_delete`. Snapshot exports include the policy columns, and mapped CRUD uses context values for them. [Configuration and migrations](docs/mapeo-externo-de-entidades.md#migrations-and-policy-configuration)

- External mappings can opt into `MappedDbSet::insert`, `update` and `delete` with `writable`. SQL Server returns generated keys and rowversions, and a rejected materialization rolls back the write. [Mapped writes](docs/mapeo-externo-de-entidades.md#write-externally-mapped-models)

- A derived context can combine `MappedDbSet<M>` and `DbSet<E>`. Mapped queries return the domain model from `first()` and `all()`. [Mapped reads](docs/mapeo-externo-de-entidades.md#query-from-a-context)

- `#[entity_mapping(Model)]` generates typed column selectors, metadata and row materialization from an infrastructure configuration. Domain factories can validate private state. [External mapping](docs/mapeo-externo-de-entidades.md#generate-the-mapping)

- External configurations can declare keys and column options with typed selectors such as `Employee::id`. The selectors reuse query predicates and preserve renamed SQL columns. [Fluent configuration](docs/mapeo-externo-de-entidades.md#configure-typed-properties)

- Infrastructure can implement `EntityMapping` to materialize an external domain model from a row. `DerivedMapping<E>` adapts existing entities to the same read contract. [External mapping](docs/mapeo-externo-de-entidades.md#implement-a-map-manually)

- `DbSet::insert` accepts dependent collections declared with `#[orm(relation = Order::Lines)]` on an input field. It returns the inserted parent and children with generated keys and values. [Immediate graph inserts](docs/relaciones-y-escritura-de-grafos.md#create-an-order-with-insert)

- Include queries support `first_tracked()`. Edits to loaded native navigations participate in `save_changes()`, including filtered collections and optional references. [Tracked order example](docs/relaciones-y-escritura-de-grafos.md#create-or-edit-with-save_changes)

- `add_tracked(order)` now includes new dependents in native `has_many` vectors when saving an Added root. Generated IDs and foreign keys are returned on `order.lines`. [Example](docs/relaciones-y-escritura-de-grafos.md#create-or-edit-with-save_changes)

- A single `save_changes()` inserts explicitly tracked parents and children with generated keys. A confirmed rollback restores pending entries for retry. [Example](docs/relaciones-y-escritura-de-grafos.md#register-tracked-children-explicitly)

- Native `Option<T>` and `Vec<T>` navigations load through `include`, `joined` and chained `then` with the same SQL and visibility policies as wrappers. [Examples](docs/navigation.md#native-navigation-fields)

- Entity derives support annotated native `Option<T>` and `Vec<T>` navigation fields and infer the target from the field type. [Mapping example](docs/navigation.md#native-navigation-fields)

- Active Record and `save_changes` support composite primary keys. `find_tracked_by_key` accepts named components in any order. [Usage](docs/api.md#composite-keys-in-dbset-crud)

- DbSet CRUD supports composite primary keys. Use `find_by_key`, `update_by_key` and `delete_by_key` with named components in any order. [Examples](docs/api.md#composite-keys-in-dbset-crud)

- **Breaking change.** Navigation APIs now take typed relationship descriptors.
  Migrate string-based includes to `query.include(User::Posts)`. The generated
  constant and `User::fields().posts` select the same navigation. Replace
  `include_one(rel)?` and joined `include_many(rel)?` with
  `include(rel.joined())`. For batched reads use `include(rel)`. All strategies
  return the same graph builder. [Migration examples](docs/query-builder.md#migrating-relation-names)
- Chain `include` for sibling navigations and `then` for nested paths. Windowed
  collection reads page root identities before loading their children. On
  derived models, a scalar FK already supports filters and explicit joins.
  Structured foreign keys also support inferred joins and existence predicates
  without a navigation field. [Version compatibility](docs/version-compatibility.md)
- `query!` composes typed entity reads, nested graphs and DTO or aggregate
  projections. `inspect` exposes parameterized read plans before execution.
  The optional `static-sql` feature provides `sql!` for checked SELECT literals.
  [Query composition contract](crates/sql-orm/src/query_contract.md)
- rust-analyzer can highlight the offending SQL token inside a checked literal on save. [Editor configuration](docs/raw-sql.md#highlight-sql-errors-in-the-editor)
- The CLI can capture and check the result metadata of external views and tables
  for offline use with `sql!`. [External catalogs](docs/raw-sql.md#external-view-and-table-catalogs)
- Explicit mutations of tracked relationships with a simple foreign key can move a dependent to a different parent, insert a new dependent, or clear an optional relationship with `SET NULL`. Saving rejects conflicting assignments and removal of a required relationship without an explicit delete. See the [FK move and conflict fixtures](https://github.com/Estebanarteaga94/mssql-orm/tree/024eca7/crates/sql-orm/tests), [dependent inserts](https://github.com/Estebanarteaga94/mssql-orm/commit/f9c06c0) and [nullable removals](https://github.com/Estebanarteaga94/mssql-orm/commit/451fe4a).
- Query compilation checks pagination bounds (`93cf8ae`) and table/alias scope (`85dace9`). First-row terminals cap the SQL result where supported (`eb67db2`). Entity reads and includes validate explicit root projections before acquiring a connection (`a9f7e23`).
- Collection includes enforce their joined-row limit during the driver read (`9aa3cd1`). A dedicated CI job defines SQL Server integration checks (`f51f8d2`).

The source references below correspond to the commit recorded in each published
`sql-orm` package's `.cargo_vcs_info.json`.

## [0.2.0-rc.2] - 2026-05-22

Pre-release focused on stabilization and hardening after the `0.2.0-rc.1`
candidate. This cut closes Stages 25 to 29. [Tagged source](https://github.com/Estebanarteaga94/mssql-orm/tree/v0.2.0-rc.2)

<a id="etapa-25-generated-sql-and-public-ast-hardening"></a>

### Stage 25: Generated SQL And Public AST Hardening

- Hardened dynamic SQL function expressions by replacing
  `Expr::function(name, args)` with allowlisted functions or strict identifier
  validation, keeping any raw-function escape hatch explicitly unsafe.
- Prevented accidental all-row `UPDATE` and `DELETE` compilation by requiring a
  predicate by default or an explicit `allow_all_rows()` opt-in.
- Validated custom `Insertable` and `Changeset` payloads against
  `EntityMetadata` before compiling writes, including non-insertable and
  non-updatable columns.
- Added literal `LIKE` pattern escaping for `%`, `_` and `[ ]`.
- Removed dynamic include alias leaks by moving away from leaked `&'static str`
  aliases.

<a id="etapa-26-raw-sql-parameters-and-retry-hardening"></a>

### Stage 26: Raw SQL, Parameters And Retry Hardening

- Replaced raw placeholder byte scanning with tokenizer-aware validation that
  ignores literals, quoted identifiers and comments.
- Classified raw SQL retry behavior through explicit execution kinds instead of
  inferring safety from a leading `SELECT`.
- Added regression coverage for placeholder-looking text that is not an actual
  parameter.

<a id="etapa-27-transaction-and-connection-hardening"></a>

### Stage 27: Transaction And Connection Hardening

- Prevented accidental interleaving through cloned direct `SharedConnection`
  handles while a direct transaction is active.
- Redacted secrets from connection configuration debug output and narrowed exposure
  of full connection strings.

<a id="etapa-28-migration-and-script-hardening"></a>

### Stage 28: Migration And Script Hardening

- Centralized SQL string literal escaping for migration script generation.
- Marked raw migration fragments such as custom SQL types, defaults and computed
  SQL as unsafe fragments or migrate them to explicit fragment types.
- Replaced semicolon-based SQL script splitting with tokenizer-aware script
  splitting that respects literals, comments and `GO` batches.

<a id="etapa-29-errors-sql-server-types-and-release-hygiene"></a>

### Stage 29: Errors, SQL Server Types And Release Hygiene

- Introduced richer structured `OrmError` variants while preserving useful
  display messages.
- Extended SQL Server row type support documentation and implementation for
  common missing types such as `time` and `datetimeoffset`.
- Added dependency audit checks to CI.
- Aligned workspace versions, README install snippets, lockfiles and release
  text for `0.2.0-rc.2`.

The future Stage 21+ tracking roadmap remains lower priority than this
stabilization release.

## [0.2.0-rc.1] - 2026-05-17

Pre-release focused on stabilizing existing experimental or blocked surfaces
and adding typed aggregations. [Packaged source](https://github.com/Estebanarteaga94/mssql-orm/tree/086576a)

<a id="etapa-20-navigation-properties"></a>

### Stage 20: Navigation Properties

- Navigation properties are part of the `0.2.0-rc.1` surface.
- `Navigation<T>`, `Collection<T>`, `LazyNavigation<T>`, and
  `LazyCollection<T>` wrappers.
- `belongs_to`, `has_one`, and `has_many` metadata generated by
  `#[derive(Entity)]`.
- Compile-time validation for ambiguous navigation declarations, missing
  foreign keys, wrong wrappers, target mismatches, unsupported direct
  `many_to_many`, and invalid tracked collection loading.
- Aliased table support in the query AST and SQL Server compiler for repeated
  joins, self-joins, and inferred navigation joins.
- Explicit navigation joins through `try_inner_join_navigation(...)`,
  `try_left_join_navigation(...)`, and `_as` variants without replacing manual
  joins.
- `include(...)` / `include_as(...)` for one `belongs_to` or `has_one`
  navigation.
- `include_many(...)` / `include_many_as(...)` for one `has_many` collection
  through join loading, grouped by root primary key.
- Bounded join loading for collections with `max_joined_rows(...)`,
  `unbounded_join()`, and an explicit `split_query()` selector that currently
  returns a not-implemented error.
- Explicit collection loading through `load_collection(...)` and
  `load_collection_tracked(...)`.
- Policy filters for included `tenant` and default `soft_delete` entities are
  applied in the include join predicate.
- Navigation documentation is available in `docs/navigation.md`, with links
  from the API, query builder, relationships, and core concepts guides.
- Navigation is covered by public `trybuild` fixtures, SQL snapshots for
  aliases/includes/policy filters, and optional SQL Server runtime tests for
  `belongs_to`, `has_one`, `has_many`, explicit loading, tracked explicit
  loading, and bounded graph loading.
- Keep direct many-to-many navigation deferred; the supported shape is an
  explicit join entity with ordinary foreign keys and supported `belongs_to` /
  `has_many` navigations.
- Split-query loading for large `has_many` collections remains deferred; the
  current `split_query()` builder returns a clear not-implemented error.
- Keep lazy loading as opt-in state only unless a future explicit async loader
  with a context-bearing value is designed and validated.

<a id="etapa-21-tracking-stabilization"></a>

### Stage 21: Tracking Stabilization

- Audit public surfaces that had been marked as experimental, pending
  verification, or deferred. Initial inventory is recorded in
  `docs/stability-audit.md`.
- Define stability criteria for `Tracked<T>`, `EntityState`, `find_tracked`, `add_tracked`, `remove_tracked`, and `save_changes()`. The criteria are recorded in `docs/tracking-stability.md`.
- Replace the current experimental tracking assumptions with stable unit-of-work guarantees, transaction behavior, policy integration, and public tests. The stable explicit tracking surface now covers deterministic identity registration, registry-owned pending `Added`/`Modified`/`Deleted` snapshots after wrapper drop or consume, reattaching detached loaded identities from registry snapshots, rejecting persisted identity collisions against live or detached entries, stable missing-registration error precedence during persisted identity sync, preserving the tracking registry when `save_changes()` opens its internal transaction, reusing already tracked related snapshots in `load_collection_tracked(...)`, `load_collection(...)`, `include(...)` and `include_many(...)`, explicit detach/clear behavior, structural no-op detection for `Modified` entities, deterministic `save_changes()` operation ordering for simple foreign keys, no-op phase short-circuits, registry idempotency, tenant/audit runtime coverage for `save_changes()`, public trybuild coverage, and generated rustdoc for `save_changes()`.
- The first stable-cut identity-map policy is explicit: one live `Tracked<T>` handle per persisted identity per context; detached entries may be reattached, duplicate live handles are rejected with `OrmError`, and registry-owned snapshots can be accepted or replaced after persistence without requiring the original wrapper to stay alive.
- Integrate stable `save_changes()` with transaction semantics, optimistic concurrency, `soft_delete`, `tenant`, audit providers, Active Record, explicit state APIs, primary-key limits, public tests, rustdoc, and final documentation.
- The wrapper-lifetime blocker for pending `Added`, `Modified`, and `Deleted` work has been removed, final Stage 21 validation plus runtime coverage are recorded, and the release-level compatibility decision promotes `Tracked<T>` and `save_changes()` to stable for explicit single-primary-key tracking.
- `examples/todo-app` was revalidated against real SQL Server on 2026-05-17 using local `tempdb`: fixture setup, ignored smoke test, HTTP read endpoints and migration script apply passed.
- Multiple live handles for the same persisted identity, direct many-to-many
  relationship persistence beyond explicit join entities, and composite primary
  key tracking remain future roadmap items.

<a id="etapa-22-transactions-from-pool"></a>

### Stage 22: Transactions From Pool

- Stabilize transactions for contexts created from pools by pinning one physical connection for the full transaction closure.
- Preserve the current `db.transaction(...)` API for direct connections while adding support for `SharedConnection::Pool`.
- Ensure timeouts, tracing, disabled retry inside transactions, audit, tenant, `soft_delete`, and tracking all use the pinned transactional connection.
- Validate commit, rollback, and error behavior with focused unit coverage and optional real SQL Server integration tests.
- The pooled transaction path is implemented behind `pool-bb8`: `SharedConnection::Pool` acquires one owned pooled connection, installs it as the pinned transaction connection, reuses it through `SharedConnection::lock()`, disables retry for the transaction scope, restores retry and clears the pinned slot after commit, rollback, closure errors, `save_changes()` errors, and transaction setup/finish cleanup paths.
- Coverage now includes pool-backed commit, rollback and nested-transaction rejection, `save_changes()` with tenant/audit/soft_delete/tracking inside a pooled transaction, cleanup after a `save_changes()` error, and unit coverage for artificial `BEGIN`, `COMMIT`, and `ROLLBACK` cleanup plans.

<a id="etapa-23-migration-downgrade"></a>

### Stage 23: Migration Downgrade

- Safe `sql-orm-cli database downgrade` workflow is implemented using existing `down.sql`, migration history and checksums, with explicit targets and clear errors for non-reversible migrations.
- `database downgrade --target <MigrationId|0>` generates a reviewable SQL script by default.
- `database downgrade --target <MigrationId|0> --execute` applies the same generated script through the Tiberius adapter.
- Downgrade requires an explicit inclusive target, validates local `up.sql` checksums against history, runs rollback migrations in reverse order, and executes each rollback inside its own transaction before deleting the history row.
- Downgrade fails clearly when `down.sql` is missing, `up.sql` is missing, checksum validation fails, migrations are missing locally, or a migration has no executable reversible payload.
- Filesystem/CLI behavior is covered by unit tests, and the opt-in SQL Server test validates the real `database update --execute` to `database downgrade --execute` roundtrip when `SQL_ORM_TEST_CONNECTION_STRING` is configured.

<a id="etapa-24-typed-aggregations"></a>

### Stage 24: Typed Aggregations

- Added typed aggregation APIs for `exists` / `any`, `sum`, `avg`, `min`, and
  `max`.
- Added grouped aggregate queries with `group_by`, explicit aliases, DTO
  materialization through `FromRow`, and SQL Server `GROUP BY` / basic
  `HAVING` support.
- Preserved query boundaries: aggregation structure lives in `sql-orm-query`,
  SQL generation lives in `sql-orm-sqlserver`, and execution remains in
  `sql-orm-tiberius`.
- Validated aggregation behavior with SQL snapshots, public `trybuild`
  fixtures, optional real SQL Server tests, and documentation updates.

## [0.1.0] - 2026-05-15

Initial experimental code-first ORM release for Rust and SQL Server, built on top of Tiberius. [Packaged source](https://github.com/Estebanarteaga94/mssql-orm/tree/0693811)

### Available

- Modular workspace with separate crates:
  - `sql-orm-core`
  - `sql-orm-macros`
  - `sql-orm-query`
  - `sql-orm-sqlserver`
  - `sql-orm-tiberius`
  - `sql-orm-migrate`
  - `sql-orm-cli`
  - `sql-orm`
- Public `sql-orm` crate with a `prelude` and selected advanced reexports.
- `#[derive(Entity)]` with static metadata, generated `FromRow`, and column symbols.
- Code-first attributes for tables, schemas, columns, primary keys, identity columns, SQL Server types, length, precision, scale, nullability, defaults, computed columns, rowversion, indexes, foreign keys, and explicit rename hints.
- `#[derive(Insertable)]` and `#[derive(Changeset)]` for write payloads.
- `#[derive(DbContext)]` with `DbSet<T>`, direct connections, health checks, runtime transactions, and a metadata source for migrations.
- Basic public CRUD over `DbSet<T>`:
  - `find`
  - `insert`
  - `update`
  - `delete`
- Public query builder with:
  - typed predicates (`eq`, `ne`, `gt`, `gte`, `lt`, `lte`, `is_null`, `is_not_null`)
  - string predicates (`contains`, `starts_with`, `ends_with`)
  - logical composition (`and`, `or`, `not`)
  - `order_by`
  - `limit`
  - `take`
  - `paginate`
  - `all`
  - `first`
  - `count`
  - explicit joins (`inner_join`, `left_join`)
  - aliased joins and aliased column references for repeated joins and self-joins
- Public typed projections on `DbSetQuery` with `select(...)`, `all_as::<T>()`, and `first_as::<T>()` for DTOs that implement `FromRow`.
- Typed raw SQL with `DbContext::raw<T>(...)`, `DbContext::raw_exec(...)`, `@P1..@Pn` parameters, `FromRow` materialization, and command execution.
- AST in `sql-orm-query` without direct SQL generation.
- SQL Server compiler in `sql-orm-sqlserver` for queries and migration DDL, using `@P1..@Pn` parameters.
- Tiberius adapter with connection handling, execution, row mapping, transactions, timeouts, tracing, slow query logs, bounded retries, health checks, and optional pooling behind the `pool-bb8` feature.
- Basic Active Record:
  - `Entity::query(&db)`
  - `Entity::find(&db, id)`
  - `entity.save(&db)`
  - `entity.delete(&db)`
- Optimistic concurrency with `rowversion` and `OrmError::ConcurrencyConflict`.
- Experimental change tracking foundations with `Tracked<T>`, `EntityState`,
  `find_tracked`, `add_tracked`, `remove_tracked`, and `save_changes`; the
  stable explicit single-primary-key tracking contract is part of
  `0.2.0-rc.1`.
- Code-first migrations:
  - `ModelSnapshot`
  - JSON serialization/deserialization
  - schema, table, column, index, and foreign-key diffs
  - explicit table and column renames
  - SQL Server DDL for supported operations
  - generated `down.sql` when the full plan is reversible with the available payload
  - destructive-change blocking by default in `migration add`
  - idempotent `database update` script with migration history, checksums, and one transaction per migration
- `sql-orm-cli` commands:
  - `migration add`
  - `migration list`
  - `database update`
  - `database update --execute`
  - `--model-snapshot`
  - `--snapshot-bin`
- `examples/todo-app` with a relational domain, public query builder usage, minimal HTTP endpoints, health check, optional pooling, and a reproducible smoke flow against real SQL Server.
- Initial public documentation:
  - `README.md`
  - `docs/quickstart.md`
  - `docs/code-first.md`
  - `docs/api.md`
  - `docs/query-builder.md`
  - `docs/relationships.md`
  - `docs/transactions.md`
  - `docs/migrations.md`
  - `docs/entity-policies.md`

### Entity Policies

- The release introduces the `Entity Policies` concept.
- `#[derive(AuditFields)]` defines reusable audit columns.
- `#[orm(audit = Audit)]` expands audit columns into `EntityMetadata.columns`.
- `AuditEntity::audit_policy()` exposes the subset of audit-owned columns for audited entities without adding a second snapshot, diff, or DDL path.
- Audit columns still participate as normal metadata/schema columns in `EntityMetadata.columns`, snapshots, diffs, and DDL.
- `#[derive(SoftDeleteFields)]` and `#[orm(soft_delete = SoftDelete)]` add runtime soft-delete behavior, default read visibility, and schema columns through the normal column pipeline.
- `#[derive(SoftDeleteFields)]` also implements `SoftDeleteValues`, enabling typed request values through `with_soft_delete_values(SoftDelete { ... })` on `SharedConnection` and derived `DbContext`s.
- `#[derive(TenantContext)]` and `#[orm(tenant = CurrentTenant)]` add opt-in tenant scoping with mandatory filters on the root entity and tenant insert auto-fill/validation.

### Explicit Exclusions

- SQL Server is the only supported backend.
- Multi-database support is not available.
- The packaged builder already includes `include` and `include_many`. The release notes document navigation as a supported feature in `0.2.0-rc.1`.
- High-level typed aggregations and `group_by` are not available in `0.1.0`;
  aggregation APIs are part of the `0.2.0-rc.1` pre-release surface.
- `count()` does not preserve joins in this release.
- Public CRUD and Active Record are oriented around simple primary keys.
- `Tracked<T>` and `save_changes()` were not stable in `0.1.0`; the explicit
  single-primary-key tracking surface is part of `0.2.0-rc.1`. Composite
  primary keys and relationship graph persistence remain documented limits.
- Savepoints are not available.
- Pool-backed `db.transaction(...)` through `from_pool(...)` is part of
  `0.2.0-rc.1`, not the `0.1.0` release surface.
- The packaged write paths support audit values for inserts and updates.
- `audit = Audit` does not add visible Rust fields or entity column symbols.
- `timestamps` and automatic `soft_delete`/`tenant` filters over manually joined entities remain deferred.
- `raw<T>()` and `raw_exec()` do not automatically apply ORM `tenant` or `soft_delete` filters.
- `migration.rs` is outside the current MVP.

### Known Validation

- The workspace has local validation and CI for formatting, compilation, tests, and clippy.
- `trybuild` covers public derives and macro errors.
- SQL snapshots cover compiled queries and migrations.
- Real SQL Server tests depend on `SQL_ORM_TEST_CONNECTION_STRING`. The executable downgrade roundtrip belongs to the rc.1 validation suite.
- The `todo-app` example has a reproducible smoke flow using `DATABASE_URL`;
  the latest recorded local SQL Server validation passed on 2026-05-17.

### Reference Documentation

- Public API: [docs/api.md](docs/api.md)
- Quickstart: [docs/quickstart.md](docs/quickstart.md)
- Code-first: [docs/code-first.md](docs/code-first.md)
- Query builder: [docs/query-builder.md](docs/query-builder.md)
- Relationships and joins: [docs/relationships.md](docs/relationships.md)
- Transactions: [docs/transactions.md](docs/transactions.md)
- Migrations: [docs/migrations.md](docs/migrations.md)
- Entity Policies: [docs/entity-policies.md](docs/entity-policies.md)
