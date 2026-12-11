# Mapeo de entidades desde infraestructura

**Estado: propuesta para Rust estable.** El objetivo es que una aplicación pueda consultar y guardar el mismo tipo que utiliza en su dominio, con una configuración de persistencia por entidad en infraestructura. El primer hito será consultar un `Employee` definido en otro crate. Las API de los ejemplos son el contrato que se quiere probar.

## Punto de partida

Hoy se puede aislar el dominio con un `EmployeeRow` local que derive `Entity` y un repositorio que lo convierta en `Employee`. Eso exige mantener dos representaciones. El mapeo externo ofrecería una segunda vía junto a `#[derive(Entity)]`. Ambos caminos deben producir los mismos metadatos y usar el mismo constructor, compilador SQL Server y ejecutor.

| Componente actual | Qué se aprovecha y qué debe cambiar |
| --- | --- |
| [Contratos de core](../crates/sql-orm-core/src/lib.rs) | Ya existen `EntityMetadata`, `Row`, `Field<E, T>` y `Relation<E, J, C>`. El mapeo debe poder identificar la tabla, las columnas y el tipo devuelto aunque el modelo de dominio carezca de traits del ORM. |
| [Contexto](../crates/sql-orm/src/context.rs) y [derive](../crates/sql-orm-macros/src/lib.rs) | El contexto reconoce `DbSet<E>` con `E: Entity`. Debe poder registrar además un conjunto por configuración, compartir conexión, transacción y políticas, e incluirlo en el modelo del contexto. |
| [Constructor y materialización](../crates/sql-orm/src/dbset_query.rs) | Hoy `all()` devuelve `Vec<E>`. En la ruta externa el origen SQL lo describe el mapeo y la fila se materializa como `M::Model`. |
| [Migraciones](../crates/sql-orm-migrate/src/snapshot.rs) y [tracking](../crates/sql-orm/src/tracking.rs) | El snapshot ya consume metadatos. El registro de seguimiento identifica tipos con `TypeId`; al admitir mapas externos también debe distinguir el mapeo y la clave persistida. |

## Experiencia propuesta

El crate de dominio compila por sí solo. El modelo puede exponer campos públicos o su propio constructor y métodos de acceso.

```rust
// dominio/src/employee.rs
pub struct Employee {
    pub id: i64,
    pub name: String,
    pub active: bool,
}
```

Infraestructura depende del dominio y del ORM. Se declara una configuración local por entidad. En esta propuesta el atributo se aplica **al bloque de configuración** para que la macro vea los campos registrados y genere los símbolos a partir de esa única declaración.

```rust,ignore
// infraestructura/src/employee_map.rs
use dominio::Employee;
use sql_orm::prelude::*;

pub struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("dbo");
        builder.has_key(Employee::id).is_identity();
        builder.property(Employee::name).has_max_length(180);
        builder.property(Employee::active).has_default(true);
    }
}
```

La macro lee los selectores escritos en el bloque y genera un trait de extensión local a infraestructura, por ejemplo `EmployeeFields`, que implementa para `Employee`. Las constantes de ese trait permiten usar `Employee::id`, `Employee::name` y `Employee::active` tanto al configurar como al consultar. El consumidor importa el trait en el módulo de consultas. El acceso al dato sigue siendo `empleado.id`. La expansión debe comprobar el campo con un acceso Rust y validar los operandos de consulta contra su tipo. Leer el token `name` no revela por sí solo el tipo de un campo externo. MAP-002 debe probar la estrategia de tipado y documentar si algún caso requiere una anotación explícita. Dos traits con un símbolo homónimo se pueden desambiguar con `<Employee as EmployeeFields>::id`.

```rust,ignore
// infraestructura/src/db.rs
use crate::employee_map::EmployeeFields;
#[derive(DbContext)]
pub struct AppDb {
    pub employees: MappedDbSet<EmployeeMap>,
}

let empleados: Vec<Employee> = db.employees.query()
    .filter(Employee::active.eq(true))
    .order_by(Employee::name.asc())
    .all().await?;
```

La consulta conserva `.query()`, los operadores tipados y `.all()`. El repositorio entrega modelos de dominio al resto de la aplicación. Un mismo contexto podrá usar `DbSet` para una entidad con derive y `MappedDbSet` para otra con configuración externa.

## Contrato y límites de implementación

- **Configuración y ejecución.** `EntityConfiguration<Model>` expresa las decisiones del usuario. La macro debe traducirlas a un contrato `EntityMapping` con un tipo asociado `Model`, acceso a `&'static EntityMetadata` y materialización desde `Row`. Los enlaces de escritura aportarán los valores de las columnas y la identidad para las rutas existentes de CRUD. Los metadatos se construyen una vez por mapa. La configuración no se vuelve a interpretar por fila.
- **Privacidad y coherencia.** Infraestructura implementa el contrato sobre su tipo local `EmployeeMap`. Infraestructura declara los símbolos de consulta en el trait de extensión de cada mapa. Para un campo privado, el dominio puede exponer un getter y un constructor o fábrica de reconstitución que valide sus invariantes. La configuración debe poder propagar ese error de materialización. La reflexión nativa no es una dependencia del diseño.
- **Alcance de la macro.** La macro conoce lo que declara el bloque y Rust comprueba los accesos generados. Un closure cualquiera no proporciona un árbol de expresión inspeccionable. Los campos públicos permiten una construcción directa si la inicialización está completa. Un modelo que exige inicializar estado adicional necesita su fábrica. Un alias de tipo debe aprovechar las conversiones ya presentes en el sistema de tipos.
- **Compatibilidad.** El derive actual conserva sus firmas y símbolos. Los dos modos comparten AST, parametrización, validación de tipos SQL, políticas, migraciones y ejecución. Una futura fuente de metadatos basada en reflexión podría satisfacer el mismo contrato. La primera entrega tampoco necesita una macro adicional de predicados al estilo LINQ.
- **Relaciones y unidad de trabajo.** Una relación externa apunta al mapa de destino y conserva origen, destino y cardinalidad. La constante generada en infraestructura debe funcionar con `include` y `then`. La carga establece relaciones mediante los mecanismos declarados por el modelo. Para `Option`, `Vec` y escritura de grafos se reutilizan las capacidades REL conforme estén disponibles. [Diseño de relaciones y escritura](relaciones-y-escritura-de-grafos.md)

El primer prototipo se acepta cuando **dos crates de aplicación separados** prueban que el dominio compila sin depender del ORM, la consulta externa devuelve `Vec<Employee>` y el SQL parametrizado y los resultados coinciden con una entidad equivalente con derive. Las fases siguientes añaden persistencia, migraciones, políticas, relaciones y seguimiento. [Fichas de implementación](tareas-mejoras-orm.md#map-001)
