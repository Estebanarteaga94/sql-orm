# Mapeo de entidades desde infraestructura

**MAP-001 a MAP-006 están implementadas.** Infraestructura puede definir un mapa externo, registrarlo como `MappedDbSet<EmployeeMap>` en el contexto y obtener empleados de dominio con `.first()` y `.all()`.

## Mapeo manual disponible

`EntityMapping` asocia el tipo de infraestructura con el modelo que produce. El método `metadata()` devuelve los metadatos estáticos del mapa y `from_row(&row)` construye el modelo. Por ejemplo, una columna SQL `employee_id` puede alimentar el constructor público de un `Employee` con un campo privado:

```rust
fn from_row<R: Row>(row: &R) -> Result<Employee, OrmError> {
    Employee::new(row.get_required_typed("employee_id")?)
        .ok_or_else(|| OrmError::mapping("employee id must be positive"))
}
```

El constructor pertenece al dominio y decide qué identidades son válidas. El mapa distingue el fallo de conversión de la columna del rechazo del constructor. Para usar el mismo contrato con un modelo que ya implementa `Entity + FromRow`, `DerivedMapping<EmployeeRecord>` delega en sus metadatos y en su materializador existentes. La prueba ejecuta los dos caminos sobre la misma fila. [Mapa manual y adaptador](../crates/sql-orm/tests/entity_mapping.rs) · [Modelo de dominio](../tests/fixtures/domain/src/lib.rs)

## Configuración fluida disponible

En infraestructura, un trait local puede declarar constantes asociadas e implementarse para el modelo del dominio. Al importar ese trait, `Employee::name` identifica la columna y `empleado.name` accede al valor. El mismo selector sirve para configurar la propiedad y para construir un predicado parametrizado.

```rust,ignore
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder.has_key(Employee::id).is_identity();
        builder.property(Employee::name).has_max_length(180);
        builder.property(Employee::active).has_default(true);
    }
}

let filtro = Employee::name.eq("Ada");
```

La declaración manual de una constante necesita el tipo del campo. Puede usar el alias del dominio, como `EmployeeId`, y debe conservar `Option` en campos opcionales. El acceso Rust comprueba tanto el tipo como la visibilidad. Este selector conserva el nombre real de la columna en las consultas:

```rust,ignore
const name: MappedField<EmployeeMap, Option<String>> =
    MappedField::mapped(&EntityColumn::new("name", "display_name"), |e| &e.name);
```

`EntityBuilder` recoge la tabla, el esquema y las columnas. El tipo Rust determina la nulabilidad, el tipo SQL y las opciones disponibles. Por ejemplo, `has_max_length` admite texto y binarios, y `is_identity` admite `i32` e `i64`. Los valores predeterminados se conservan como `SqlValue`. La implementación manual de `EntityMapping` también puede sustituirse por el atributo de la sección siguiente. [Configuración compilada](../crates/sql-orm/tests/ui/support/employee_config.rs) · [Prueba de metadatos y predicados](../crates/sql-orm/tests/external_configuration.rs)

## Punto de partida

Hoy se puede aislar el dominio con un `EmployeeRow` local que derive `Entity` y un repositorio que lo convierta en `Employee`. Eso exige mantener dos representaciones. El mapeo externo ofrecería una segunda vía junto a `#[derive(Entity)]`. Ambos caminos deben producir los mismos metadatos y usar el mismo constructor, compilador SQL Server y ejecutor.

| Componente actual | Qué se aprovecha y qué debe cambiar |
| --- | --- |
| [Contratos de core](../crates/sql-orm-core/src/lib.rs) | Ya existen `EntityMetadata`, `Row`, `Field<E, T>` y `Relation<E, J, C>`. El mapeo debe poder identificar la tabla, las columnas y el tipo devuelto aunque el modelo de dominio carezca de traits del ORM. |
| [Contexto](../crates/sql-orm/src/context.rs) y [derive](../crates/sql-orm-macros/src/lib.rs) | El contexto registra `DbSet<E>` y `MappedDbSet<M>`, comparte conexión y transacción e incluye los metadatos de ambos conjuntos. |
| [Constructor y materialización](../crates/sql-orm/src/dbset_query.rs) | En la ruta derivada `all()` devuelve `Vec<E>`. En la ruta externa el mapa describe el origen SQL y el resultado es `Vec<M::Model>`. |
| [Migraciones](../crates/sql-orm-migrate/src/snapshot.rs) y [tracking](../crates/sql-orm/src/tracking.rs) | El snapshot ya consume metadatos. El registro de seguimiento identifica tipos con `TypeId`; al admitir mapas externos también debe distinguir el mapeo y la clave persistida. |

## Mapeo generado disponible

Aplica `#[entity_mapping(Employee)]` sobre la implementación en infraestructura. El tipo explícito después de `has_key` o `property` permite generar una constante asociada y comprobarla contra el campo del dominio. El tipo puede ser un alias. En este ejemplo el selector `Employee::name` y el materializador leen la misma columna SQL, `display_name`.

```rust,ignore
use dominio::{Employee, EmployeeId};
use sql_orm::prelude::*;

pub struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder.has_key::<EmployeeId>(Employee::id).column_name("employee_id").is_identity();
        builder.property::<Option<String>>(Employee::name).column_name("display_name").has_max_length(180);
        builder.property::<bool>(Employee::active).has_default(true);
    }
}
```

El consumidor importa `EmployeeFields` desde infraestructura y escribe `Employee::id.eq(7_i64)`. Si importa dos mapas del mismo modelo, elige el símbolo con `<Employee as EmployeeFields>::id` o `<Employee as DirectoryFields>::id`. El nombre del trait se forma quitando el sufijo `Map` al nombre del mapa y añadiendo `Fields`. [Configuración compilada](../crates/sql-orm/tests/ui/support/employee_config.rs)

Por defecto el materializador inicializa el struct con sus campos públicos. Para conservar invariantes, se puede indicar `#[entity_mapping(Employee, factory = restore)]` y registrar un campo privado con `b.has_key::<i64>(Employee::id).getter(Employee::id)`. El getter del ejemplo tiene la firma `fn(&Employee) -> i64`. La fábrica recibe los valores en el orden de registro y devuelve `Result<Employee, OrmError>`. Puede traducir un error del constructor de dominio a un error de materialización. [Prueba con campo privado y fábrica](../crates/sql-orm/tests/external_configuration.rs)

El bloque admite llamadas directas al builder. Cada campo y cada nombre SQL se registra una sola vez. Las opciones de columna disponibles son `column_name`, `getter`, `is_identity`, `has_max_length` y `has_default`. Los valores predeterminados admitidos por el atributo son literales booleanos, enteros sin signo explícito y cadenas. La configuración de metadatos se evalúa una vez por mapa.

## Consultas desde DbContext

```rust,ignore
// infraestructura/src/db.rs
use crate::employee_map::{EmployeeFields, EmployeeMap};
use dominio::Employee;
use sql_orm::prelude::*;
#[derive(DbContext)]
pub struct AppDb {
    pub employees: MappedDbSet<EmployeeMap>,
}

let empleados: Vec<Employee> = db.employees.query()
    .filter(Employee::active.eq(true))
    .order_by(Employee::name.asc())
    .all().await?;
```

El repositorio recibe `Vec<Employee>` con `all()` y `Option<Employee>` con `first()`. Una búsqueda sin coincidencias devuelve un vector vacío o `None`, respectivamente. El contexto admite tanto conjuntos externos como campos `DbSet<Entidad>` con derive. Ambos usan el mismo constructor y comparten la transacción. Un mapa que declara `writable` también admite las escrituras descritas a continuación. [Prueba en SQL Server](../crates/sql-orm/tests/external_configuration.rs)

El atributo `entity_mapping` implementa el contrato de políticas de lectura para el mapa generado. Un mapa escrito a mano declara también `impl sql_orm::MappingReadPolicies for EmployeeMap {}` cuando su tabla carece de políticas. El adaptador `DerivedMapping<E>` delega las políticas de lectura en la entidad original.

## Escritura de modelos externos

En infraestructura, añade `writable` al atributo del mapa. Así se generan los accesos para extraer los valores de un modelo prestado. Los campos públicos que se escriben necesitan admitir `Clone` o declarar un `getter` que devuelva el valor. El dominio sigue teniendo su propio constructor. Un ejemplo con la clave de la credencial, su etiqueta y una versión generada por SQL Server:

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

Con `badges: MappedDbSet<BadgeMap>` en el contexto, el consumidor trabaja con el modelo de dominio durante todo el ciclo.

```rust,ignore
let mut badge = db.badges.insert(&nueva).await?;
badge.label = "Recepción".into();
if let Some(actualizada) = db.badges.update(&badge).await? {
    db.badges.delete(actualizada.id()).await?;
}
```

- `insert(&modelo)` envía las columnas insertables y devuelve el modelo reconstruido desde `OUTPUT INSERTED`, con la identidad y la versión asignadas por SQL Server. Los campos insertables con un valor predeterminado reciben el valor del modelo.
- `update(&modelo)` toma la clave del modelo y envía **todas las columnas actualizables**. Con `is_rowversion()`, conserva la versión recibida al leer o insertar hasta llamar a `update`. Para la siguiente edición utiliza el modelo devuelto. Una versión obsoleta produce `OrmError::ConcurrencyConflict` si la fila aún existe. Una fila ausente produce `Ok(None)`.
- `delete(clave)` devuelve si afectó a una fila. Esta operación usa la clave simple y prescinde de la comprobación de versión.
- Si la fábrica rechaza la fila devuelta por un insert o un update, el ORM revierte esa escritura. Dentro de `db.transaction(...)` utiliza un punto de guardado. Un rollback del contexto revierte todas las escrituras del bloque, incluidas las que ya devolvieron un modelo. [Prueba de integración](../crates/sql-orm/tests/external_crud.rs)

## Migraciones y políticas de mapas externos

El mapa puede reutilizar los mismos tipos `TenantContext`, `AuditFields` y `SoftDeleteFields` que una entidad con derive. En el bloque de configuración, registra las políticas de la tabla:

```rust,ignore
b.has_tenant::<Tenant>()
    .has_audit::<Audit>()
    .has_soft_delete::<SoftDelete>();
```

Las columnas de política pertenecen a infraestructura. Por ejemplo, el modelo de dominio puede contener solo `id`, `name` y `active`. El mapa aporta las columnas de negocio y el contexto suministra el tenant y los valores de auditoría o borrado. El acceso a una tabla con tenant requiere un tenant activo. Las consultas ordinarias ocultan las filas borradas. `with_deleted()` y `only_deleted()` conservan el filtro de tenant. [Configuración compilada](../crates/sql-orm/tests/ui/support/employee_policy_map.rs)

Para migrar un contexto mixto, el binario exportador imprime `model_snapshot_json_from_source::<AppDb>()?`. Tanto la tabla mapeada como la declarada con derive aparecen en el JSON. La CLI utiliza ese snapshot mediante `migration add Nombre --snapshot-bin model_snapshot`. En dos representaciones equivalentes de una tabla, incluidas sus políticas, cambiar la estrategia de mapeo produce un diff vacío. [Prueba de equivalencia y escrituras](../crates/sql-orm/tests/external_policies.rs) · [Consumidor probado con la CLI](../.github/scripts/test-query-consumer.sh)

## Relaciones con navegaciones opcionales

En el mapeo externo propuesto, la clave foránea (FK) define el vínculo en la base de datos. Cada campo de navegación declara dónde puede materializar `include` una entidad o una colección. El dominio elige los recorridos que necesita.

### Solo la clave foránea

```rust,ignore
pub struct Employee {
    pub id: i64,
    pub department_id: i64,
}

pub struct Department {
    pub id: i64,
    pub active: bool,
}

// En EmployeeMap, con Department::id configurada como PK en DepartmentMap.
builder.belongs_to::<Department>()
    .foreign_key(Employee::department_id);
```

Con esos dos structs, una aplicación puede guardar el ID del departamento, filtrar por él y unir las tablas para una proyección. También puede usar el vínculo desde infraestructura como selector tipado en un predicado de existencia. MAP-010 propone compartir ese selector y su resolución por FK con los modelos que usan `#[derive(Entity)]`. En este ejemplo, `EmployeeMap::Department` identifica la relación declarada en el mapa. Si hay dos FK al mismo destino, el mapa debe permitir nombres distintos, por ejemplo `BillingDepartment` y `ShippingDepartment`.

```rust,ignore
let empleados = db.employees.query()
    .filter(Employee::department_id.eq(departamento.id))
    .all().await?;

let empleados_de_departamentos_activos = db.employees.query()
    .where_has(EmployeeMap::Department, Department::active.eq(true))?
    .all().await?;
```

La segunda consulta selecciona empleados cuyo **departamento** está activo. Ambas devuelven empleados con sus campos escalares. Solicitar `include(EmployeeMap::Department)` debe fallar en compilación: el vínculo permite construir el predicado, pero el struct carece de un campo para recibir el departamento.

### Elegir qué dirección se puede cargar

Las cuatro opciones parten de la misma declaración `belongs_to::<Department>().foreign_key(Employee::department_id)`.

| Campos de navegación en el dominio | Añadir a la configuración de la FK | Cargas disponibles |
| --- | --- | --- |
| Ninguno | Ningún modificador | Consultas por FK, joins y existencia. |
| Solo `Employee.department: Option<Department>` | `.navigation(Employee::Department)` | Desde empleados, `include(Employee::Department)`. |
| Solo `Department.employees: Vec<Employee>` | `.inverse_many(Department::Employees)` | Desde departamentos, `include(Department::Employees)`. |
| Ambos | Encadenar los dos modificadores | Cualquiera de las dos direcciones. |

Por ejemplo, para listar departamentos con su personal basta con **añadir la colección a Department**. En esta variante `Employee` conserva la definición anterior.

```rust,ignore
pub struct Department {
    pub id: i64,
    pub active: bool,
    pub employees: Vec<Employee>,
}

// En EmployeeMap
builder.belongs_to::<Department>()
    .foreign_key(Employee::department_id)
    .inverse_many(Department::Employees);

let departamentos = db.departments.query()
    .include(Department::Employees)
    .all().await?;
```

`Department::Employees` es el selector de infraestructura para la consulta. El resultado queda en `departamento.employees`. Cada salto de `then` requiere un campo de navegación en su propia dirección. Añadir o retirar la navegación inversa conserva la misma FK en el snapshot de migraciones.

La nulabilidad de la FK depende de `department_id`: `i64` hace obligatoria la referencia y `Option<i64>` la hace opcional. Un campo de navegación singular puede usar `Option<Department>` para representar qué se cargó incluso con una FK obligatoria. Para un vínculo uno a uno, el mapa debe declarar la unicidad de la FK y la migración debe reflejarla.

### Políticas y auditoría en ambos extremos

Cada mapa ya puede configurar las políticas de su propia tabla. Para las relaciones previstas en MAP-009 a MAP-011, el contrato de lectura debe aplicar las políticas en cada extremo. Consultar su departamento con `where_has` también debe respetar las políticas configuradas en el mapa de destino. Con un include singular, un departamento oculto deja la referencia vacía y conserva el empleado visible. Un departamento de catálogo global puede omitir la política de tenant. [Políticas actuales del ORM](entity-policies.md)

[Declaración del vínculo, consultas y materialización por dirección](tareas-mejoras-orm.md#map-009)

## Contrato y límites de implementación

- **Configuración y ejecución.** `EntityConfiguration<Model>` expresa las decisiones del usuario. La macro debe traducirlas a un contrato `EntityMapping` con un tipo asociado `Model`, acceso a `&'static EntityMetadata` y materialización desde `Row`. Los enlaces de escritura aportarán los valores de las columnas y la identidad para las rutas existentes de CRUD. Los metadatos se construyen una vez por mapa. La configuración no se vuelve a interpretar por fila.
- **Privacidad y coherencia.** Infraestructura implementa el contrato sobre su tipo local `EmployeeMap`. Infraestructura declara los símbolos de consulta en el trait de extensión de cada mapa. Para un campo privado, el dominio puede exponer un getter y un constructor o fábrica de reconstitución que valide sus invariantes. La configuración debe poder propagar ese error de materialización. La reflexión nativa no es una dependencia del diseño.
- **Alcance de la macro.** La macro conoce lo que declara el bloque y Rust comprueba los accesos generados. Un closure cualquiera no proporciona un árbol de expresión inspeccionable. Los campos públicos permiten una construcción directa si la inicialización está completa. Un modelo que exige inicializar estado adicional necesita su fábrica. Un alias de tipo debe aprovechar las conversiones ya presentes en el sistema de tipos.
- **Compatibilidad.** El derive actual conserva sus firmas y símbolos. Los dos modos comparten AST, parametrización, validación de tipos SQL, políticas, migraciones y ejecución. Una futura fuente de metadatos basada en reflexión podría satisfacer el mismo contrato. La primera entrega tampoco necesita una macro adicional de predicados al estilo LINQ.
- **Relaciones y unidad de trabajo.** Una relación externa apunta al mapa de destino y conserva origen, destino y cardinalidad. Los selectores de navegación materializable permiten usar `include` y `then` en las direcciones declaradas. La carga establece relaciones mediante los mecanismos declarados por el modelo. Para `Option`, `Vec` y escritura de grafos se reutilizan las capacidades REL conforme estén disponibles. [Diseño de relaciones y escritura](relaciones-y-escritura-de-grafos.md)

El primer recorrido de lectura está validado con crates de aplicación separados. El dominio compila de forma independiente, la consulta externa devuelve `Vec<Employee>` y el SQL parametrizado y los resultados coinciden con una entidad equivalente con derive. Las escrituras escalares, las políticas y la exportación del snapshot también están verificadas. Las fases siguientes cubren relaciones y seguimiento. [Fichas de implementación](tareas-mejoras-orm.md#map-001)
