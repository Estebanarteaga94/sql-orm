# Entity Policies

Declare a policy on each table that participates. A tenant policy scopes rows to the active tenant. A soft-delete policy controls which rows ordinary reads see and how the ORM removes a row. An audit policy declares columns that can receive values when the application inserts or updates a model.

## Configure policies when creating a context

Declare policy columns once on each participating entity or external map. Supply the active tenant and actors when you create the context for a request. For example, with the `Db`, `Tenant`, `Audit` and `SoftDelete` types from the [employee policy fixture](../crates/sql-orm/tests/external_policies.rs), this factory configures every set before the first query:

```rust
use sql_orm::prelude::*;
use std::sync::Arc;

struct RequestActor(String);

impl AuditProvider for RequestActor {
    fn values(&self, ctx: AuditContext<'_>) -> Result<Vec<ColumnValue>, OrmError> {
        let column = match ctx.operation {
            AuditOperation::Insert => "created_by",
            AuditOperation::Update => "updated_by",
        };
        Ok(vec![ColumnValue::new(column, SqlValue::String(self.0.clone()))])
    }
}

async fn open_for_request(url: &str, tenant_id: i64, actor: &str) -> Result<Db, OrmError> {
    let db = Db::connect(url).await?
        .with_tenant(Tenant { tenant_id })
        .with_audit_provider(Arc::new(RequestActor(actor.to_owned())))
        .with_soft_delete_values(SoftDelete {
            deleted_by: Some(actor.to_owned()),
        });
    Ok(db)
}
```

For these policy definitions, inserting an employee supplies the tenant and creator, updating supplies the editor, and a logical delete records the deletion actor. The provider chooses the column by operation because this mapping marks the creator as insert-only and the editor as update-only. Supplying an audit value for a disallowed operation can produce a validation error. The context's model snapshot contains the column definitions. The request's tenant ID and actor values are runtime inputs.

| What you have at construction time | API on a derived context |
| --- | --- |
| Tenant identity | `with_tenant(tenant)` scopes participating sets. `clear_tenant()` returns a context without an active tenant. Scoped operations require one. |
| Typed values for this request | `with_audit_values(audit)` and `with_soft_delete_values(deletion)` use the column mappings declared on the policy types. |
| A subset of physical column values | Use `with_audit_request_values(AuditRequestValues)` or `with_soft_delete_request_values(SoftDeleteRequestValues)`. A later call replaces that request's value set for the corresponding policy. |
| Values resolved at write time | Install an `Arc<dyn AuditProvider>` with `with_audit_provider` or an `Arc<dyn SoftDeleteProvider>` with `with_soft_delete_provider`. Use `clear_audit_request_values()` or `clear_soft_delete_request_values()` to clear the request override while retaining the provider. |

Each helper returns a configured context. Use that returned value for reads and writes. Contexts derived from an existing instance share its connection and tracking registry. For independent requests, create a fresh context per request, for example with `Db::from_pool(pool.clone())` when pooling is enabled, then apply the policy chain. If your factory already holds a `SharedConnection`, you can configure the same policies there and pass it to `Db::from_shared_connection(shared)`. [Connection setup](transactions.md#pool-support) · [Generated context methods](../crates/sql-orm-macros/src/lib.rs) · [Policy types and per-operation column flags](../crates/sql-orm/tests/ui/support/employee_policy_map.rs)

## Configure a request and verify an audited write

On main, a derived entity can declare `#[orm(tenant = Tenant, audit = Audit, soft_delete = SoftDelete)]`. For an external model, register the same three policy types inside its writable map. The domain employee in this example contains only its ID, name and active flag.

```rust
b.has_tenant::<Tenant>()
    .has_soft_delete::<SoftDelete>()
    .has_audit::<Audit>();
```

In this map, `tenant_id` is an integer. The audit type declares `created_by` for inserts and `updated_by` for updates. Its soft-delete type declares a nullable `deleted_by` string. An active row has SQL NULL in that column. The two mapping styles produce the same snapshot. [Complete policy types and map](../crates/sql-orm/tests/ui/support/employee_policy_map.rs) · [Derived equivalent and snapshot test](../crates/sql-orm/tests/external_policies.rs)

Supply the tenant and actors on the context used by the operation. The following excerpt uses the values asserted by the SQL Server integration test.

```rust
let db = db.with_tenant(Tenant { tenant_id: 7 })
    .with_audit_request_values(AuditRequestValues::new(vec![
        ColumnValue::new("created_by", SqlValue::String("creator".into())),
    ]));
let mut employee = db.employees.insert(&input).await?;

let db = db.with_audit_request_values(AuditRequestValues::new(vec![
    ColumnValue::new("updated_by", SqlValue::String("editor".into())),
])).with_soft_delete_values(SoftDelete {
    deleted_by: Some("archivist".into()),
});
employee.active = false;
let updated = db.employees.update(&employee).await?.expect("employee exists");
assert!(!updated.active);
assert!(db.employees.delete(updated.id).await?);
```

| Operation | Values and predicates | Observed result |
| --- | --- | --- |
| Insert | The ORM supplies the active tenant and uses the insert audit values. | The database assigns the employee ID and stores tenant 7 and creator `creator`. Without an active tenant, the scoped insert fails. |
| Update | The ORM scopes the key lookup to tenant 7. The request supplies `editor` for the update. | The employee becomes inactive. An attempt to update the tenant 8 employee from this context returns `None`. |
| Delete | The ORM scopes the delete to the tenant and uses the soft-delete values. This logical deletion uses the delete policy even though it emits SQL UPDATE. | The row remains in SQL Server. Its creator, editor and deletion actor are `creator`, `editor` and `archivist`, respectively. |
| Read after deletion | Ordinary queries apply default visibility. `only_deleted()` and `with_deleted()` change deletion visibility while retaining the tenant predicate. | Tenant 7's default count is zero and its deleted query returns the employee. Tenant 8 sees only its own employee, even with `with_deleted()`. |

The same ownership rules apply to tracked writes. The tracked context supplies policy values when `save_changes()` executes the pending operation. Marking a tracked entity for deletion uses the delete policy. For audit columns, values already supplied by the write take precedence over request values, which take precedence over provider values. When issuing raw commands, include the tenant and visibility predicates, and assign and bind any required audit or deletion values yourself. [Audited write assertions](../crates/sql-orm/tests/external_policies.rs) · [Tracked delete tests](../crates/sql-orm/tests/stage16_soft_delete_runtime.rs) · [Raw SQL](raw-sql.md#tenant-and-soft-delete)

## Goal

An `Entity Policy` is a reusable code-first model component that an entity can declare to add cross-cutting columns and, when explicitly designed, related runtime behavior.

The feature avoids repeating the same structural fields in many entities, for example audit columns, soft-delete columns, or tenant columns. A policy does not replace the entity model; it extends it declaratively.

```rust
use sql_orm::prelude::*;

#[derive(AuditFields)]
struct Audit {
    #[orm(unsafe_default_sql = "SYSUTCDATETIME()")]
    #[orm(sql_type = "datetime2")]
    created_at: String,

    #[orm(nullable)]
    #[orm(sql_type = "datetime2")]
    updated_at: Option<String>,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "todos", schema = "todo", audit = Audit)]
struct Todo {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,

    #[orm(length = 200)]
    title: String,
}
```

## Core Rule

Columns contributed by a policy must become normal `ColumnMetadata` entries inside `EntityMetadata.columns`.

This prevents a second schema pipeline. The rest of the system continues to use the same pieces:

- `ModelSnapshot::from_entities(...)` reads columns from `EntityMetadata`.
- The diff engine compares `ColumnSnapshot` values without caring whether a column came from an entity field or from a policy.
- `sql-orm-sqlserver` compiles DDL from normal snapshots and operations.
- `DbContext` and the migration CLI consume normal entity metadata.

Policy-specific metadata can exist for validation and ergonomics, but it must not become a parallel path for snapshots, diffs, or DDL.

## Metadata Contract

The neutral contract lives in `sql-orm-core` and does not know Tiberius, executable SQL, or migrations:

```rust
pub struct EntityPolicyMetadata {
    pub name: &'static str,
    pub columns: &'static [ColumnMetadata],
}

pub trait EntityPolicy: Sized + Send + Sync + 'static {
    const POLICY_NAME: &'static str;
    const COLUMN_NAMES: &'static [&'static str] = &[];

    fn columns() -> &'static [ColumnMetadata];

    fn metadata() -> EntityPolicyMetadata {
        EntityPolicyMetadata::new(Self::POLICY_NAME, Self::columns())
    }
}
```

The contract exposes a stable name, a static column-name slice for compile-time validation, and a static `ColumnMetadata` slice. Expansion into an entity remains the responsibility of `sql-orm-macros`.

`EntityMetadata` does not currently keep a separate list of policies. The data that must flow through snapshots, diffs, and DDL is the resulting column.

## Current Policy Matrix

| Policy | Status | Scope |
| --- | --- | --- |
| `audit = Audit` | Implemented | Metadata/schema columns, typed `AuditValues`, and insert/update auto-fill through typed request values or `AuditProvider`. |
| `soft_delete = SoftDelete` | Implemented | Runtime logical delete, default read visibility, and schema columns through the normal column pipeline. |
| `tenant = CurrentTenant` | Implemented | Opt-in tenant scope, active tenant runtime state, fail-closed filters on the root entity, and insert fill/validation. |
| `AuditProvider` | Implemented | Public runtime contract, audit-owned entity metadata, context transport, typed value helper, and insert/update auto-fill on the main persistence paths exist. |
| `timestamps` | Deferred | Not implemented as a separate policy. |

## Audit Fields

`#[derive(AuditFields)]` implements `EntityPolicy` for a user-defined struct. Its fields become reusable audit columns.

Audit fields do not have to use the predefined semantic markers. The markers
`created_at`, `created_by`, `updated_at`, and `updated_by` are optional metadata
for common audit roles, not column-name inference rules. Applications can add
custom audit columns by declaring normal fields and, when needed, mapping them
to physical names with `#[orm(column = "...")]`.

Supported field attributes include:

- `column`
- `created_at`
- `created_by`
- `updated_at`
- `updated_by`
- `length`
- `nullable`
- `unsafe_default_sql`
- `sql_type`
- `unsafe_sql_type`
- `precision`
- `scale`
- `renamed_from`
- `insertable`
- `updatable`

Unsupported audit-field attributes include:

- `primary_key`
- `identity`
- `unsafe_computed_sql`
- `rowversion`
- `index`
- `unique`
- `foreign_key`
- `on_delete`

The derive validates:

- only structs with named fields are accepted;
- field types must implement `SqlTypeMapping`;
- column names must not be empty;
- duplicate columns are rejected;
- unsupported attributes produce compile-time errors.

Example with application-specific audit columns:

```rust
#[derive(AuditFields)]
struct Audit {
    #[orm(column = "audit_created_stamp")]
    #[orm(updatable = false)]
    created_stamp: DateTime<Utc>,

    #[orm(column = "audit_created_actor")]
    #[orm(updatable = false)]
    created_actor: String,

    #[orm(column = "audit_modified_stamp")]
    #[orm(nullable)]
    modified_stamp: Option<DateTime<Utc>>,

    #[orm(column = "audit_modified_actor")]
    #[orm(nullable)]
    modified_actor: Option<String>,

    #[orm(column = "audit_source")]
    #[orm(length = 80)]
    source: String,
}
```

`insertable` and `updatable` decide whether a runtime value is valid for
`AuditOperation::Insert` or `AuditOperation::Update`. The ORM does not decide
that from field names such as `created_*` or `modified_*`.

## `#[orm(audit = Audit)]`

The entity attribute references a Rust type visible from the derive site:

```rust
#[derive(Entity)]
#[orm(table = "orders", schema = "sales", audit = Audit)]
struct Order {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
}
```

The macro:

- requires `Audit` to implement `EntityPolicy`;
- rejects duplicate `audit` declarations;
- expands audit columns after the entity's own fields in stable order;
- rejects collisions between entity fields and audit columns;
- exposes the final columns through `EntityMetadata.columns`.

Audit columns are metadata/schema columns in the current release. They do not become visible Rust fields and do not generate symbols such as `Todo::created_at`. `FromRow` for the entity materializes only real Rust fields.

`#[derive(Entity)]` also implements `AuditEntity` for every entity. For entities declaring `#[orm(audit = Audit)]`, `audit_policy()` returns `Some(EntityPolicyMetadata)` with only the audit-owned columns. Entities without `audit` return `None`. This hook is runtime metadata over the already-expanded audit columns; it does not add a second snapshot, diff, DDL, row-mapping, or `EntityMetadata.columns` pipeline.

## Soft Delete

`soft_delete` is not a metadata-only feature. It changes runtime semantics for delete and read visibility.

Public shape:

```rust
#[derive(SoftDeleteFields)]
struct SoftDelete {
    #[orm(sql_type = "datetime2")]
    deleted_at: Option<String>,

    #[orm(nullable)]
    #[orm(length = 120)]
    deleted_by: Option<String>,
}

#[derive(Entity)]
#[orm(table = "todos", schema = "todo", soft_delete = SoftDelete)]
struct Todo {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,

    title: String,
}
```

Implemented behavior:

- `#[derive(SoftDeleteFields)]` implements an `EntityPolicy` named `soft_delete`.
- By default, soft-delete columns are `insertable = false` and `updatable = true`.
- `#[derive(Entity)]` accepts `#[orm(soft_delete = SoftDelete)]`.
- Soft-delete columns enter metadata and snapshots as normal columns.
- `DbSet::delete(...)`, Active Record `delete`, and deleted tracked entities use `UpdateQuery` instead of physical `DELETE`.
- Normal entities still use physical `DELETE`.
- `rowversion` and `OrmError::ConcurrencyConflict` remain respected.
- Public reads default to active-only visibility for the root entity.
- `with_deleted()` includes deleted rows.
- `only_deleted()` returns only logically deleted rows.

Visibility convention:

- the first soft-delete policy column controls visibility;
- nullable columns use `IS NULL` / `IS NOT NULL`;
- `BIT` columns use `false` / `true`.

The ORM filters soft-deleted roots and included destinations. Manual joins require explicit visibility predicates for their destinations. [Read policies by query path](#read-policies-by-query-path)

## Ergonomic Soft Delete Values

The low-level `SoftDeleteProvider` / `SoftDeleteRequestValues` contract remains the foundation for runtime delete values. It is flexible, but it forces users to build `ColumnValue`s manually. The ergonomic layer should be typed and should reuse the same `#[derive(SoftDeleteFields)]` struct that already defines the policy columns.

Implemented shape:

```rust
use chrono::{DateTime, Utc};
use sql_orm::prelude::*;

#[derive(SoftDeleteFields)]
struct SoftDelete {
    #[orm(deleted_at)]
    deleted_at: DateTime<Utc>,

    #[orm(deleted_by)]
    #[orm(nullable)]
    deleted_by: Option<String>,
}

let db = db.with_soft_delete_values(SoftDelete {
    deleted_at: Utc::now(),
    deleted_by: Some(current_user_id),
});
```

This avoids a separate predefined `SoftDeleteValues` struct. The user's policy struct is the runtime value shape. If an application only wants one column, it declares only one column:

```rust
#[derive(SoftDeleteFields)]
struct SoftDelete {
    #[orm(is_deleted)]
    #[orm(column = "deleted")]
    deleted: bool,
}

let db = db.with_soft_delete_values(SoftDelete { deleted: true });
```

The semantic markers are explicit metadata, not name inference:

- `#[orm(deleted_at)]` marks the timestamp column used when a row is logically deleted.
- `#[orm(deleted_by)]` marks the actor column.
- `#[orm(is_deleted)]` marks a boolean flag column.
- `#[orm(column = "...")]` keeps working when the physical column name differs from the Rust field.

The derive generates a runtime conversion trait:

```rust
pub trait SoftDeleteValues {
    fn soft_delete_values(self) -> Vec<ColumnValue>;
}
```

`DbContext` / `SharedConnection` can then expose a typed helper:

```rust
fn with_soft_delete_values<V: SoftDeleteValues>(&self, values: V) -> Self;
```

Internally this helper converts the typed struct into the existing low-level `SoftDeleteRequestValues` path. It does not replace `SoftDeleteProvider`, and it does not move delete semantics into `core`, `query`, `sqlserver`, or `tiberius`.

Design rules:

- The user selects columns by declaring fields in the `SoftDeleteFields` struct.
- The user selects semantic roles through explicit attributes, not by column-name guessing.
- No role is mandatory: `deleted_at`, `deleted_by`, and `is_deleted` are all optional.
- Runtime values are supplied only for the fields present in the value struct.
- The low-level `SoftDeleteProvider` and `SoftDeleteRequestValues` remain available as escape hatches.
- Existing precedence and duplicate validation rules must remain deterministic.

## Tenant

Tenant is a security feature, not just a schema convenience. It is opt-in per entity and fail-closed.

Public shape:

```rust
#[derive(TenantContext)]
struct CurrentTenant {
    #[orm(column = "tenant_id")]
    id: i64,
}

#[derive(Entity)]
#[orm(table = "orders", schema = "sales", tenant = CurrentTenant)]
struct Order {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,

    amount: i64,
}
```

Implemented behavior:

- `#[derive(TenantContext)]` accepts a struct with exactly one non-optional tenant field.
- The tenant context implements `EntityPolicy` with `POLICY_NAME = "tenant"`.
- `#[derive(Entity)]` accepts `#[orm(tenant = CurrentTenant)]`.
- Tenant columns enter metadata as normal columns.
- Entities without `tenant` are cross-tenant even when the context has an active tenant.
- `SharedConnection` transports `ActiveTenant { column_name, value }`.
- Derived contexts expose `with_tenant(...)` and `clear_tenant()`.
- Reads on tenant-scoped root entities add mandatory tenant predicates.
- Writes add mandatory tenant predicates.
- Inserts auto-fill the tenant column when missing, accept matching explicit values, and reject mismatched values.
- Internal existence checks for concurrency preserve tenant filtering.

## Read policies by query path

Assume `Order` belongs to `Customer` through `customer_id`. Both entities
declare tenant and soft-delete policies, with mapped columns `tenant_id` and
nullable `deleted_at`. The context has tenant 7 and uses default visibility.
The typed navigation and relationship calls below use main. For the named include methods in rc.2, see the [loader migration table](query-builder.md#migrating-relation-names).

| Read path | Predicates supplied by the ORM | What the caller supplies |
| --- | --- | --- |
| Root, `db.orders.query()` | `orders.tenant_id = @Pn AND orders.deleted_at IS NULL` in `WHERE`. A missing required tenant fails before execution. | Business filters on the order. |
| Navigation, `.include(Order::fields().customer.joined())` | The root filters above, plus the FK match, customer tenant and customer visibility in the `LEFT JOIN … ON`. Collection includes apply the same destination rules. | The navigation to load. A visible order with a missing, deleted or other-tenant customer still appears with an empty navigation. |
| Batched `include(Order::Customer)` | Target policies are applied in the child read for the selected root keys. | The path to populate. An absent visible target leaves the reference empty. |
| `where_has` and `where_missing` | Destination visibility is applied inside the correlated existence check. | The relationship path and business predicate. A hidden destination cannot satisfy the match. |
| `left_join_relation` and `inner_join_relation` | Target policies are applied in ON. A left join retains an unmatched root. | A typed link or navigation and, when needed, an alias for projected columns. The older `try_*_join_navigation` methods require caller-supplied target filters. |
| Manual `left_join::<Customer>(on)` | The root filters above. | The full `on` predicate: FK match, `customers.tenant_id = @Pn` and `customers.deleted_at IS NULL`. A join adds a row source; use a projection for related fields. |
| `db.raw::<OrderCard>(sql)` | The raw query preserves the supplied SQL. | Write and bind both sides' predicates, including the root filters in `WHERE`. Binding the same tenant at both references can use one repeated placeholder. |

For an include, the caller writes
`db.orders.query().include(Order::fields().customer.joined()).all().await?`.
For a manual join, build the corresponding match condition. Here
`tenant_id` is the tenant value from the request context. The explicit column
references use the policy column names mapped in this example.

```rust
use sql_orm::prelude::*;
use sql_orm::query::{Expr, Predicate};

let customer_tenant = EntityColumn::<Customer>::new("tenant_id", "tenant_id");
let customer_deleted = EntityColumn::<Customer>::new("deleted_at", "deleted_at");
let on = Predicate::eq(Expr::from(Order::customer_id), Expr::from(Customer::id))
    .and(customer_tenant.eq(tenant_id))
    .and(customer_deleted.is_null());

let query = db.orders.query().left_join::<Customer>(on);
```

For a raw DTO query, bind the active tenant value to `@P1` and map
`customer_id` to an `Option<i64>`. Both sets of predicates appear explicitly.

```sql
SELECT o.id, c.id AS customer_id
FROM sales.orders AS o
LEFT JOIN sales.customers AS c
  ON c.id = o.customer_id AND c.tenant_id = @P1 AND c.deleted_at IS NULL
WHERE o.tenant_id = @P1 AND o.deleted_at IS NULL
```

In the external mapping fixture, employee 12 references department 3, which is soft-deleted. A joined include returns employee 12 with `department == None`. In the FK report fixture, tenant 7 sees employees 10, 11, 12 and 13 with a left relationship join, but only employee 10 has a visible home department. Derived and external maps return the same report. [Joined include assertions](../crates/sql-orm/tests/external_relationships.rs) · [FK report assertions](../crates/sql-orm/tests/foreign_key_queries.rs)

If order 40 belongs to tenant 7 and points to a customer from tenant 8, the
join above returns order 40 with a null customer ID. Moving the customer tenant
condition to `WHERE` would discard that order. With a collection include,
zero visible children yields an empty collection.

The include snapshots show the actual placement of each destination policy.
The manual-join regression checks the root tenant predicate, the navigation
fixture checks preservation of a root without a match, and the raw compiler
tests check SQL preservation and repeated placeholders.
[Include tenant snapshot](../crates/sql-orm/src/snapshots/sql_orm__dbset_query__tests__compiled_include_one_with_included_tenant_parameter_order.snap) · [Include soft-delete snapshot](../crates/sql-orm/src/snapshots/sql_orm__dbset_query__tests__compiled_include_one_with_soft_delete_and_parameters.snap) · [Manual join test](../crates/sql-orm/src/dbset_query.rs) · [Navigation fixture](../crates/sql-orm/tests/stage20_navigation_runtime.rs) · [Raw SQL tests](../crates/sql-orm/src/raw_sql.rs)

## Runtime Audit Provider Design

Runtime audit auto-fill is implemented for audited inserts and semantic
updates through the main persistence paths. Soft-delete deletes compile as
`UPDATE` internally, but they remain delete semantics and do not consume the
audit update path in this cut.

## Ergonomic Audit Values

The low-level audit contract remains `AuditProvider` / `AuditRequestValues` over `ColumnValue`s. That is the escape hatch for advanced cases, but the ergonomic layer should be typed and should reuse the same `#[derive(AuditFields)]` struct that declares audit columns.

Implemented shape:

```rust
use chrono::{DateTime, Utc};
use sql_orm::prelude::*;

#[derive(AuditFields)]
struct Audit {
    #[orm(created_at)]
    created_at: DateTime<Utc>,

    #[orm(created_by)]
    created_by: String,

    #[orm(updated_at)]
    updated_at: DateTime<Utc>,

    #[orm(updated_by)]
    updated_by: String,
}

let db = db.with_audit_values(Audit {
    created_at: Utc::now(),
    created_by: current_user_id.clone(),
    updated_at: Utc::now(),
    updated_by: current_user_id,
});
```

This avoids a separate predefined value struct. The user's audit policy struct is also the runtime value shape. `#[derive(AuditFields)]` generates `AuditValues` for the struct:

```rust
pub trait AuditValues {
    fn audit_values(self) -> Vec<ColumnValue>;
}
```

`DbContext` / `SharedConnection` expose a typed helper:

```rust
fn with_audit_values<V: AuditValues>(&self, values: V) -> Self;
```

Internally this helper converts the typed struct into the existing `AuditRequestValues` path. It does not replace `AuditProvider`, and it does not move request context into `core`, `query`, `sqlserver`, or `tiberius`.

`with_audit_values(...)` always converts the whole `AuditFields` value into
column values. It does not inspect the current operation and omit fields for
you. If the struct contains creation-only columns marked `updatable = false`,
passing the same full struct to an update path can fail validation because those
columns are not updatable. For operation-specific audit values, prefer
`AuditProvider` or low-level `AuditRequestValues`, where the caller can return
only the columns that apply to the current operation.

The semantic markers are explicit metadata, not name inference:

- `#[orm(created_at)]` marks the creation timestamp value.
- `#[orm(created_by)]` marks the creation actor value.
- `#[orm(updated_at)]` marks the update timestamp value.
- `#[orm(updated_by)]` marks the update actor value.
- `#[orm(column = "...")]` keeps working when the physical column name differs from the Rust field.

Rules:

- The user selects columns by declaring fields in the `AuditFields` struct.
- The user supplies concrete values by passing an instance of that same struct to `with_audit_values(...)`.
- No audit role is mandatory; a policy may contain only the fields required by the application.
- Insert and update still filter by `AuditOperation` plus `insertable`/`updatable` metadata.
- `with_audit_values(...)` is best suited when all provided fields are valid for the write path being executed.
- Explicit mutation values keep highest precedence; typed audit values map to request values and therefore precede provider values.
- The low-level `AuditProvider` and `AuditRequestValues` remain available.

For example, this is valid for an insert when the creation columns are
insertable:

```rust
let db = db.with_audit_values(Audit {
    created_stamp: Utc::now(),
    created_actor: current_user_id.clone(),
    modified_stamp: None,
    modified_actor: None,
    source: "api".to_string(),
});
```

For updates with separate modified columns, use an operation-aware provider:

```rust
struct AppAuditProvider {
    user_id: String,
}

impl AuditProvider for AppAuditProvider {
    fn values(&self, context: AuditContext<'_>) -> Result<Vec<ColumnValue>, OrmError> {
        match context.operation {
            AuditOperation::Insert => Ok(vec![
                ColumnValue::new("audit_created_actor", SqlValue::String(self.user_id.clone())),
                ColumnValue::new("audit_source", SqlValue::String("api".to_string())),
            ]),
            AuditOperation::Update => Ok(vec![
                ColumnValue::new("audit_modified_actor", SqlValue::String(self.user_id.clone())),
            ]),
        }
    }
}
```

The implemented runtime contracts include:

- `AuditOperation::{Insert, Update}`;
- `AuditRequestValues`, an explicit per-request list of `ColumnValue`s;
- `AuditContext`, carrying entity metadata, operation, and optional request values;
- `AuditProvider`, a `Send + Sync` trait that returns provider values for a context;
- `resolve_audit_values(...)`, the internal/public-crate resolver used to codify precedence;
- `AuditEntity`, generated by `#[derive(Entity)]`, exposing audit-owned columns for audited entities.
- `SharedConnection::with_audit_provider(...)`, `with_audit_request_values(...)`, and `clear_audit_request_values()`;
- equivalent helpers generated by `#[derive(DbContext)]`.

The precedence rule is deterministic and non-overwriting:

1. values already produced by the mutation path win first;
2. `AuditRequestValues` fill columns that are still missing;
3. `AuditProvider` values fill columns that are still missing after request values.

Duplicates inside a single source are rejected. A lower-precedence source cannot overwrite a higher-precedence value; its value for an already-present column is ignored by the resolver. Write integration applies this rule only to columns declared by `AuditEntity::audit_policy()`; non-audit values returned by request/provider sources are ignored.

The implemented direction for writes is:

- `audit = Audit` remains the compile-time source of columns;
- `AuditProvider` supplies runtime values such as `now`, user id, or request values;
- mutation happens in the public `sql-orm` crate over normalized `Vec<ColumnValue>`;
- `core`, `query`, `sqlserver`, and `tiberius` do not learn request context;
- values are not inferred globally from column names.
- `DbSet::insert`, Active Record insert, and `save_changes()` for `Added` converge through the same normalized insert path.
- runtime values for `AuditOperation::Insert` must target insertable audit columns.
- `DbSet::update`, Active Record save over existing entities, and `save_changes()` for `Modified` converge through the same normalized update path.
- runtime values for `AuditOperation::Update` must target updatable audit columns.

Update integration preserves:

- explicit opt-in through `#[orm(audit = Audit)]`;
- no silent overwrite of user-provided values without a clear rule;
- deterministic handling inside transactions;
- compatibility with `Changeset`, Active Record, `save_changes()`, tenant filters, rowversion predicates, and soft-delete delete semantics.

Transaction contexts are created from the same `SharedConnection`, so configured audit provider and request values are inherited by the transaction context. Insert and update writes already consume that inherited runtime state.

Runtime audit must not auto-fill by matching names such as `created_at` or `updated_by`. Write integration must use `AuditEntity::audit_policy()` to know which flattened `EntityMetadata.columns` entries are audit-owned.

## Interactions

Policies can coexist, but collisions are rejected:

- entity field vs. audit column;
- entity field vs. soft-delete column;
- entity field vs. tenant column;
- audit vs. soft-delete;
- audit vs. tenant;
- soft-delete vs. tenant.

Runtime behavior is layered:

- audit contributes schema and insert/update runtime values when configured;
- soft delete decides whether delete compiles as `DELETE` or `UPDATE`;
- tenant decides the mandatory security boundary;
- rowversion still controls optimistic concurrency.

## Validation

Coverage includes:

- public `trybuild` fixtures for valid policy usage;
- compile-fail fixtures for invalid audit, soft-delete, and tenant shapes;
- metadata tests for column order, defaults, nullability, insertable/updatable flags, and collisions;
- migration tests proving policy columns enter snapshots, diffs, and DDL as normal columns;
- runtime tests for soft-delete behavior and audit write normalization, including insert/update compiled SQL coverage for `AuditProvider` and `AuditRequestValues`;
- public `trybuild` coverage for `AuditValues`, `with_audit_values(...)`, the low-level `AuditProvider`, `AuditRequestValues`, `AuditContext`, derived `DbContext` helpers, and `SharedConnection` helper surface;
- runtime and compiled-SQL tests for tenant filters and insert validation.

## Deferred Work

- `timestamps` as a separate policy or alias.
- Visible Rust fields for generated audit columns.
- Generated entity column symbols for policy-only columns.
- Automatic policy filters over all manually joined entities.
- Predefined global tenant conventions without a user-defined tenant context.
