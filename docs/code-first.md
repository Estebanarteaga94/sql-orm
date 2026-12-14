<a id="del-modelo-rust-a-la-tabla-de-sql-server"></a>

# From Rust model to SQL Server table

A context collects metadata from its registered entities and maps. The CLI uses that metadata to generate a snapshot and migrations. You can inspect the schema before opening a connection.

<a id="elegir-dónde-declarar-el-mapeo"></a>

## Choose where the mapping lives

| If your application… | Declare the mapping on | Register | Result of `.all().await?` |
| --- | --- | --- | --- |
| Defines persistence alongside the model | A struct with `#[derive(Entity)]` (rc.2 and main) | `DbSet<EmployeeRow>` | `Vec<EmployeeRow>` |
| Keeps domain entities in a separate crate | An infrastructure implementation of `EntityConfiguration<Employee>` (main) | `MappedDbSet<EmployeeMap>` | `Vec<Employee>` |

Adopt external mappings one entity at a time. The [runnable directory example](../examples/external-mapping/src/lib.rs) registers derived offices and externally mapped departments and employees in one context.

<a id="entity"></a>

<a id="la-misma-tabla-con-derive-o-con-un-mapa"></a>

## Map the same table in two ways

The target table, `hr.employees`, has a server-generated key, an optional display name of type `nvarchar(180)` and an `active` flag that defaults to true.

**With derive**, put the attributes on the fields. Rust field names can differ from their physical column names.

```rust
use sql_orm::prelude::*;

#[derive(Entity, Clone)]
#[orm(schema = "hr", table = "employees")]
struct EmployeeRow {
    #[orm(column = "employee_id", primary_key, identity)]
    id: i64,
    #[orm(column = "display_name", length = 180)]
    name: Option<String>,
    #[orm(unsafe_default_sql = "1")]
    active: bool,
}
```

**With an external map**, the domain defines `Employee { id, name, active }`. Infrastructure imports that type and configures its columns. This is a read mapping. Add `writable` to the attribute to insert and update models through the set.

```rust
pub struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("employees").has_schema("hr");
        b.has_key::<i64>(Employee::id)
            .column_name("employee_id").is_identity();
        b.property::<Option<String>>(Employee::name)
            .column_name("display_name").has_max_length(180);
        b.property::<bool>(Employee::active).has_default(true);
    }
}
```

Both declarations produce an `employee_id bigint IDENTITY` primary key, `display_name nvarchar(180) NULL` and `active bit NOT NULL` with default `1`. Query using `Employee::name` and the generated SQL uses `display_name`. Import the generated `EmployeeFields` trait when querying from another module. [Mapping comparison and query test](../crates/sql-orm/tests/external_configuration.rs) · [Configuration walkthrough](configuracion.md)

<a id="supported-column-attributes"></a>

<a id="tipos-claves-y-columnas-generadas"></a>

## Column types, keys and generated values

| Rust field | SQL Server type on main | Configuration |
| --- | --- | --- |
| `bool`, `i32`, `i64`, `f64` | `bit`, `int`, `bigint`, `float` | Use `identity` for a server-assigned integer primary key. |
| `String` | `nvarchar(255)` by default | Set the length with `length` or `has_max_length`. |
| `Option<T>` | The SQL type for `T`, allowing `NULL` | Use the optional type on both the domain field and its mapped property. |
| `Vec<u8>` | `varbinary` | Use `rowversion` or `is_rowversion()` for a server-generated concurrency token. |
| `Uuid`, `Decimal` | `uniqueidentifier`, `decimal(18,2)` by default | Set decimal `precision` and `scale` in the derive. |
| `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `DateTime<FixedOffset>` | `date`, `time`, `datetime2`, `datetimeoffset` | Choose the chrono type that preserves the required date, time and offset information. |

Mark a primary key with `#[orm(primary_key)]`. Supported CRUD operations use every component of a composite key. Graph writes require single-column keys. Mark a field with `#[orm(unique)]` for a unique index. For a multi-column index, specify the column order on the struct, for example `#[orm(index(name = "ix_orders_customer_total", columns(customer_id, total_cents)))]`. [Type defaults](../crates/sql-orm-core/src/lib.rs) · [Composite index fixture](../crates/sql-orm/tests/ui/entity_composite_index_valid.rs) · [Composite-key CRUD](api.md#composite-keys-in-dbset-crud)

SQL Server applies a default when an INSERT omits the column. A writable map that sends `active = false` stores that value. With `#[orm(unsafe_computed_sql = "...")]`, SQL Server computes the value from the schema expression. It also generates identity and rowversion values. See the [API reference](api.md) and [relationships](relationships.md) for explicit SQL, indexes, column renames (`renamed_from`) and relationship attributes.

Use `sql_type` in the derive for recognized SQL types or `unsafe_sql_type` for a server-specific declaration. The `unsafe_default_sql` and `unsafe_computed_sql` attributes accept schema SQL. Declare a foreign-key target with `foreign_key(entity = ..., column = ...)` and specify `on_delete` where needed.

<a id="dbcontext"></a>

<a id="registrar-las-entidades-y-reconstruir-campos-privados"></a>

## Register entities and materialize private fields

A context can contain both kinds of set.

```rust
#[derive(DbContext)]
pub struct Directory {
    pub departments: MappedDbSet<DepartmentMap>,
    pub employees: MappedDbSet<EmployeeMap>,
    pub offices: DbSet<Office>,
}
```

Here `Department.id` is private. The map uses `.getter(Department::id)` to read the key. During materialization, `factory = restore_department` delegates to `Department::restore(id)`. The domain validates that the key is positive and initializes the employee collection. A row rejected by the factory produces a mapping error. [Domain model](../examples/external-mapping/domain/src/lib.rs) · [Factory and context](../examples/external-mapping/src/lib.rs)

<a id="insertable-and-changeset"></a>

<a id="elegir-los-datos-de-escritura"></a>

## Choose insert and update payloads

With derive, an `Insertable` supplies values for an insert and a `Changeset` describes an update. The [user example](../examples/quickstart/src/lib.rs) omits the identity from `NewUser` and accepts a name change in `UpdateUser`. For external maps, enable CRUD with [writable mappings](mapeo-externo-de-entidades.md#write-externally-mapped-models).

<a id="entity-policies"></a>

<a id="audit-metadata"></a>

<a id="soft-delete"></a>

<a id="tenant"></a>

<a id="incorporar-políticas-al-modelo"></a>

## Add policies to the model

Auditing, soft delete and tenancy can contribute columns to the snapshot. An audit column declared on the policy type belongs to the policy metadata. Reading it through the entity API requires a suitable field or projection. The [policy guide](entity-policies.md) explains who supplies write values and which read filters apply.

<a id="migrations"></a>

<a id="limits"></a>

<a id="verificar-el-esquema-antes-de-migrar"></a>

## Verify the schema before migrating

Export the mixed example's snapshot from the repository root.

```sh
cargo run --locked --manifest-path examples/external-mapping/Cargo.toml --bin model_snapshot
```

Look for `dbo.departments`, `dbo.employees`, `dbo.offices` and the foreign key on `employees.department_id`. Run these checks to compare the two mapping modes without a database connection.

```sh
cargo test --locked -p sql-orm --test external_configuration external_selectors_share_metadata_and_predicates_with_derived_fields
cargo test --locked -p sql-orm --test external_policies policy_columns_match_the_derived_snapshot_and_diff
```

The first test compares employee columns and selectors. The second compares policy-enabled snapshots, including keys, and checks for schema, column and relationship differences. After reviewing the snapshot, [generate and apply the migration](migrations.md).

## Named SQL Server defaults

On the development branch, an external configuration and an entity derive accept the same associated constants. The storage type determines which expressions compile. Each expression also works with the corresponding `Option<T>`.

| Rust storage type | SQL Server type | Associated constant | Default expression |
| --- | --- | --- | --- |
| `Uuid` | `uniqueidentifier` | `Sql::new_id` | `NEWID()` |
| `Uuid` | `uniqueidentifier` | `Sql::new_sequential_id` | `NEWSEQUENTIALID()` |
| `NaiveDate` | `date` | `Sql::utc_date` | `CONVERT(date, SYSUTCDATETIME())` |
| `NaiveTime` | `time` | `Sql::utc_time` | `CONVERT(time, SYSUTCDATETIME())` |
| `NaiveDateTime` | `datetime2` | `Sql::utc_now` | `SYSUTCDATETIME()` |
| `DateTime<FixedOffset>` | `datetimeoffset` | `Sql::now_with_offset` | `SYSDATETIMEOFFSET()` (server-local time and offset) |

For an externally mapped `Order` with an application-overridable date and a database-generated creation timestamp, configure the two properties independently.

```rust
builder.property(Order::business_date).has_default(Sql::utc_date);
builder.property(Order::created_at).generated_on_insert(Sql::utc_now);
```

On a derived entity, use `#[orm(has_default = Sql::utc_date)]` and `#[orm(generated_on_insert = Sql::utc_now)]` on the corresponding fields. With `has_default`, an insert payload can omit the column to use the database default or provide a specific value. Sending `None` explicitly writes SQL `NULL` to a nullable column. With `generated_on_insert`, the ORM omits the column from a model insert. [Insert behavior and payload examples](api.md#database-generated-values-on-insert)

Named expressions require inferred scalar storage in a derive. Identity, computed and rowversion columns have their own generation rules. External maps also accept literal defaults such as `.has_default(true)`. A derive can express an explicit SQL fragment with `#[orm(unsafe_default_sql = "...")]`.

## Literal defaults and storage limits

On the development branch, use the same value in either mapping style. For example, `#[orm(has_default = Sql::decimal("-1.25"))]` and `builder.property(Invoice::adjustment).has_default(Sql::decimal("-1.25"))` produce the same default constraint. A nullable property accepts the same literal as its required counterpart. The column remains insertable.

| SQL Server storage | Default in Rust | Validation |
| --- | --- | --- |
| `tinyint`, `smallint`, `int`, `bigint` | `255`, `-12`, `0` | The integer must fit the Rust field and the SQL column. For example, an `i32` with `sql_type = "tinyint"` accepts 255 and rejects 256. |
| `bit` | `true` or `false` | Compiles to 1 or 0. |
| `decimal(p,s)` | `Sql::decimal("123.45")` | The value must fit Rust `Decimal`, with at most `p - s` digits before the point and `s` significant fractional places after trimming trailing zeros. The default mapping uses `decimal(18,2)`. |
| `money` | `Sql::decimal("-1.2500")` | Up to four fractional places, from −922337203685477.5808 through 922337203685477.5807. Select `sql_type = "money"` on a derived `Decimal` field. |
| `float` | `-0.125` | Supply a finite Rust floating-point literal. |
| `nvarchar(n)` | `"O'Brien"` | Counts UTF-16 code units against the column length and escapes embedded quotes. |
| `varbinary(n)`, `varbinary(max)` | `b"\x00\xff"` | Counts bytes for bounded columns and emits a hexadecimal SQL constant. |
| `uniqueidentifier`, `date`, `time`, `datetime2`, `datetimeoffset` | [Named defaults](#named-sql-server-defaults) | Select an expression with matching storage. |
| `rowversion`, identity or computed columns | Database-generated | Combining a typed default with these generation strategies is a compile error. |
| Explicit custom SQL type | `unsafe_default_sql` on a derive | Register the physical type with `unsafe_sql_type` and supply its SQL default explicitly. The application owns compatibility with that type. |

A converted value object's default uses its storage representation. For example, an email mapped to `String` accepts a Unicode string default and its configured length limit. The domain decoder still validates the value when reading a row. [Value object configuration](configuracion.md)

See how these values appear in the snapshot, forward SQL and rollback for a [context-generated default constraint migration](migrations.md#change-a-default-constraint-from-the-context).
