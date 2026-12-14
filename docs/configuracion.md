<a id="configurar-el-orm-en-una-aplicación"></a>

# Configure the ORM in an application

This walkthrough uses main to map a domain employee to `hr.employees`, register the map in a context and query the table. The map defines a schema shared by all environments. Supply the connection string and timeouts when starting each application instance.

To choose where to declare fields, compare [two ways to map the same table](code-first.md#map-the-same-table-in-two-ways).

<a id="1-define-el-modelo-en-el-dominio"></a>

## 1. Define the domain model

Declare the application data in the `directory-domain` crate. Here SQL Server assigns the ID and the name is optional.

```rust
#[derive(Clone)]
pub struct Employee {
    pub id: i64,
    pub name: Option<String>,
    pub active: bool,
}
```

The domain crate can have an empty `[dependencies]` section. Infrastructure depends on both the domain and `sql-orm`. Existing derived entities can remain in `DbSet<T>` alongside externally mapped models. [Mixed context example](../examples/external-mapping/src/lib.rs)

<a id="2-declara-una-configuración-por-entidad-en-infraestructura"></a>

## 2. Configure the entity in infrastructure

Define the mapping in `src/employee_map.rs`. The development version after rc.3 infers built-in scalar types from the domain fields. On rc.3, write the type explicitly, for example `b.has_key::<i64>(Employee::id)`.

```rust
use directory_domain::Employee;
use sql_orm::prelude::*;

pub struct EmployeeMap;

#[entity_mapping(Employee, writable)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("employees").has_schema("hr");
        b.has_key(Employee::id)
            .column_name("employee_id")
            .is_identity();
        b.property(Employee::name)
            .column_name("display_name")
            .has_max_length(180);
        b.property(Employee::active).has_default(true);
    }
}
```

For the runnable Customer model, register `b.property(Customer::email).has_converter(EmailConverter).has_max_length(100)`. The converter validates stored text through `Email::new`. On published rc.3, use a string getter and a validating model factory. A property spanning several columns currently needs an infrastructure row and repository mapping. [Customer mappings for both versions](customer-workflow.md) · [Multi-column design decision](multi-column-value-objects.md)

The mapping produces the following schema.

| Rust configuration | SQL Server effect |
| --- | --- |
| `to_table("employees").has_schema("hr")` | Maps to `[hr].[employees]`. The default schema is `dbo`. |
| `has_key(Employee::id)…is_identity()` | SQL Server generates the `bigint` primary key, `employee_id`. |
| `property(Employee::name)` | `display_name` allows `NULL` and maps to `nvarchar(180)` with the configured length. |
| `property(Employee::active).has_default(true)` | The schema has a default. When calling `insert(&employee)`, the ORM sends the supplied value, including `false`. |

The macro generates column selectors, row materialization and, with `writable`, value extraction for writes. Use `#[entity_mapping(Employee)]` for read-only access. For a private field, register a getter and a factory that reconstructs a valid entity. [Private key example](../examples/external-mapping/src/lib.rs)

<a id="3-registra-el-mapa-y-configura-la-conexión"></a>

## 3. Register the map and configure the connection

In the infrastructure crate's `src/lib.rs`, declare the context and its initialization.

```rust
mod employee_map;

use directory_domain::Employee;
use employee_map::{EmployeeFields, EmployeeMap};
use sql_orm::prelude::*;
use std::time::Duration;

#[derive(DbContext)]
pub struct Directory {
    pub employees: MappedDbSet<EmployeeMap>,
}

pub async fn connect() -> Result<Directory, Box<dyn std::error::Error>> {
    let url = std::env::var("DATABASE_URL")?;
    let timeouts = MssqlTimeoutOptions::new()
        .with_connect_timeout(Duration::from_secs(5))
        .with_query_timeout(Duration::from_secs(30));
    let options = MssqlOperationalOptions::new().with_timeouts(timeouts);
    Ok(Directory::connect_with_options(&url, options).await?)
}

pub async fn active_employees(db: &Directory) -> Result<Vec<Employee>, OrmError> {
    db.employees.query()
        .filter(Employee::active.eq(true))
        .order_by(Employee::id.asc())
        .all().await
}
```

The application reads `DATABASE_URL` and passes it to the context. The five- and thirty-second timeouts are example settings. To use driver defaults, call `Directory::connect(&url).await?`. To reuse connections with the generated `from_pool` constructor, forward and enable the consumer feature shown in the pool setup. [Connections and transactions](transactions.md#pool-support)

The `employees: MappedDbSet<EmployeeMap>` field registers the map. Importing `EmployeeFields` makes `Employee::id` refer to the mapped `employee_id` column. The query returns domain models.

To supply tenant and actor values when constructing a context, see [Configure policies when creating a context](entity-policies.md#configure-policies-when-creating-a-context).

<a id="4-comprueba-el-mapa-antes-de-aplicar-la-migración"></a>

## 4. Verify the map before migrating

Export the context schema without opening a connection. Put this test in the infrastructure crate.

```rust
#[test]
fn employee_map_is_registered() {
    let snapshot = sql_orm::model_snapshot_from_source::<Directory>();
    let table = snapshot.schema("hr").unwrap().table("employees").unwrap();
    assert!(table.columns.iter().any(|c| c.name == "display_name" && c.nullable));
}
```

For migration generation, have a `model_snapshot` binary print the result of `sql_orm::model_snapshot_json_from_source::<Directory>()?`. With the matching CLI, run `sql-orm-cli migration add CreateDirectory --snapshot-bin model_snapshot`. Review `up.sql`, then run `sql-orm-cli database update --execute` against the intended database. [Snapshot exporter](../examples/external-mapping/src/bin/model_snapshot.rs) · [Reproducible commands](../examples/external-mapping/README.md)

<a id="ampliar-la-configuración"></a>

## Extend the configuration

| Goal | Configuration |
| --- | --- |
| Relate employees and departments | On the employee map, declare `belongs_to::<DepartmentMap>()` and `foreign_key(Employee::department_id)`. Declare `navigation` or `inverse_many` for each direction with a domain field to populate. [Optional navigations](mapeo-externo-de-entidades.md#relationships-with-optional-navigation-fields) |
| Isolate tenants and audit writes | Register `has_tenant::<Tenant>()` and `has_audit::<Audit>()`. Supply the request tenant with `with_tenant` and audit values with `with_audit_request_values`. [Map policies](mapeo-externo-de-entidades.md#migrations-and-policy-configuration) |
| Detect concurrent writes | Configure `property::<Vec<u8>>(...).is_rowversion()` and retain the version read from the row. Updating an existing row with a stale version returns `OrmError::ConcurrencyConflict`. [Writes and concurrency](mapeo-externo-de-entidades.md#write-externally-mapped-models) |

For an overridable database default, use `.has_default(Sql::utc_now)` on a timestamp property. To generate it on every model insert, use `.generated_on_insert(Sql::utc_now)`. [Named SQL Server defaults and compatible storage types](code-first.md#named-sql-server-defaults)

Use the storage value in a literal default, including when a domain field has a converter. See the [literal default compatibility matrix](code-first.md#literal-defaults-and-storage-limits) for integer ranges, decimal precision, text length and binary values.
