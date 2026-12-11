# Del modelo Rust a la tabla de SQL Server

El contexto reúne los metadatos de las entidades y los mapas registrados en sus conjuntos. La CLI usa esos metadatos para generar el snapshot y las migraciones. Puedes comprobar qué esquema describe tu código antes de abrir una conexión.

<a id="choose-where-the-mapping-lives"></a>

## Elegir dónde declarar el mapeo

| Si tu aplicación… | Declara el mapeo en… | Registra en el contexto | Resultado de `.all().await?` |
| --- | --- | --- | --- |
| Define el modelo persistido con la biblioteca | El struct con `#[derive(Entity)]`, disponible en rc.2 y en main | `DbSet<EmployeeRow>` | `Vec<EmployeeRow>` |
| Mantiene las entidades de dominio en otro crate | La implementación de `EntityConfiguration<Employee>` en infraestructura, disponible en main | `MappedDbSet<EmployeeMap>` | `Vec<Employee>` |

Puedes adoptar mapas externos por entidad. Por ejemplo, el [directorio ejecutable](../examples/external-mapping/src/lib.rs) registra oficinas con derive y departamentos y empleados con mapas externos en un solo contexto.

<a id="entity"></a>

## La misma tabla con derive o con un mapa

Queremos una tabla `hr.employees` con tres columnas: una clave `employee_id` generada por SQL Server, un nombre opcional de hasta 180 unidades en `nvarchar` y un indicador `active` que por defecto vale verdadero.

**Con derive**, las anotaciones se colocan junto a los campos. El nombre Rust puede diferir de la columna física:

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

**Con un mapa externo**, el dominio define `Employee { id, name, active }`. Infraestructura importa ese tipo y configura las columnas. El ejemplo declara un mapa de lectura. Añade `writable` al atributo si también quieres insertar o actualizar el modelo mediante el conjunto.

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

Ambas declaraciones describen `employee_id bigint IDENTITY` como PK, `display_name nvarchar(180) NULL` y `active bit NOT NULL` con valor predeterminado `1`. En la consulta usas `Employee::name` y en el SQL aparece `display_name`. Si consultas desde otro módulo, importa el trait generado `EmployeeFields`. [Comparación compilada y consulta sobre la misma tabla](../crates/sql-orm/tests/external_configuration.rs) · [Modelo de dominio, mapa y contexto paso a paso](configuracion.md)

<a id="supported-column-attributes"></a>

## Tipos, claves y columnas generadas

| Campo Rust | Tipo SQL Server en main | Decisión del modelo |
| --- | --- | --- |
| `bool`, `i32`, `i64`, `f64` | `bit`, `int`, `bigint`, `float` | Una PK entera puede usar `identity` si el servidor asigna su valor. |
| `String` | `nvarchar(255)` por defecto | Ajusta la longitud con `length` o `has_max_length`. |
| `Option<T>` | El mismo tipo SQL que `T`, admite `NULL` | Para un nombre opcional usa `Option<String>` tanto en el dominio como al registrar la propiedad. |
| `Vec<u8>` | `varbinary` | Usa `rowversion` o `is_rowversion()` si representa el token de concurrencia generado por el servidor. |
| `Uuid`, `Decimal` | `uniqueidentifier`, `decimal(18,2)` por defecto para `Decimal` | En el derive, `precision` y `scale` ajustan el decimal. |
| `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `DateTime<FixedOffset>` | `date`, `time`, `datetime2`, `datetimeoffset` | Usa el tipo de chrono correspondiente a la información que deba conservar la columna. |

En el derive, `#[orm(primary_key)]` identifica la clave; las entidades con clave compuesta usan todos sus componentes en las operaciones de CRUD compatibles. Las escrituras de grafos requieren claves simples. Un índice único se declara con `#[orm(unique)]`; para un índice por varias columnas, declara el orden en el struct, por ejemplo `#[orm(index(name = "ix_orders_customer_total", columns(customer_id, total_cents)))]`. [Tipos y valores por defecto](../crates/sql-orm-core/src/lib.rs) · [Fixture de índice compuesto](../crates/sql-orm/tests/ui/entity_composite_index_valid.rs) · [CRUD con clave compuesta](api.md#composite-keys-in-dbset-crud)

Distingue un valor predeterminado de una columna generada. SQL Server usa el default cuando el INSERT omite esa columna. Un mapa escribible que envía `active = false` conserva ese valor. Una columna calculada con `#[orm(unsafe_computed_sql = "...")]` toma su valor de la expresión de la base; `identity` y `rowversion` también se generan en el servidor. Los atributos de derive para SQL explícito, índices, renombrado (`renamed_from`) y relaciones se describen en la [referencia de API](api.md) y la [guía de relaciones](relationships.md).

Si necesitas ajustar el tipo físico en el derive, usa `sql_type` para los tipos SQL reconocidos y `unsafe_sql_type` para una declaración específica del servidor. Un atributo `unsafe_default_sql` o `unsafe_computed_sql` contiene SQL del esquema. Para una FK declara el destino con `foreign_key(entity = ..., column = ...)` y, si corresponde, su regla `on_delete`.

<a id="dbcontext"></a>

## Registrar las entidades y reconstruir campos privados

Un contexto puede contener ambos tipos de conjunto:

```rust
#[derive(DbContext)]
pub struct Directory {
    pub departments: MappedDbSet<DepartmentMap>,
    pub employees: MappedDbSet<EmployeeMap>,
    pub offices: DbSet<Office>,
}
```

En este ejemplo, `Department.id` es privado. El mapa registra `.getter(Department::id)` para leer su valor. Al materializar una fila invoca la fábrica declarada con `factory = restore_department`; esta delega en `Department::restore(id)`. El dominio comprueba que la clave es positiva e inicializa la colección de empleados. Una fila rechazada por la fábrica produce un error de mapeo. [Dominio con clave privada](../examples/external-mapping/domain/src/lib.rs) · [Fábrica y contexto mixto](../examples/external-mapping/src/lib.rs)

<a id="insertable-and-changeset"></a>

## Elegir los datos de escritura

Con derive, un `Insertable` describe la entrada para el alta y un `Changeset` los cambios para la actualización. El [ejemplo de usuarios](../examples/quickstart/src/lib.rs) omite la identidad en `NewUser` y acepta un cambio de nombre en `UpdateUser`. Para mapas externos, [la guía de escrituras](mapeo-externo-de-entidades.md#escritura-de-modelos-externos) muestra cómo habilitar CRUD con `writable`.

<a id="entity-policies"></a>
<a id="audit-metadata"></a>
<a id="soft-delete"></a>
<a id="tenant"></a>

## Incorporar políticas al modelo

Audit, soft delete y tenant pueden aportar columnas al snapshot. Una columna de auditoría declarada en el tipo de política se mantiene en sus metadatos; para leerla desde la API de la entidad necesitarías un campo o proyección apropiados. Consulta la [guía de políticas](entity-policies.md) para configurar quién aporta los valores al escribir y qué filtros se aplican al leer.

<a id="migrations"></a>
<a id="limits"></a>

## Verificar el esquema antes de migrar

Desde la raíz del repositorio, exporta el snapshot del ejemplo mixto:

```sh
cargo run --locked --manifest-path examples/external-mapping/Cargo.toml --bin model_snapshot
```

Busca las tablas `dbo.departments`, `dbo.employees` y `dbo.offices` y la FK que sale de `employees.department_id`. Puedes comprobar también la equivalencia de los dos modos sin conectarte a SQL Server:

```sh
cargo test --locked -p sql-orm --test external_configuration external_selectors_share_metadata_and_predicates_with_derived_fields
cargo test --locked -p sql-orm --test external_policies policy_columns_match_the_derived_snapshot_and_diff
```

La primera prueba compara las columnas de empleados y sus selectores. La segunda compara snapshots con políticas, incluidas las claves, y verifica que no haya diferencias de esquema, columnas o relaciones. Una vez revisado el snapshot, continúa con la [generación y aplicación de la migración](migrations.md).
