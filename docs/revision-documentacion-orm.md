# Revisión de la documentación pública de `sql-orm`

Revisión del 8 de diciembre de 2026 sobre el commit `67d9924`, contrastado con la etiqueta `v0.2.0-rc.2`. DOC-001 corrigió los hallazgos 1 y 5. DOC-003 documentó las garantías y políticas de los hallazgos 3 y 4. DOC-002 completó el recorrido desde una base vacía del hallazgo 2. Las cinco observaciones siguientes describen el commit revisado. Para el comportamiento vigente, consulta el [quickstart](quickstart.md), las [garantías de lectura por versión](query-builder.md#read-guarantees-by-version) y la [guía de navegación](navigation.md).

## 1. Identificar la versión que ofrece cada capacidad

El README recomienda instalar `0.2.0-rc.2` y anuncia que `save_changes()` puede insertar un dependiente al modificar una relación rastreada. El changelog atribuye ese comportamiento a `0.2.0-rc.1`. Sin embargo, `git show v0.2.0-rc.2:README.md` identifica la persistencia de grafos como pendiente. La inserción de dependientes y la desvinculación de relaciones opcionales llegaron después de esa etiqueta, en `f9c06c0` y `451fe4a`. [README](../README.md#current-limits) · [Changelog](../CHANGELOG.md)

También difieren las indicaciones sobre transacciones. La política de seguridad presenta las transacciones con pool como bloqueadas y la guía de publicación todavía describe el estado de `0.1.0`. La guía de transacciones documenta cómo `pool-bb8` reserva una conexión física durante la transacción. [Política de seguridad](../SECURITY.md#current-limits) · [Guía de publicación](../RELEASE.md) · [Transacciones](transactions.md#pool-support)

**Criterio de cierre.** Cada capacidad que el README ofrece con la versión de instalación se puede localizar en su etiqueta. Los cambios posteriores figuran en `Unreleased`. Las guías de seguridad y publicación remiten al mismo contrato de transacciones.

## 2. Completar el primer recorrido desde una base vacía

El quickstart define `sales.customers` y pasa de la conexión al primer `insert` sin crear el esquema ni la tabla. Después elimina la fila antes de enseñar la consulta que permitiría recuperarla. En el README, el primer filtro utiliza `User::active`, aunque la definición anterior de `User` solo declara `id`, `email` y `name`. [Quickstart](quickstart.md) · [Modelo del README](../README.md#quick-example) · [Filtro del README](../README.md#query-builder)

**Criterio de cierre.** Desde un proyecto Rust nuevo y una base SQL Server vacía, el lector puede definir el modelo, generar y aplicar la migración, insertar una fila, recuperarla por su clave, actualizarla y eliminarla. La guía muestra el resultado esperado de la lectura y el código publicado se compila como parte de la validación. [Flujo de migraciones](migrations.md#recommended-flow)

## 3. Explicar qué garantiza el constructor de consultas

El README anuncia consultas tipadas. La guía especializada recoge tres detalles que afectan a consultas habituales y que conviene mostrar junto al primer ejemplo.

| Intención | Comportamiento del commit revisado |
| --- | --- |
| Buscar filas con un campo nulo | `is_null()` produce `IS NULL`. Con `.eq(None::<i64>)` se compara el campo con un parámetro nulo y se pierden las filas que se pretendía recuperar. |
| Limitar filas con `take(n)` | El compilador exige `ORDER BY` para emitir `OFFSET/FETCH`. Si varias filas empatan, añadir una clave única al orden permite elegirlas de forma determinista. |
| Recuperar una sola fila | `first()` devuelve una fila al consumidor, pero por sí solo deja el SQL sin límite. En una consulta simple, `order_by(...).take(1).first()` también limita el trabajo solicitado al servidor. |

**Criterio de cierre.** La introducción enlaza estos límites y muestra pares de expresiones Rust y SQL generado que el lector pueda contrastar con las pruebas del compilador. Los cambios de comportamiento propuestos continúan en las tareas de consultas. [Predicados](query-builder.md#predicates) · [Paginación](query-builder.md#pagination-and-limits) · [Primera fila](query-builder.md#first-row) · [Tareas de consultas](query-construction-tasks.md)

## 4. Mostrar dónde se aplican los filtros de tenant y borrado lógico

La guía de políticas describe el filtrado de la entidad raíz. Para saber qué ocurre con las entidades relacionadas o con SQL escrito a mano, el consumidor debe consultar también las guías de navegación y SQL manual. Para entidades que declaran la política correspondiente, estas son las reglas de lectura con visibilidad predeterminada.

| Ruta de lectura | Aplicación de los filtros |
| --- | --- |
| Consulta de la entidad raíz | El ORM incorpora los predicados de tenant y de borrado lógico a la consulta efectiva. |
| Relación cargada con `include` o `include_many` | El ORM incorpora los filtros de la entidad incluida al `ON` del join. Si se filtra la relacionada, la raíz se conserva y la navegación queda vacía. |
| Join manual | La raíz conserva sus políticas. El consumidor debe escribir los filtros aplicables a la entidad unida. |
| SQL manual con `raw<T>()` | El consumidor debe escribir los predicados de todas las entidades que intervienen. |

**Criterio de cierre.** La guía de políticas reúne esta matriz y muestra la misma relación mediante un include y un join manual, indicando qué predicados aporta el ORM y cuáles debe añadir el consumidor. [Políticas de entidad](entity-policies.md#tenant) · [Políticas en navegación](navigation.md#runtime-policies) · [SQL manual](raw-sql.md#tenant-and-soft-delete)

## 5. Aclarar cuándo se escriben los cambios

La auditoría de estabilidad afirma en un mismo párrafo que el runtime carece de seguimiento de cambios en relaciones y que admite varias mutaciones con clave foránea simple. Esto dificulta elegir entre CRUD directo, tracking explícito y carga de relaciones. [Auditoría de estabilidad](stability-audit.md#audit-result)

| Operación | Efecto observable |
| --- | --- |
| `DbSet::update(...).await` | Ejecuta la actualización en esa llamada. Si hay una transacción explícita, la confirmación depende del resultado de la transacción. |
| `find_tracked(...)`, modificar y llamar a `save_changes()` | La carga devuelve un valor rastreado. Un cambio efectivo en sus campos persistidos se escribe al guardar los cambios. |
| `include(...)` o `include_many(...)` | Carga la relación. La carga por sí sola no registra el grafo para guardar futuras modificaciones. En el commit revisado, mutaciones explícitas de relaciones rastreadas con claves simples sí permiten insertar un dependiente, mover su FK o retirar una relación opcional mediante `SET NULL`. |

**Criterio de cierre.** La guía de persistencia ilustra las tres rutas, indica cuándo se emite SQL y especifica a partir de qué versión se admite cada mutación. El texto de la auditoría coincide con esos límites. [API pública](api.md) · [Tracking y navegación](tracking-stability.md#navigation-interaction) · [Pruebas de persistencia de relaciones](../crates/sql-orm/tests/stage21_graph_runtime.rs)
