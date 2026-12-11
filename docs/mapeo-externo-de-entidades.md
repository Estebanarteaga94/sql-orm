# Mapeo de entidades desde infraestructura

**MAP-001 a MAP-011 están implementadas.** Infraestructura puede definir un mapa externo, registrarlo como `MappedDbSet<EmployeeMap>` en el contexto y obtener empleados de dominio con `.first()` y `.all()`.

Para incorporar el mapeo entidad por entidad, sigue el ejemplo de un contexto mixto que conserva oficinas con derive y mapea departamentos y empleados desde infraestructura. Incluye el dominio independiente, un identificador privado, una relación con una sola navegación y la migración ejecutable. [Guía de adopción](../examples/external-mapping/README.md)

Para crear tu primer mapa desde cero, sigue la [guía de configuración de entidades y conexión](configuracion.md).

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

Hoy se puede aislar el dominio con un `EmployeeRow` local que derive `Entity` y un repositorio que lo convierta en `Employee`. Eso exige mantener dos representaciones. El mapeo externo permite registrar el tipo del dominio directamente mediante su configuración. Comparte con `#[derive(Entity)]` el constructor de consultas, el compilador SQL Server y el ejecutor.

| Componente actual | Qué se aprovecha y qué debe cambiar |
| --- | --- |
| [Contratos de core](../crates/sql-orm-core/src/lib.rs) | Ya existen `EntityMetadata`, `Row`, `Field<E, T>` y `Relation<E, J, C>`. El mapeo debe poder identificar la tabla, las columnas y el tipo devuelto aunque el modelo de dominio carezca de traits del ORM. |
| [Contexto](../crates/sql-orm/src/context.rs) y [derive](../crates/sql-orm-macros/src/lib.rs) | El contexto registra `DbSet<E>` y `MappedDbSet<M>`, comparte conexión y transacción e incluye los metadatos de ambos conjuntos. |
| [Constructor y materialización](../crates/sql-orm/src/dbset_query.rs) | En la ruta derivada `all()` devuelve `Vec<E>`. En la ruta externa el mapa describe el origen SQL y el resultado es `Vec<M::Model>`. |
| [Migraciones](../crates/sql-orm-migrate/src/snapshot.rs) y [tracking](../crates/sql-orm/src/tracking.rs) | El snapshot ya consume metadatos. El seguimiento distingue el tipo de mapa, la tabla y la clave persistida. |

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

El bloque admite llamadas directas al builder. Cada campo y cada nombre SQL se registra una sola vez. Las opciones de columna disponibles son `column_name`, `getter`, `is_identity`, `has_max_length`, `has_default` e `is_rowversion`. Los valores predeterminados admitidos por el atributo son literales booleanos, enteros sin signo explícito y cadenas. La configuración de metadatos se evalúa una vez por mapa.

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

El mapa dependiente declara la clave foránea (FK) una vez. El mapa de destino determina la tabla y la clave primaria (PK) referenciadas. Por ejemplo, estos modelos de dominio permiten asignar un departamento a un empleado y filtrar los empleados por departamento.

```rust,ignore
pub struct Employee {
    pub id: i64,
    pub department_id: i64,
}

pub struct Department {
    pub id: i64,
}

// Dentro de configure en EmployeeMap, tras registrar los campos escalares.
builder.belongs_to::<DepartmentMap>()
    .foreign_key(Employee::department_id);

// Consulta disponible con los símbolos del mapa en alcance.
let empleados = db.employees.query()
    .filter(Employee::department_id.eq(departamento.id))
    .all().await?;
```

La FK admite el tipo de la PK simple de destino o su variante opcional. Por ejemplo, con una PK de tipo `i64`, `department_id: Option<i64>` permite guardar un empleado sin departamento. Dos FK hacia el mismo mapa se distinguen por su columna local. El nombre SQL predeterminado es `fk_<tabla>_<columna>` y puede configurarse con `.name("fk_employee_billing_department")`.

### Elegir qué dirección se puede cargar

| Campo añadido al dominio | Modificador en la declaración de la FK |
| --- | --- |
| Ninguno | Basta con `.foreign_key(Employee::department_id)` |
| Solo `Employee.department: Option<Department>` | `.navigation(Employee::Department)` |
| Solo `Department.employees: Vec<Employee>` | `.inverse_many(Department::Employees)` |
| Ambos | Encadenar `.navigation(Employee::Department).inverse_many(Department::Employees)` |

Las cuatro formas producen el mismo snapshot con una sola FK. El mapa dependiente expone ambas direcciones declaradas mediante `EntityMapping::relationships()`. Los selectores de navegación en la configuración deben corresponder a campos accesibles con el tipo indicado. Para dos referencias singulares recursivas se admite también `Option<Box<T>>`.

Por ejemplo, si el dominio añade únicamente la colección `Department.employees`, la configuración completa de la relación queda así:

```rust,ignore
builder.belongs_to::<DepartmentMap>()
    .foreign_key(Employee::department_id)
    .inverse_many(Department::Employees);
```

Al leer los escalares, el materializador generado inicializa una navegación directa opcional en `None`. En el mapa principal se puede usar `factory` para construir el departamento con `employees: Vec::new()`. Para una relación uno a uno, `.unique()` genera el índice único sobre la FK. Si el principal tiene además una referencia singular al dependiente, se declara con `.inverse_one(Department::Employee)` junto a `.unique()`.

### Consultar por una FK sin navegación

La FK `department_id` genera el selector `EmployeeMap::Department` en el mapa externo. En un modelo con `#[derive(Entity)]` y una FK estructurada hacia `Department`, se usa `Employee::Department`. El nombre procede del campo local. Por ejemplo, `billing_department_id` y `shipping_department_id` generan `BillingDepartment` y `ShippingDepartment`. Si un símbolo ya existe, el derive conserva el existente y añade `Link` al nuevo selector de FK.

```rust,ignore
let activos = db.employees.query()
    .where_has(EmployeeMap::Department, Department::active.eq(true))?
    .all().await?;

let resumen = db.employees.query()
    .left_join_relation(EmployeeMap::Department.aliased("d"))?
    .select_as::<EmployeeSummary>((
        Employee::id.as_("id"),
        Department::id.aliased("d").as_("department_id"),
    ))
    .all().await?;
```

El ejemplo supone que `Department` tiene una propiedad escalar `active: bool` registrada y que el DTO declara `department_id: Option<i64>`. `where_missing` devuelve las raíces para las que ningún destino visible cumple el predicado, incluidas las que tienen FK nula. `inner_join_relation` exige una coincidencia visible. `left_join_relation` mantiene al empleado y devuelve `None` en la columna del departamento cuando falta esa coincidencia.

### Cargar las navegaciones del dominio

Con ambas direcciones declaradas, esta consulta devuelve departamentos con su colección de empleados. El segundo salto carga el departamento de cada empleado.

```rust,ignore
use infraestructura::mapeos::*;
use sql_orm::prelude::*;

let departamentos: Vec<Department> = db.departments.query()
    .include(Department::Employees.then(Employee::Department))
    .all().await?;
```

Cada selector identifica un campo del modelo y el mapa que lo materializa. Los traits que aportan los selectores se generan en el módulo donde se declara la FK. En este ejemplo, el import de `mapeos` los trae al alcance. Si prefieres imports explícitos, `EmployeeMapDepartmentDirectNavigation` aporta `Employee::Department` y `EmployeeMapDepartmentInverseNavigation` aporta `Department::Employees`. Si el dominio solo tiene `Department.employees`, puedes usar `include(Department::Employees)`. El compilador señala el salto a `Employee::Department` si falta esa navegación. El selector de FK `EmployeeMap::Department` sigue disponible para consultas de existencia.

El cargador por lotes comparte las claves de los padres. Para cargar una navegación directa con un join, usa `include(Employee::Department.joined())`. Los destinos que se cargan deben implementar `Clone`, ya que un mismo registro puede formar parte de varios padres. Una colección sin coincidencias queda vacía. Una referencia sin coincidencia visible queda en `None`, tanto para `Option<T>` como para `Option<Box<T>>`.

### Seguimiento y escritura de grafos externos

Usa `first_tracked()` cuando quieras editar los modelos cargados y persistirlos con `save_changes()`. Declara `writable` en los mapas que vas a editar, registra sus conjuntos en el contexto y usa modelos que implementen `Clone`. En este ejemplo un integrante tiene dos referencias a personas. Ambas pueden apuntar a la misma fila.

```rust,ignore
let mut equipo = db.teams.query()
    .include(Team::Members.then(Member::Lead))
    .include(Team::Members.then(Member::Reviewer))
    .first_tracked().await?.unwrap();

let integrante = &mut equipo.members[0];
if let Some(lider) = integrante.lead.as_mut() {
    lider.name = "Ana".into();
}
if let Some(revisor) = integrante.reviewer.as_mut() {
    revisor.office = 8;
}
db.save_changes().await?;
```

Si ambas rutas llegan a la misma persona, el contexto combina los cambios de nombre y oficina en un único `UPDATE`. Si editas el mismo campo con dos valores distintos, `save_changes()` devuelve un conflicto. Puedes reconciliar las dos copias y reintentar. Si registras un segundo mapa de personas para una tabla histórica, una fila con la misma clave tiene su propio seguimiento.

Para crear un equipo con integrantes nuevos, prepara el modelo con su colección y agrégalo al contexto. Una vez guardado, el handle contiene la clave generada del equipo y las claves de sus integrantes.

```rust,ignore
let equipo = db.teams.add_tracked(nuevo_equipo);
db.save_changes().await?;
let id = equipo.id;
```

El contexto inserta primero el padre y propaga su clave simple a la FK de los hijos. También puedes agregar hijos a una colección cargada o desvincularlos si su FK es opcional. Para reasignar una FK desde la navegación, el mapa generado necesita acceso de escritura al campo. Un getter por sí solo sirve para leer su valor. La operación inmediata `MappedDbSet::insert` escribe las columnas del modelo raíz. [Escenarios ejecutados en SQL Server](../crates/sql-orm/tests/mapped_tracking.rs)

### Políticas y auditoría en ambos extremos

Cada mapa ya puede configurar las políticas de su propia tabla. Los predicados de existencia aplican las políticas del destino dentro de la subconsulta. Los joins inferidos las aplican en la cláusula ON. En una carga singular, un departamento oculto deja la referencia vacía y conserva el empleado visible. Un departamento de catálogo global puede omitir la política de tenant. [Políticas actuales del ORM](entity-policies.md)

[Declaración del vínculo, consultas y materialización por dirección](tareas-mejoras-orm.md#map-009)

## Contrato y límites de implementación

- **Configuración y ejecución.** `EntityConfiguration<Model>` expresa las decisiones del usuario. La macro las traduce a un contrato `EntityMapping` con un tipo asociado `Model`, acceso a `&'static EntityMetadata` y materialización desde `Row`. Los mapas con `writable` aportan los valores de las columnas y la identidad para las rutas existentes de CRUD. Los metadatos se construyen una vez por mapa. La configuración no se vuelve a interpretar por fila.
- **Privacidad y coherencia.** Infraestructura implementa el contrato sobre su tipo local `EmployeeMap`. Infraestructura declara los símbolos de consulta en el trait de extensión de cada mapa. Para un campo privado, el dominio puede exponer un getter y un constructor o fábrica de reconstitución que valide sus invariantes. La configuración debe poder propagar ese error de materialización. La reflexión nativa no es una dependencia del diseño.
- **Alcance de la macro.** La macro conoce lo que declara el bloque y Rust comprueba los accesos generados. Un closure cualquiera no proporciona un árbol de expresión inspeccionable. Los campos públicos permiten una construcción directa si la inicialización está completa. Un modelo que exige inicializar estado adicional necesita su fábrica. Un alias de tipo debe aprovechar las conversiones ya presentes en el sistema de tipos.
- **Compatibilidad.** El derive actual conserva sus firmas y símbolos. Los dos modos comparten AST, parametrización, validación de tipos SQL, políticas, migraciones y ejecución. Una futura fuente de metadatos basada en reflexión podría satisfacer el mismo contrato. La primera entrega tampoco necesita una macro adicional de predicados al estilo LINQ.
- **Relaciones y unidad de trabajo.** Una relación externa apunta al mapa de destino y conserva origen, destino y cardinalidad. Los selectores de navegación materializable permiten usar `include` y `then` en las direcciones declaradas. La carga establece relaciones mediante los mecanismos declarados por el modelo. El contexto comparte la transacción y el orden de escritura entre conjuntos derivados y externos. [Diseño de relaciones y escritura](relaciones-y-escritura-de-grafos.md)

El primer recorrido de lectura está validado con crates de aplicación separados. El dominio compila de forma independiente, la consulta externa devuelve `Vec<Employee>` y el SQL parametrizado y los resultados coinciden con una entidad equivalente con derive. Las escrituras escalares, las políticas y la exportación del snapshot también están verificadas. MAP-008 reúne estos recorridos en una guía de adopción. [Fichas de implementación](tareas-mejoras-orm.md#map-001)
