# Configurar el ORM en una aplicación

Este recorrido usa la API de `main`. Vamos a mapear un empleado del dominio a la tabla `hr.employees`, registrar el mapa en el contexto y consultar esa tabla. La configuración del mapa describe el esquema que compartirán los entornos. La cadena de conexión y los tiempos de espera se eligen al arrancar cada instancia de la aplicación.

Si quieres elegir dónde declarar los campos, compara las [dos configuraciones de la misma tabla](code-first.md#la-misma-tabla-con-derive-o-con-un-mapa).

## 1. Define el modelo en el dominio

En el crate `directorio-dominio`, declara los valores que utiliza tu aplicación. En este ejemplo SQL Server asigna el identificador y el nombre puede estar ausente.

```rust
#[derive(Clone)]
pub struct Employee {
    pub id: i64,
    pub name: Option<String>,
    pub active: bool,
}
```

El manifiesto de dominio puede tener la sección `[dependencies]` vacía. El crate de infraestructura depende del dominio y de `sql-orm`. Si tu entidad ya usa `#[derive(Entity)]`, puedes conservarla como `DbSet<T>` y registrar otros modelos mediante mapas externos en el mismo contexto. [Ejemplo de contexto mixto](../examples/external-mapping/src/lib.rs)

## 2. Declara una configuración por entidad en infraestructura

En `src/employee_map.rs`:

```rust
use directorio_dominio::Employee;
use sql_orm::prelude::*;

pub struct EmployeeMap;

#[entity_mapping(Employee, writable)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("employees").has_schema("hr");
        b.has_key::<i64>(Employee::id)
            .column_name("employee_id")
            .is_identity();
        b.property::<Option<String>>(Employee::name)
            .column_name("display_name")
            .has_max_length(180);
        b.property::<bool>(Employee::active).has_default(true);
    }
}
```

El resultado se puede leer directamente en el esquema:

| Declaración Rust | Efecto en SQL Server |
| --- | --- |
| `to_table("employees").has_schema("hr")` | El mapa usa `[hr].[employees]`. Si omites `has_schema`, el esquema es `dbo`. |
| `has_key::<i64>(Employee::id)…is_identity()` | `employee_id` es una clave primaria `bigint` generada por SQL Server. |
| `property::<Option<String>>(Employee::name)` | `display_name` admite `NULL`. El límite configurado es de 180 unidades en `nvarchar(180)`. |
| `property::<bool>(Employee::active).has_default(true)` | La columna `active` tiene un valor predeterminado en el esquema. Al llamar a `insert(&employee)`, el ORM envía el valor de `employee.active`, incluido `false`. |

La macro genera los selectores de columna, la lectura de filas y, con `writable`, la extracción de valores para las escrituras. Para un conjunto de solo lectura, usa `#[entity_mapping(Employee)]`. Si el dominio protege un campo privado, declara su `getter` y una `factory` que reconstruya una instancia válida. [Ejemplo con clave privada](../examples/external-mapping/src/lib.rs)

## 3. Registra el mapa y configura la conexión

En `src/lib.rs` de infraestructura:

```rust
mod employee_map;

use directorio_dominio::Employee;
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

La aplicación lee `DATABASE_URL` y pasa su contenido al contexto. Los 5 y 30 segundos son valores elegidos para el ejemplo. Si te sirven las opciones predeterminadas del controlador, basta con `Directory::connect(&url).await?`. Para reutilizar conexiones, activa la feature `pool-bb8` y construye el contexto con `from_pool`. [Conexiones y transacciones](transactions.md#pool-support)

El campo `employees: MappedDbSet<EmployeeMap>` registra la configuración. El import de `EmployeeFields` hace que `Employee::id` en la consulta apunte a `employee_id`. El resultado contiene instancias del tipo del dominio.

## 4. Comprueba el mapa antes de aplicar la migración

El contexto puede exportar su esquema sin abrir una conexión. En una prueba del mismo crate de infraestructura:

```rust
#[test]
fn employee_map_is_registered() {
    let snapshot = sql_orm::model_snapshot_from_source::<Directory>();
    let table = snapshot.schema("hr").unwrap().table("employees").unwrap();
    assert!(table.columns.iter().any(|c| c.name == "display_name" && c.nullable));
}
```

Para generar la migración, un binario `model_snapshot` imprime el resultado de `sql_orm::model_snapshot_json_from_source::<Directory>()?`. Con la CLI del mismo checkout, ejecuta `sql-orm-cli migration add CreateDirectory --snapshot-bin model_snapshot`. Revisa `up.sql` y aplica la migración a la base elegida con `sql-orm-cli database update --execute`. [Exportador completo](../examples/external-mapping/src/bin/model_snapshot.rs) · [Comandos reproducibles](../examples/external-mapping/README.md)

## Ampliar la configuración

| Necesidad | Dónde se configura |
| --- | --- |
| Relacionar empleados y departamentos | En el mapa de empleado, declara `belongs_to::<DepartmentMap>()` y `foreign_key(Employee::department_id)`. Añade `navigation` o `inverse_many` en las direcciones donde exista un campo de dominio que quieras cargar. [Relaciones con y sin navegación](mapeo-externo-de-entidades.md#relaciones-con-navegaciones-opcionales) |
| Aislar tenants y registrar quién escribe | Registra `has_tenant::<Tenant>()` y `has_audit::<Audit>()` en el mapa. Al procesar una petición, establece el tenant con `with_tenant` y los valores de auditoría con `with_audit_request_values`. [Políticas y valores de contexto](mapeo-externo-de-entidades.md#migraciones-y-políticas-de-mapas-externos) |
| Detectar escrituras concurrentes | Mapea la versión con `property::<Vec<u8>>(...).is_rowversion()` y conserva la versión obtenida al leer. Una actualización con una versión obsoleta devuelve `OrmError::ConcurrencyConflict` si la fila sigue presente. [Escritura y concurrencia](mapeo-externo-de-entidades.md#escritura-de-modelos-externos) |
