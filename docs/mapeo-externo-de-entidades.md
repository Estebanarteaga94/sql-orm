<a id="mapeo-de-entidades-desde-infraestructura"></a>

# Map domain entities in infrastructure

On main, infrastructure can register an external mapping as `MappedDbSet<EmployeeMap>`. Its `.first()` and `.all()` terminals return domain employees.

To adopt this one entity at a time, follow the [mixed-context example](../examples/external-mapping/README.md). It maps departments and employees externally and keeps derived offices in the same context.

For a first map, start with the [configuration walkthrough](configuracion.md).

<a id="mapeo-manual-disponible"></a>

## Implement a map manually

`EntityMapping` associates an infrastructure type with the model it produces. Its `metadata()` returns static mapping metadata and `from_row(&row)` constructs the domain model. Here the `employee_id` column supplies a private key through a public domain constructor.

```rust
fn from_row<R: Row>(row: &R) -> Result<Employee, OrmError> {
    Employee::new(row.get_required_typed("employee_id")?)
        .ok_or_else(|| OrmError::mapping("employee id must be positive"))
}
```

The domain constructor decides which keys are valid. The map distinguishes conversion failures from rejected keys. For an existing `Entity + FromRow` model, `DerivedMapping<EmployeeRecord>` delegates to its metadata and materializer. The test exercises both mappings on the same row. [Manual map and adapter](../crates/sql-orm/tests/entity_mapping.rs) · [Domain model](../tests/fixtures/domain/src/lib.rs)

<a id="configuración-fluida-disponible"></a>

## Configure typed properties

Infrastructure can implement a local extension trait with associated constants on a domain model. With the trait in scope, `Employee::name` selects a column and `employee.name` reads an instance value. Use the selector both to configure the property and to build parameterized predicates.

```rust,ignore
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder.has_key(Employee::id).is_identity();
        builder.property(Employee::name).has_max_length(180);
        builder.property(Employee::active).has_default(true);
    }
}

let filter = Employee::name.eq("Ada");
```

A manually declared constant needs a field type. Use a domain alias such as `EmployeeId` if appropriate and retain `Option` for nullable fields. Rust checks type and visibility. The selector retains the physical column name.

```rust,ignore
const name: MappedField<EmployeeMap, Option<String>> =
    MappedField::mapped(&EntityColumn::new("name", "display_name"), |e| &e.name);
```

`EntityBuilder` records the schema, table and columns. The Rust type determines nullability, SQL type and available options. For example, `has_max_length` accepts text and binary values, and `is_identity` accepts `i32` and `i64`. Defaults are stored as `SqlValue`. The attribute below can generate the mapping implementation. [Compiled configuration](../crates/sql-orm/tests/ui/support/employee_config.rs) · [Metadata and predicates](../crates/sql-orm/tests/external_configuration.rs)

<a id="punto-de-partida"></a>

## How external mapping fits the ORM

An application can isolate its domain by converting a derived `EmployeeRow` to `Employee` in a repository. External mapping registers the domain type directly. Both strategies share the query builder, SQL Server compiler and executor.

| Component | Responsibility |
| --- | --- |
| [Core contracts](../crates/sql-orm-core/src/lib.rs) | `EntityMetadata`, `Row`, `Field<E, T>` and `Relation<E, J, C>` describe sources and selectors. The map supplies metadata for a domain type without ORM traits. |
| [Context](../crates/sql-orm/src/context.rs) and [derive](../crates/sql-orm-macros/src/lib.rs) | Register `DbSet<E>` and `MappedDbSet<M>` in one context. Both contribute metadata and share its connection and transaction. |
| [Query builder and materialization](../crates/sql-orm/src/dbset_query.rs) | Derived `all()` returns `Vec<E>`. An external map identifies the SQL source and returns `Vec<M::Model>`. |
| [Migrations](../crates/sql-orm-migrate/src/snapshot.rs) and [tracking](../crates/sql-orm/src/tracking.rs) | Snapshots consume metadata. Tracking takes account of the map type, table and persisted key. |

<a id="mapeo-generado-disponible"></a>

## Generate the mapping

Apply `#[entity_mapping(Employee)]` to the infrastructure implementation. After rc.3, `has_key` and `property` infer the Rust type from a public field or the return type of an owned-value getter. This works across crates for built-in scalar mappings, aliases of those types, and their nullable `Option<T>` forms. On rc.3, supply the type explicitly, for example `has_key::<EmployeeId>(Employee::id)`. The explicit form also supports types with custom `SqlTypeMapping` implementations. Here the selector and the materializer both use `display_name`.

```rust,ignore
use domain::Employee;
use sql_orm::prelude::*;

pub struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder.has_key(Employee::id).column_name("employee_id").is_identity();
        builder.property(Employee::name).column_name("display_name").has_max_length(180);
        builder.property(Employee::active).has_default(true);
    }
}
```

Import `EmployeeFields` to write `Employee::id.eq(7_i64)`. For two maps of the same model, disambiguate with `<Employee as EmployeeFields>::id` or `<Employee as DirectoryFields>::id`. The macro drops the map type's `Map` suffix and appends `Fields` to name the trait. [Employee selectors](../crates/sql-orm/tests/ui/support/employee_config.rs) · [Inferred and explicit maps](../crates/sql-orm/tests/external_configuration.rs)

By default the materializer initializes public struct fields. For domain invariants, specify `#[entity_mapping(Employee, factory = restore)]` and a getter such as `b.has_key(Employee::id).getter(Employee::id)`. Here the getter is `fn(&Employee) -> i64`. The factory receives values in registration order and returns `Result<Employee, OrmError>`. It can translate domain errors into materialization errors. [Private-field and factory tests](../crates/sql-orm/tests/external_configuration.rs)

Register each field and physical column once using direct builder calls. Property options include `column_name`, `getter`, `is_identity`, `has_max_length`, `has_default` and `is_rowversion`. Supported default literals include booleans, integers and strings. Metadata is evaluated once per map.

## Map a single-column value object

In the development version after rc.3, a domain model can declare `pub email: Email`. Its constructor `Email::new(String) -> Result<Email, InvalidEmail>` validates incoming text, and `Email::value(&self) -> String` returns the text to persist. Infrastructure registers both functions on the property.

```rust
#[entity_mapping(Customer, writable)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("customers");
        b.has_key(Customer::id);
        b.property(Customer::email)
            .has_conversion(Email::value, Email::new)
            .column_name("email_address")
            .has_max_length(100);
    }
}

let customer = Customer { id: 1, email: Email::new("ana@example.org".into())? };
let saved: Customer = db.customers.insert(&customer).await?;
```

The encoder's return type determines the SQL storage type. Here the column is `nvarchar(100)`. A full-model write calls the encoder. Reading a row or the result of an insert calls the decoder before constructing the model. A decoder failure returns a mapping error naming the physical column and exposes the domain error through `Error::source`. Decoder errors implement `std::error::Error + Send + Sync + 'static`. A function pair with inferred field type accepts storage operands such as `Customer::email.eq("ana@example.org")`. To pass an `Email` directly, register a named converter or declare the function pair on `property::<Email>(Customer::email)`. [Filtering by a domain value](query-builder.md#filter-by-a-converted-domain-value)

To share a named conversion, implement `ValueConverter` in infrastructure with `Model = Email`, `Storage = String`, and `Error = InvalidEmail`. Implement `encode` and `decode` by delegating to the same domain methods. A second map can register it on a private, optional field.

```rust
b.property(Contact::email)
    .has_converter(EmailConverter)
    .getter(Contact::email)
    .has_max_length(180);
```

For `Option<Email>`, the ORM maps `None` to SQL NULL and skips the decoder when reading NULL. Each map controls its own column name and length. A model factory receives the decoded domain values and can enforce invariants across several fields or initialize private state. [Domain types](../tests/fixtures/domain/src/lib.rs) · [Converter implementation and SQL Server test](../crates/sql-orm/tests/value_conversion.rs)

On published rc.3, register the storage type explicitly and perform the conversions in an infrastructure getter and factory. For the same two-field Customer the configuration uses `#[entity_mapping(Customer, writable, factory = restore_customer)]` with these registrations:

```rust
b.has_key::<i64>(Customer::id);
b.property::<String>(Customer::email)
    .getter(email_text)
    .column_name("email_address")
    .has_max_length(100);
```

Here `email_text(&Customer) -> String` reads `customer.email.value()`. The factory `restore_customer(id: i64, text: String) -> Result<Customer, OrmError>` calls `Email::new(text)` and translates a validation failure to a mapping error.

<a id="consultas-desde-dbcontext"></a>

## Query from a context

```rust,ignore
// infrastructure/src/db.rs
use crate::employee_map::{EmployeeFields, EmployeeMap};
use domain::Employee;
use sql_orm::prelude::*;
#[derive(DbContext)]
pub struct AppDb {
    pub employees: MappedDbSet<EmployeeMap>,
}

let employees: Vec<Employee> = db.employees.query()
    .filter(Employee::active.eq(true))
    .order_by(Employee::name.asc())
    .all().await?;
```

`all()` returns `Vec<Employee>` and `first()` returns `Option<Employee>`. With no match the result is an empty vector or `None`, respectively. External and derived sets share the builder and transaction. Maps marked `writable` also support writes. [SQL Server tests](../crates/sql-orm/tests/external_configuration.rs)

The attribute implements read policies for the generated map. A hand-written map with no policies also needs `impl sql_orm::MappingReadPolicies for EmployeeMap {}`. `DerivedMapping<E>` delegates to the original entity.

<a id="escritura-de-modelos-externos"></a>

## Write externally mapped models

Add `writable` to generate value extraction from a borrowed model. Public fields used for writes need to implement `Clone` or supply a getter returning the value. The domain owns its constructor. This badge has a key, label and server-generated version.

```rust,ignore
#[entity_mapping(EmployeeBadge, writable, factory = restore)]
impl EntityConfiguration<EmployeeBadge> for BadgeMap {
    fn configure(b: &mut EntityBuilder<EmployeeBadge>) {
        b.to_table("sql_orm_map005_badges");
        b.has_key::<i64>(EmployeeBadge::id).getter(EmployeeBadge::id)
            .column_name("badge_id").is_identity();
        b.property::<String>(EmployeeBadge::label).column_name("badge_label");
        b.property::<Vec<u8>>(EmployeeBadge::version).is_rowversion();
    }
}
```

Register `badges: MappedDbSet<BadgeMap>` to work with domain badges throughout the operation.

```rust,ignore
let mut badge = db.badges.insert(&new_value).await?;
badge.label = "Reception".into();
if let Some(updated) = db.badges.update(&badge).await? {
    db.badges.delete(updated.id()).await?;
}
```

- After rc.3, `insert_input(input)` accepts a scalar `#[derive(Insertable)]` payload targeting `#[orm(mapping = YourMap)]`. Omit generated fields when constructing new records. [Generated values and defaults](api.md#database-generated-values-on-insert)
- `insert(&model)` sends insertable columns and materializes the result from `OUTPUT INSERTED`, including the generated identity and version. Insertable fields with defaults receive the supplied model values.
- `update_input(key, changeset)` accepts an infrastructure-owned `Changeset` targeting the map. Use nested options to clear nullable columns and `update_input_by_key` for composite keys. [Partial update example](api.md#insert-and-partially-update-an-externally-mapped-model)
- `update(&model)` uses the model key and sends **all updatable columns**. With `is_rowversion()`, retain the version read or inserted and use the returned model for the next edit. A stale version on an existing row yields `OrmError::ConcurrencyConflict`. A missing row yields `Ok(None)`.
- `delete(key)` reports whether a row was affected. It uses the single key without checking the version.
- If the factory rejects the row returned by an insert or update, the ORM rolls back the write. Inside `db.transaction(...)` it uses a savepoint. Rolling back the outer transaction undoes all its writes, including any that already returned a model. [Integration tests](../crates/sql-orm/tests/external_crud.rs)

<a id="migraciones-y-políticas-de-mapas-externos"></a>

## Migrations and policy configuration

A map can reuse the `TenantContext`, `AuditFields` and `SoftDeleteFields` types used with derive. Register the policies in the configuration block.

```rust,ignore
b.has_tenant::<Tenant>()
    .has_audit::<Audit>()
    .has_soft_delete::<SoftDelete>();
```

Policy columns belong to infrastructure. A domain employee can contain only `id`, `name` and `active`. The context supplies tenant, audit and deletion values. Tenant-scoped tables require an active tenant. Ordinary queries hide deleted rows. Both `with_deleted()` and `only_deleted()` retain the tenant predicate. [Compiled policy map](../crates/sql-orm/tests/ui/support/employee_policy_map.rs)

Export the mixed context with `model_snapshot_json_from_source::<AppDb>()?`. Its JSON contains derived and externally mapped tables. Use `migration add MyMigration --snapshot-bin model_snapshot` with the CLI. Switching between equivalent mappings, including their policies, produces an empty diff. [Schema and write tests](../crates/sql-orm/tests/external_policies.rs) · [CLI consumer](../.github/scripts/test-query-consumer.sh)

<a id="relaciones-con-navegaciones-opcionales"></a>

## Relationships with optional navigation fields

Declare a foreign key once on the dependent map. The target map determines the referenced table and primary key. These models support assigning a department and querying employees by department.

```rust,ignore
pub struct Employee {
    pub id: i64,
    pub department_id: i64,
}

pub struct Department {
    pub id: i64,
}

// In EmployeeMap::configure, after registering scalar fields.
builder.belongs_to::<DepartmentMap>()
    .foreign_key(Employee::department_id);

// Query with the generated map selectors in scope.
let employees = db.employees.query()
    .filter(Employee::department_id.eq(department.id))
    .all().await?;
```

Use the type of the target's single primary key or its optional equivalent. For an `i64` key, `department_id: Option<i64>` permits an unassigned employee. Two foreign keys to the same map are distinguished by local column. Override the default SQL name, `fk_<table>_<column>`, with `.name("fk_employee_billing_department")`.

<a id="elegir-qué-dirección-se-puede-cargar"></a>

### Choose which directions can be loaded

| Domain fields | Foreign-key configuration |
| --- | --- |
| Neither field | `.foreign_key(Employee::department_id)` is sufficient. |
| Only `Employee.department: Option<Department>` | Add `.navigation(Employee::Department)`. |
| Only `Department.employees: Vec<Employee>` | Add `.inverse_many(Department::Employees)`. |
| Both fields | Chain `.navigation(Employee::Department).inverse_many(Department::Employees)`. |

All four forms produce the same snapshot with a single foreign key. The dependent map exposes the declared directions through `EntityMapping::relationships()`. Each navigation requires an accessible field of the declared type. Recursive singular references also support `Option<Box<T>>`.

If the domain declares only the inverse collection, configure the relationship as follows.

```rust,ignore
builder.belongs_to::<DepartmentMap>()
    .foreign_key(Employee::department_id)
    .inverse_many(Department::Employees);
```

The generated materializer initializes a direct optional navigation to `None`. On the principal, a factory can initialize `employees: Vec::new()`. For a one-to-one relationship, `.unique()` creates a unique index over the foreign key. Add `.inverse_one(Department::Employee)` when the principal also has a singular field to populate.

<a id="consultar-por-una-fk-sin-navegación"></a>

### Query by foreign key without a navigation

The external map generates `EmployeeMap::Department` for `department_id`. A derived employee with a structured foreign key uses `Employee::Department`. `billing_department_id` and `shipping_department_id` produce separate selectors. If a generated FK name collides, derive adds the suffix `Link` to the new selector.

```rust,ignore
let active_employees = db.employees.query()
    .where_has(EmployeeMap::Department, Department::active.eq(true))?
    .all().await?;

let summary = db.employees.query()
    .left_join_relation(EmployeeMap::Department.aliased("d"))?
    .select_as::<EmployeeSummary>((
        Employee::id.as_("id"),
        Department::id.aliased("d").as_("department_id"),
    ))
    .all().await?;
```

This example assumes the target maps `active: bool` and the DTO has `department_id: Option<i64>`. `where_missing` includes employees with no visible matching department, including a null FK. `inner_join_relation` requires a visible match. With `left_join_relation`, the employee remains and the department column is `None` when there is no match.

<a id="cargar-las-navegaciones-del-dominio"></a>

### Load domain navigations

With both directions configured, load departments with their employees and then load each employee's department.

```rust,ignore
use infrastructure::mappings::*;
use sql_orm::prelude::*;

let departments: Vec<Department> = db.departments.query()
    .include(Department::Employees.then(Employee::Department))
    .all().await?;
```

The navigation selector identifies a model field and its materializing map. Import the traits from the module declaring the FK. Here the glob import brings them into scope. For explicit imports, use `EmployeeMapDepartmentDirectNavigation` for `Employee::Department` and `EmployeeMapDepartmentInverseNavigation` for `Department::Employees`. With only the inverse field, `include(Department::Employees)` works, but the next hop to the department fails to compile. The FK selector `EmployeeMap::Department` remains available for existence queries.

Batch loading shares parent keys. Request a direct joined load with `include(Employee::Department.joined())`. Loaded targets implement `Clone` because several parents may share a row. An unmatched collection is empty. A reference with no visible match is `None` for both `Option<T>` and `Option<Box<T>>`.

<a id="seguimiento-y-escritura-de-grafos-externos"></a>

### Track and write external graphs

Use `first_tracked()` to edit a loaded graph with `save_changes()`. Mark the maps to be edited as `writable`, register their sets, and use `Clone` models. Here a member has two references that can point to the same person.

```rust,ignore
let mut team = db.teams.query()
    .include(Team::Members.then(Member::Lead))
    .include(Team::Members.then(Member::Reviewer))
    .first_tracked().await?.unwrap();

let member = &mut team.members[0];
if let Some(lead) = member.lead.as_mut() {
    lead.name = "Ana".into();
}
if let Some(reviewer) = member.reviewer.as_mut() {
    reviewer.office = 8;
}
db.save_changes().await?;
```

When both paths reach the same person, changes to different fields merge into one UPDATE. Conflicting values for the same field produce a save conflict. Reconcile the copies and retry. A second map for a historical table tracks a row with the same key independently.

To create a team and new members, add the model with its populated collection. After saving, the handle contains the generated team and member keys.

```rust,ignore
let team = db.teams.add_tracked(new_team);
db.save_changes().await?;
let id = team.id;
```

The context inserts the parent first and propagates its single key to the children. Add children to a loaded collection, or unlink them when the FK is optional. Changing a FK through a navigation requires write access to the field. A getter supplies read access. Immediate `MappedDbSet::insert` writes the root's scalar columns. [SQL Server scenarios](../crates/sql-orm/tests/mapped_tracking.rs)

<a id="políticas-y-auditoría-en-ambos-extremos"></a>

### Policies and auditing at both ends

Each map configures its own table. Existence queries apply target policies inside the subquery. Inferred relationship joins apply them in ON. A hidden department leaves a visible employee's reference empty. A global catalog can omit the tenant policy. [Entity policies](entity-policies.md)

[Relationship declaration, querying and directional loading tasks](tareas-mejoras-orm.md#map-009)

<a id="contrato-y-límites-de-implementación"></a>

## Implementation contract and limits

- **Configuration.** The macro translates `EntityConfiguration<Model>` into `EntityMapping` with an associated model, static metadata and row materialization. Writable maps also supply column values and identity for CRUD. Build metadata once per map.
- **Privacy and coherence.** Infrastructure implements the trait on its local map type and generates an extension trait for the domain model. Private data can be exposed through getters and a validating factory whose errors propagate to the caller.
- **Macro scope.** Only declared fields participate. Rust checks generated accesses. An arbitrary closure does not expose an expression tree. Direct struct construction needs every required field. Use a factory when the domain requires additional initialization. Type aliases use Rust's existing conversions.
- **Compatibility.** Derive keeps its public signatures and symbols. Both paths share the AST, parameter binding, SQL type checks, policies, migrations and execution. The mapping contract does not require reflection or an additional predicate macro.
- **Relationships and unit of work.** External descriptors preserve source, target and cardinality. Use `include` and `then` in directions with a materializable field. Derived and external sets share the context's transaction and write ordering. [Graph writes](relaciones-y-escritura-de-grafos.md)

Separate application crates verify domain independence and `Vec<Employee>` results. Tests compare parameterized SQL and rows with a derived equivalent and exercise scalar writes, policies and snapshots. MAP-008 covers incremental adoption. [Implementation tasks](tareas-mejoras-orm.md#map-001)

For remaining work on the typed-default catalog and the end-to-end Customer example, see the [post-rc.3 implementation tasks](tareas-mejoras-orm.md#customer-mapping-value-objects-and-typed-sql-defaults).
