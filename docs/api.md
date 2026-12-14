# Public API

This document is a compact inventory of the current public surface exposed by the root crate `sql-orm`.

For consumer code, the recommended entry point is:

```rust
use sql_orm::prelude::*;
```

The root crate concentrates the user API and reexports selected internals for tests, tooling, and advanced cases. Responsibilities remain separated by crate: `query` builds ASTs, `sqlserver` compiles SQL, `tiberius` executes, `migrate` manages snapshots/diffs/migrations, and `core` defines shared contracts.

See also [Core concepts](core-concepts.md) and
[Navigation properties](navigation.md).

## Write a model with converted properties

Construct `Customer` using its domain types and pass the model to `db.customers.insert(&customer)` or `db.customers.update(&customer)`. Awaiting either call returns the materialized result with the configured decoder applied. For a loaded, tracked model, edit its `Email` property and call `save_changes()`. [Converted filters](query-builder.md#filter-by-a-converted-domain-value) · [Tracked writes](tracking-unit-of-work.md#edit-a-converted-scalar)

## Insert and partially update an externally mapped model

In the development version after rc.3, infrastructure can declare separate inputs for creating a row and editing selected fields. Register a writable `CustomerMap`. With `has_converter(EmailConverter)` or an explicitly typed function pair on the map, an input can carry the domain `Email` directly. A fully inferred function pair accepts its SQL storage type in the payload.

```rust
#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct NewCustomer {
    name: String,
    email: Email,
    phone: Option<String>,
}

#[derive(Changeset, Default)]
#[orm(mapping = CustomerMap)]
struct UpdateCustomer {
    name: Option<String>,
    email: Option<Email>,
    phone: Option<Option<String>>,
}

let saved = db.customers.insert_input(NewCustomer {
    name: "Ana".into(),
    email: Email::new("ana@example.org".into())?,
    phone: Some("555".into()),
}).await?;

let updated = db.customers.update_input(saved.id, UpdateCustomer {
    name: Some("Ana Pérez".into()),
    ..Default::default()
}).await?;
```

Here SQL Server generates the ID and supplies the default for the omitted active flag. The partial update sends only the new name. The ORM reads the resulting row, including its unchanged phone, email and active flag. A missing or tenant-invisible key yields `Ok(None)`. Each awaited call sends its own write. [SQL Server test](../crates/sql-orm/tests/mapped_inputs.rs)

| Update input for a nullable phone | Effect |
| --- | --- |
| `phone: None` | Preserve the stored phone. |
| `phone: Some(None)` | Set the column to SQL NULL. |
| `phone: Some(Some("555".into()))` | Store the supplied number. |

For a composite primary key, use `update_input_by_key` with a `ColumnValue` for each key component using its physical column name. An empty changeset or an attempted edit to a key or policy-owned column returns an error. The context applies its tenant restriction and audit values. On a rowversion map, include the original token in an `Option<Vec<u8>>` field named for the mapped version. The token participates in the WHERE clause. A stale token on a visible row yields `OrmError::ConcurrencyConflict`. Use the version from the returned model for your next edit. [Concurrency tests](../crates/sql-orm/tests/external_crud.rs) · [Tenant and audit tests](../crates/sql-orm/tests/external_policies.rs) · [Entity policies](entity-policies.md)

## Database-generated values on insert

In the development version after rc.3, an external map can give SQL Server ownership of a UUID or creation timestamp. Import `sql_orm::prelude::*` and configure the fields on your writable map.

```rust
b.has_key(Customer::id)
    .generated_on_insert(Sql::new_sequential_id);
b.property(Customer::created_at)
    .generated_on_insert(Sql::utc_now);
b.property(Customer::active).has_default(true);
```

A derived entity can use `#[orm(primary_key, generated_on_insert = Sql::new_sequential_id)]` on its UUID and `#[orm(generated_on_insert = Sql::utc_now)]` on its timestamp. Both mapping styles export the default expression through column metadata. Generate and apply the [default constraint migration](migrations.md#change-a-default-constraint-from-the-context) before writing. Use `Sql::new_id` for a random UUID. For an application-assigned UUID, declare an ordinary UUID key and supply its value, including a nil UUID if that is the intended key.

An infrastructure-owned insert input lists the scalar values the caller supplies. Given the map above and a table where all other required columns have defaults, the empty input below lets the server choose every value.

```rust
#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct NewCustomer {}

let customer = db.customers.insert_input(NewCustomer {}).await?;
assert!(!customer.id.is_nil());
assert!(customer.active);
```

The SQL Server fixture uses the table `dbo.derived_customers`. Its defaults are `NEWSEQUENTIALID()` for `id`, `SYSUTCDATETIME()` for `created_at`, `1` for `active` and `N'default note'` for the nullable `note`. The last default is defined in the fixture's table DDL. With the empty input above, the compiler emits:

```sql
INSERT INTO [dbo].[derived_customers] OUTPUT INSERTED.* DEFAULT VALUES
```

The returned `Customer` contains the generated UUID and UTC timestamp, `active == true` and `note == Some("default note".into())`. To override the last two defaults, include those properties in the input:

```rust
#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct CustomerFlags {
    active: bool,
    note: Option<String>,
}

let saved = db.customers.insert_input(CustomerFlags {
    active: false,
    note: None,
}).await?;
```

```sql
INSERT INTO [dbo].[derived_customers] ([active], [note]) OUTPUT INSERTED.* VALUES (@P1, @P2)
```

Here `@P1` is `false` and `@P2` is a typed SQL NULL. The returned model has `active == false`, `note == None` and fresh server-generated values for `id` and `created_at`. A full-model `insert(&customer)` on this map sends the same two insertable scalar columns, even if the Rust model already contains an ID and timestamp. [Compiler and SQL Server regression](../crates/sql-orm/tests/generated_defaults.rs)

For an **application-assigned UUID**, an ordinary key sends the supplied value. An explicit `Uuid::nil()` is the all-zero UUID and participates in primary-key uniqueness. To support both ownership choices on one column, the [runnable Customer workflow](customer-workflow.md) uses `.has_default(Sql::new_sequential_id)`: a full insert sends the application's UUID, while an input omitting the key requests a database-generated value. For a parent and child written together, see [generated keys in graphs](relaciones-y-escritura-de-grafos.md#server-generated-uuids).

## Choose an entry point on main

| Application task | Public API | Result |
| --- | --- | --- |
| Query a derived entity or externally mapped domain type | `DbSet<E>::query()` or `MappedDbSet<M>::query()` | A deferred builder. Use `all()` for a list or `first()` for an optional result. |
| Load related domain objects | `include(Order::Lines.then(Line::Product))` | The root with its declared navigation fields populated. |
| Test for a related row | `where_has`, `where_missing` | Filters roots through a declared relationship, including a structured FK without a navigation. |
| Return a report | `select_as::<Dto>(...)` | Rows mapped to the selected DTO. |
| Load a collection on an existing derived entity | `db.entry(&mut order).load(Order::Lines).await?` | Populates the collection on an ordinary or tracked root. |
| Save edits to a loaded graph | `first_tracked()` followed by `save_changes()` | Persists tracked changes in the context's unit of work. |
| Write a literal SELECT against a known schema | `sql!` with the `static-sql` feature | Checks supported SQL against a snapshot during compilation and returns a typed query. |

For the crates.io rc.2 surface, start with the [published quickstart](quickstart.md). To set up a context on main, follow the [configuration guide](configuracion.md). For usage examples, see the [external mapping consumer](../examples/external-mapping/README.md) and [query builder](query-builder.md).

## Public Derives

The following derives are available from the public crate:

- `#[derive(Entity)]`
- `#[derive(Insertable)]`
- `#[derive(Changeset)]`
- `#[derive(FromRow)]`
- `#[derive(DbContext)]`
- `#[derive(AuditFields)]`
- `#[derive(SoftDeleteFields)]`
- `#[derive(TenantContext)]`

Basic example:

```rust
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "dbo")]
struct User {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,

    #[orm(length = 180)]
    email: String,
}

#[derive(Insertable)]
#[orm(entity = User)]
struct NewUser {
    email: String,
}

#[derive(Changeset)]
#[orm(entity = User)]
struct UpdateUser {
    email: Option<String>,
}

#[derive(FromRow)]
struct UserSummary {
    id: i64,
    #[orm(column = "email_address")]
    email: String,
    display_name: Option<String>,
}

#[derive(DbContext)]
struct AppDb {
    pub users: DbSet<User>,
}
```

`#[derive(FromRow)]` is available for DTOs used by typed projections and typed raw SQL. It supports structs with named fields, default aliases from field names, explicit field aliases with `#[orm(column = "...")]`, and nullable or missing projected columns through `Option<T>`.

## Model Contracts

The prelude exposes the main metadata and mapping contracts:

- `Entity`
- `EntityMetadata`
- `EntityColumn`
- `Navigation<T>`
- `Collection<T>`
- `LazyNavigation<T>`
- `LazyCollection<T>`
- `ColumnMetadata`
- `PrimaryKeyMetadata`
- `IdentityMetadata`
- `IndexMetadata`
- `IndexColumnMetadata`
- `ForeignKeyMetadata`
- `NavigationMetadata`
- `NavigationKind`
- `ReferentialAction`
- `EntityPolicy`
- `EntityPolicyMetadata`
- `SqlServerType`
- `SqlTypeMapping`
- `SqlValue`
- `ColumnValue`
- `Row`
- `FromRow`
- `Insertable`
- `Changeset`
- `OrmError`

Typical use:

```rust
let metadata = User::metadata();
let email_column = User::email;

assert_eq!(metadata.table, "users");
assert_eq!(email_column.column_name(), "email");
```

Default Rust-to-SQL Server type conventions include `bool` -> `bit`, integer
types -> SQL Server integer types, `String` -> `nvarchar(255)`, `Vec<u8>` ->
`varbinary(max)`, `uuid::Uuid` -> `uniqueidentifier`,
`rust_decimal::Decimal` -> `decimal(18, 2)`, `chrono::NaiveDate` -> `date`,
`chrono::NaiveTime` -> `time`, `chrono::NaiveDateTime` -> `datetime2`, and
`chrono::DateTime<chrono::FixedOffset>` -> `datetimeoffset`. `MssqlRow`
materializes those SQL Server types back into the corresponding `SqlValue`
variants before `FromRow` / `SqlTypeMapping` converts them into user structs.

Navigation fields declared with `Navigation<T>`, `Collection<T>`,
`LazyNavigation<T>` or `LazyCollection<T>` are not persisted columns.
`#[derive(Entity)]` accepts `belongs_to`, `has_one` and `has_many` attributes,
excludes those fields from `ColumnMetadata`, emits `NavigationMetadata`, and
initializes eager wrappers empty and lazy wrappers unloaded when materializing
an entity without an explicit include/load operation.

The full navigation guide is [Navigation properties](navigation.md).

Direct `many_to_many` navigation attributes are rejected. Model many-to-many
relationships as explicit join entities with ordinary foreign keys and
supported `belongs_to` / `has_many` navigations until relationship-update
semantics are stable.

## DbContext and DbSet

The main data-access API is:

- `DbContext`
- `DbSet<T>`
- `DbSetQuery<T>`
- `DbContextEntitySet<T>`
- `SharedConnection`
- `connect_shared(...)`
- `connect_shared_with_options(...)`
- `connect_shared_with_config(...)`

`#[derive(DbContext)]` generates inherent methods on your context:

- `connect(...)`
- `connect_with_options(...)`
- `connect_with_config(...)`
- `from_connection(...)`
- `from_shared_connection(...)`
- `health_check().await`
- `transaction(|tx| async move { ... }).await`
- `save_changes().await`
- `from_pool(...)` when the [consumer forwards and enables the pool feature](transactions.md#pool-support)

`DbSet<T>` exposes CRUD and query operations:

- `find(key).await`
- `insert(model).await` accepts a flat input or an input with typed dependent collections. [Order and lines example](relaciones-y-escritura-de-grafos.md#create-an-order-with-insert)
- `update(key, changeset).await`
- `delete(key).await`
- `query()`
- `query_with(select_query)`
- `entity_metadata()`
- `find_tracked(key).await`
- `add_tracked(entity)`
- `remove_tracked(&mut tracked)`

Relevant limits:

- Scalar lookups accept a single key. Use `find_by_key` or `find_tracked_by_key` for composite keys.
- The published rc.2 tracking contract covers simple keys. On main, named composite keys also support tracked scalar writes. Relationship mutations require simple keys.
- Pending `Added`, `Modified` and `Deleted` tracking work is held by the
  context registry after the wrapper is dropped or consumed. Explicit
  `detach_tracked(...)`, `Tracked::detach()` and `clear_tracker()` still remove
  work from the current unit of work.
- Wrapper lifetime is no longer required for those pending operations.
- A detached loaded identity can reattach to registry-owned original/current
  snapshots. A second live `Tracked<T>` handle for the same persisted identity
  in one context is rejected with `OrmError`.
- Registry-owned snapshots are also used when `save_changes()` accepts no-op
  modifications or synchronizes persisted rows, so those paths do not require
  the original wrapper to remain alive.
- On the development branch after rc.2, navigation wrapper mutations are graph update commands only for the validated
  simple-FK tracking slice: dependent insert, FK move and optional removal as
  `SET NULL`. Required removals without explicit dependent delete, conflicting
  assignments, direct many-to-many and composite relationship shapes are
  rejected or remain out of scope.
- With `pool-bb8`, `db.transaction(...)` is supported for contexts created
  from `from_pool(...)`. The runtime pins one physical pooled connection for
  the full closure, reuses it for `save_changes()`, tenant, audit and
  soft-delete paths, disables retry while the transaction is active, and clears
  the pinned slot after commit, rollback or transaction setup errors.

The current inventory of deferred and blocked public surfaces is tracked in
[Stability audit](stability-audit.md). The criteria used to stabilize tracking are tracked in
[Tracking stability criteria](tracking-stability.md).

### Composite keys in DbSet CRUD

Mark each key field with `#[orm(primary_key)]`. Use the generated column
symbols to pass named components in any order. The ORM binds them in the order
declared by primary-key metadata.

```rust
let key = || [
    ColumnValue::new(Line::order_id.column_name(), SqlValue::I64(42)),
    ColumnValue::new(Line::line_no.column_name(), SqlValue::I32(2)),
];
let line = db.lines.find_by_key(key()).await?;
let updated = db.lines.update_by_key(key(), edit).await?;
let deleted = db.lines.delete_by_key(key()).await?;
```

Use `insert(new_line)` with all application-assigned key components. The
returned entity includes database-generated values. Named lookups reject
missing, duplicate, unknown, null and type-incompatible components before
execution. Updates accept the same rowversion changeset as scalar-key updates.
Use the same key with Active Record or tracking:

```rust
let line = Line::find_by_key(&db, key()).await?;
if let Some(mut tracked) = db.lines.find_tracked_by_key(key()).await? {
    tracked.current_mut().label = "edited".into();
    db.save_changes().await?;
}
```

A second live handle for the same identity returns a tracking error, even when
the caller reverses the key components. A tracked update or delete uses the
original key and rowversion. For a new entity, `add_tracked(line)` holds a
temporary identity until SQL Server returns the full key. Active Record's
`save` checks existence for application-assigned keys. A zero integer identity
component requests an insert and a populated identity requests an update.
Tracked relationship mutations require simple keys on both ends.

## When writes occur

| Application operation | SQL and tracking effect |
| --- | --- |
| `db.users.update(id, changes).await?` | Executes the update during this call. Inside `db.transaction(...)`, the outer commit or rollback determines whether the change persists. |
| `db.users.find_tracked(id).await?`, then change the user's name and call `db.save_changes().await?` | Loading reads and registers the user. Editing changes the in-memory snapshot. Saving writes an effective change and reuses the active transaction, or opens its own. This explicit single-key contract is stable since rc.1. |
| `db.users.query().include(User::fields().orders).all().await?` | Reads users and attaches their orders. A matching registered snapshot can be reused. Loading alone registers zero new entities and queues zero writes. In rc.2, persist an edited dependent explicitly. |

On the development branch after rc.2, explicit relationship mutations on tracked
wrappers participate in the next `save_changes()`. The simple-FK cases cover
a dependent moving to another parent, insertion of a new dependent, and removal
of an optional relationship by setting the FK to NULL. A required removal needs
an explicit delete. [Version history](../CHANGELOG.md#unreleased)

## Query Builder

The public query extensions include:

- `EntityColumnPredicateExt`
- `PredicateCompositionExt`
- `EntityColumnOrderExt`
- `PageRequest`
- `SelectProjections`

Common query methods:

- `filter(...)`
- `order_by(...)`
- `limit(...)`
- `take(...)`
- `paginate(...)`
- `inner_join::<T>(...)`
- `left_join::<T>(...)`
- `try_inner_join_navigation(relation)` and `try_left_join_navigation(relation)`
- `include(path)` for batched graphs
- `include(relation.joined())` for a joined reference or collection
- `select(...)`
- `all().await`
- `first().await`
- `count().await`
- `exists().await` / `any().await`
- `sum::<T>(...)`, `avg::<T>(...)`, `min::<T>(...)`, `max::<T>(...)`
- `select_aggregate(...)?` for a single report over the filtered rows
- `group_by(...)?.select_aggregate(...)`
- `all_as::<T>().await`
- `first_as::<T>().await`

The query builder produces AST values. SQL generation belongs to `sql-orm-sqlserver`.

`DbSetGroupedQuery<E>` exposes `filter`, `join`, `inner_join`, `left_join`, the
navigation join helpers, `select_aggregate`, `try_select_aggregate`,
`having`, aggregate `order_by`, `take/limit/paginate`, `all_as` and `first_as`.
See [aggregations](aggregations.md) for signatures and result types.

`count` preserves joins and counts joined rows. Scalar aggregates and
`exists/any` ignore projection, ordering and pagination. On main, `first` requests at most one result in SQL and preserves a page offset. A plain entity projection must supply all mapped root columns. For a partial selection, use `select_as::<D>(columns).first()` or `select(columns).first_as::<D>()`. [Version-specific read guarantees](query-builder.md#read-guarantees-by-version)

A direct relationship can request a left join with `include(relation.joined())`.
For collections, `relation.joined().max_joined_rows(n)` customizes the default
limit of 10,000. A window over joined collections selects ordered roots first,
then loads children in batches. On main, `include_filtered(path, predicate)` binds the predicate to the final edge. `where_has(path, predicate)` and `where_missing(path, predicate)` instead filter roots by the complete route. See the [error contract by builder](query-builder.md#navigation-composition-on-main). Use `filter_included(...)` to restrict the
most recently included relationship while retaining roots. Chain further
includes, filters, ordering and terminals on the same builder.
Root policies are applied to the effective query predicate, while
included-entity `tenant` and default `soft_delete` policies are applied to the
include join predicate.

Explicit collection loading is available from `DbSet<E>`:

- `load_collection(&mut entity, relation).await`
- `load_collection_tracked(&mut tracked, relation).await`

This first explicit loading cut supports `has_many` navigations where the root
entity has a single-column primary key and the navigation local column is that
primary key. The tracked variant attaches the collection without marking the
tracked entity as modified. When a related entity is already present in the
tracking registry, `load_collection_tracked(...)` attaches the registry-owned
current snapshot for that related identity instead of the freshly materialized
row. Related rows that are not already tracked remain ordinary values and are
not registered automatically.
The ordinary `load_collection(...)` path uses the same replacement rule for
related rows that are already tracked in the same context, while still leaving
newly materialized related rows untracked.

Navigation graph tracking remains intentionally narrow. Includes return
ordinary entity values and do not register included graphs automatically.
`load_collection_tracked(...)` mutates only the tracked root wrapper without
tracking untracked related entities. Relationship changes inside navigation
wrappers are persisted by `save_changes()` only for the simple-FK slice covered
by runtime SQL Server tests: dependent insert, FK move and optional removal as
`SET NULL`.
Wrappers expose explicit mutation helpers for that graph planner:
`Navigation<T>` / `LazyNavigation<T>` can record `set_related(...)`, and
`Collection<T>` / `LazyCollection<T>` can record `push_related(...)` and
`remove_related_at(...)`. Those helpers only capture wrapper-local
`RelationshipNavigationChange<T>` / `RelationshipCollectionChange<T>` values
for reconciliation; they do not execute SQL directly or register related
entities. Loading/materialization helpers such as
`set(...)`, `set_loaded(...)`, `from_option(...)` and `from_vec(...)` do not
capture relationship changes.

Many-to-many link changes follow the same rule: insert, update or delete the
explicit join entity rows directly. There is no direct collection navigation
whose mutations are translated into link-table updates.

The identity map has an initial tracking-focused cut: if `find_tracked(...)`
loads a persisted identity whose previous wrapper was dropped but whose entry
remains in the context registry, the returned wrapper reattaches to the
registry-owned snapshot instead of creating a duplicate. The first stable-cut
policy permits only one live `Tracked<T>` handle for the same persisted
identity in one context; attempting to load another live handle returns an
`OrmError` and asks the caller to detach or drop the existing handle first.
`load_collection_tracked(...)`
also consults those snapshots for already tracked related rows. `include(...)` and ordinary `load_collection(...)` now reuse those
registry-owned related snapshots when a related entity with the same simple
primary key is already tracked in the context. This is snapshot replacement,
not graph tracking: newly materialized related rows are not registered
automatically.

For editing a loaded graph, `include(...).first_tracked()` returns a tracked root. The context records which navigation paths were materialized and uses their original values during `save_changes()`. [Filtered collection example](relaciones-y-escritura-de-grafos.md#create-or-edit-with-save_changes)

Navigation includes are not projection builders. After `include(...)`, the returned builder does not expose `select(...)`,
`all_as::<T>()` or `first_as::<T>()`; use plain `DbSetQuery` with explicit
joins for DTO projections, or raw SQL for fully manual result shapes.

Projection DTOs can derive `FromRow`:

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
        SelectProjection::expr_as(sql_orm::query::Expr::from(User::email), "email_address"),
    ))
    .all_as::<UserSummary>()
    .await?;
```

The derive is intentionally limited to named-field DTOs. Tuple structs, unit structs, and field-level `#[orm(...)]` attributes other than `column = "..."` are rejected at compile time.

## Raw SQL

Raw SQL is exposed through:

- `DbContext::raw<T>(sql)`
- `DbContext::raw_exec(sql)`
- `RawQuery<T>`
- `RawCommand`
- `RawParam`
- `RawParams`
- `QueryHint`

Raw SQL uses `@P1..@Pn` parameters and materializes query rows through `FromRow`. It does not automatically apply tenant or soft-delete filters.
`RawQuery<T>::query_hint(QueryHint::Recompile)` can append SQL Server `OPTION (RECOMPILE)` for parametrized raw queries that need per-execution plan compilation.

## Entity Policies

Public policy-related contracts and derives include:

- `EntityPolicy`
- `EntityPolicyMetadata`
- `AuditFields`
- `SoftDeleteFields`
- `TenantContext`
- `AuditEntity`
- `SoftDeleteEntity`
- `TenantScopedEntity`
- `AuditProvider`
- `AuditContext`
- `AuditOperation`
- `AuditRequestValues`
- `AuditValues`
- `SoftDeleteProvider`
- `SoftDeleteContext`
- `SoftDeleteOperation`
- `SoftDeleteRequestValues`
- `SoftDeleteValues`
- `ActiveTenant`

Implemented behavior:

- `audit = Audit` declares audit-owned columns. The write path resolves their values from the context as described below.
- `#[derive(Entity)]` implements `AuditEntity`; `audit_policy()` returns the audit-owned columns for audited entities and `None` for entities without `audit`.
- The runtime `AuditProvider` contract exists in the public crate, including operation, request values, context, and precedence rules for resolving `ColumnValue`s.
- `#[derive(AuditFields)]` implements `AuditValues`, so the same audit policy struct can be passed as typed request values with `with_audit_values(Audit { ... })`.
- `SharedConnection` and derived `DbContext`s transport `AuditProvider`, `AuditRequestValues`, and typed `AuditValues`; transaction contexts inherit the same shared runtime.
- Insert/update paths consume that runtime: `DbSet::insert`, `DbSet::update`, Active Record `save`, and `save_changes()` for `Added`/`Modified` complete missing audit columns declared by `AuditEntity::audit_policy()`.
- `soft_delete = SoftDelete` changes delete behavior and read visibility for the root entity.
- `#[derive(SoftDeleteFields)]` implements `SoftDeleteValues`, so the same soft-delete policy struct can be passed as typed request values with `with_soft_delete_values(SoftDelete { ... })`.
- `SharedConnection` and derived `DbContext`s transport `SoftDeleteProvider`, `SoftDeleteRequestValues`, and typed `SoftDeleteValues`; typed values are converted into the existing request-values path.
- `tenant = CurrentTenant` adds fail-closed tenant filtering and tenant insert validation/fill for opt-in entities.

Deferred behavior:

- automatic policy filters over manually joined entities;
- global tenant conventions without a user-defined tenant type.

## Migrations

Migration-related public helpers include:

- `MigrationModelSource`
- `model_snapshot_from_source::<C>()`
- `model_snapshot_json_from_source::<C>()`

Advanced migration types are reexported through the `migrate` module for tooling.

The CLI migration surface is documented in [Migrations](migrations.md). The
migration command set includes `migration add`, `migration list`, script-first
`database update`, `database update --execute`, script-first
`database downgrade --target <MigrationId|0>`, and
`database downgrade --target <MigrationId|0> --execute`.

`database downgrade` uses local migration directories, local `up.sql`
checksums, executable `down.sql` payloads, and the existing
`[dbo].[__sql_orm_migrations]` history table. The target is explicit and
inclusive; `0` is the explicit empty-database sentinel. Rollback execution is
opt-in and uses the same generated script body that can be reviewed first.

## Operational Types

The public crate reexports Tiberius adapter configuration types such as:

- `MssqlConnectionConfig`
- `MssqlOperationalOptions`
- `MssqlTimeoutOptions`
- `MssqlRetryOptions`
- `MssqlTracingOptions`
- `MssqlSlowQueryOptions`
- `MssqlHealthCheckOptions`
- `MssqlHealthCheckQuery`
- `MssqlParameterLogMode`
- `MssqlPoolOptions`
- `MssqlPoolBackend`
- `MssqlPool`, `MssqlPoolBuilder`, and `MssqlPooledConnection` when `pool-bb8` is enabled

## Advanced Reexports

The root crate also reexports selected internal crates:

- `sql_orm::core`
- `sql_orm::query`
- `sql_orm::sqlserver`
- `sql_orm::tiberius`
- `sql_orm::migrate`
- `sql_orm::macros`

These are useful for tests, tooling, snapshots, and advanced diagnostics. Normal application code should prefer the prelude.

## Current Exclusions

- SQL Server is the only backend.
- Navigation properties currently expose metadata, explicit join inference, single-navigation eager loading for `belongs_to` / `has_one`, join-based `has_many` eager loading, and explicit `has_many` collection loading.
- Lazy wrappers are implemented as opt-in state containers, but they never query by themselves. There is no automatic single-navigation lazy loader yet.
- Scalar and grouped reports support aggregate arithmetic, aggregate comparisons in `having`,
  and `COUNT(DISTINCT expression)`.
- Query construction still has type, null, pagination, projection and alias
  validation gaps documented in [the query guide](query-builder.md).
- Composite-key entities support scalar persistence. Relationship mutations require simple PK/FK pairs.
- `database downgrade` does not infer reverse SQL from snapshots and does not
  read `migration.rs`; migrations without executable `down.sql` are treated as
  non-reversible.
- `migration.rs` is not generated.

On main the CLI also supports `catalog describe` and `catalog check` for external tables and views used by checked SQL. [Catalog commands](raw-sql.md#external-view-and-table-catalogs)
