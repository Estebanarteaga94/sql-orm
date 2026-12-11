# Tareas de corrección y composición de consultas

Fecha de revisión: 2026-10-17. Estas fichas definen entregables para agentes a
partir de la auditoría del código local `0.2.0-rc.2`. Su publicación no indica
que las correcciones estén implementadas. El comportamiento disponible se
consulta en [query-builder.md](query-builder.md) y
[aggregations.md](aggregations.md).

## Ejecución y seguimiento

P1 corrige consultas existentes; P2 amplía capacidades; P3 prepara diseños
posteriores. Cada agente debe tomar una ficha cuyos prerrequisitos estén
completados, reproducir su caso, añadir una regresión y aplicar el cambio mínimo.
Los contratos de cada ficha son objetivos pendientes. Conservar la separación:
AST en `query`, SQL parametrizado en `sqlserver`, ejecución en `tiberius` y API
pública en `sql-orm`; los errores de aplicaciones consumidoras quedan fuera del
ORM. Las evoluciones de tipos públicos deben incluir una decisión de
compatibilidad y migración antes de implementarse.

Los archivos locales `docs/instructions.md`, `docs/tasks.md`, `docs/context.md`
y `docs/worklog.md` están excluidos de Git. Cuando estén disponibles, seguir
sus instrucciones y usar `docs/tasks.md` como fuente única del estado de las
fichas: mover el ID de Pendientes a En Progreso y a Completadas solo con
validación. En un checkout nuevo, crear ese seguimiento local con las tres
secciones y enlazar estas fichas; no duplicar sus especificaciones. Registrar
resultados y limitaciones en el worklog local y en el resumen revisable del
cambio. Este documento conserva los contratos, no un segundo tablero de estado.

No cerrar una tarea con pruebas omitidas por falta de conexión ni publicar una
versión como parte de estas fichas. Los archivos compartidos del compilador,
AST y builder requieren ejecución secuencial o integración explícita; las
dependencias no aseguran que sea seguro editarlos simultáneamente.

## Validación común

- Añadir pruebas con el prefijo de la ficha (`qry001_`, etc.) y comprobar que el
  filtro ejecuta al menos un caso. Esos nombres son entregables nuevos.
- Ejecutar pruebas focalizadas del crate afectado, `cargo fmt --all --check` y
  `cargo check --workspace` después de cambios Rust.
- Cambios de API/AST necesitan fixtures `trybuild`, snapshots y, antes de
  integrar, los checks de `.github/workflows/ci.yml`: tests del workspace,
  clippy y auditoría de dependencias además de formato/compilación.
- Si la ficha exige SQL Server, usar fixtures de integración y una base de
  pruebas con `SQL_ORM_TEST_CONNECTION_STRING` inyectada por el entorno. No
  registrar credenciales. Confirmar que las consultas se ejecutaron; varios
  fixtures existentes se omiten cuando falta esa variable.
- Actualizar las guías y su tabla de capacidades únicamente cuando el nuevo
  comportamiento esté implementado y verificado. Registrar la evidencia y
  cualquier verificación pendiente en el cierre del cambio.

Ejemplos de comandos focalizados, ajustando el crate y prefijo a la ficha:

```sh
cargo test -p sql-orm-sqlserver qry001_
cargo test -p sql-orm qry001_
cargo test -p sql-orm --test trybuild
```

Los fixtures runtime existentes para ampliar son
`crates/sql-orm/tests/stage20_navigation_runtime.rs` y
`crates/sql-orm/tests/stage24_public_aggregations.rs`; soft-delete también
cuenta con `crates/sql-orm/tests/stage16_soft_delete_runtime.rs`. Para tenant,
ampliar la cobertura unitaria de `dbset_query.rs`/`context.rs` y añadir el caso
runtime que exige la ficha; no asumir que ya existe un fixture de integración.

## Secuencia recomendada

Las [fichas complementarias de mejora del ORM](tareas-mejoras-orm.md) cubren la fachada tipada, `query!`, `sql!`, verificación con SQL Server, persistencia y documentación. Sus dependencias reutilizan los IDs QRY de esta etapa.

QRY-001 a QRY-007 primero; después QRY-008 a QRY-010. QRY-011 y QRY-012
resuelven el caso original de orden con todos sus ítems. QRY-013 a QRY-016
completan la composición respetando dependencias. QRY-017 abre diseños futuros.

## QRY-001

**P1 · Comparaciones con nulos explícitos.**

- Dependencias: ninguna.
- Archivos: `crates/sql-orm-sqlserver/src/compiler.rs`, `crates/sql-orm/src/query_predicates.rs`, tests de ambos crates.
- Caso: una columna nullable con `.eq(None::<i64>)` se compila como `= @P1` con parámetro nulo.
- Entregable: normalizar `Eq`/`Ne` contra `SqlValue::Null` o `TypedNull` explícitos a `IS NULL`/`IS NOT NULL`, incluso con el literal a la izquierda. Mantener la semántica SQL de comparaciones entre columnas y de `Some(valor)`; no introducir igualdad nula global.
- Aceptación: `qry001_` cubre ambos tipos de null, ambos lados, dos literales nulos, `and`/`or`/`not` y parámetros posteriores sin saltos. En SQL Server, filas `[NULL, 7]` producen solo la fila nula con `eq(None)` y solo `7` con `ne(None)`.

## QRY-002

**P1 · Validar límites y aritmética de paginación.**

- Dependencias: ninguna.
- Archivos: `crates/sql-orm-query/src/pagination.rs`, `crates/sql-orm/src/page_request.rs`, `crates/sql-orm-sqlserver/src/compiler.rs`.
- Caso: `Pagination::new(0, u64::MAX)` emite `-1`; tamaño cero llega al SQL; el producto de página por tamaño puede desbordarse.
- Entregable: validación antes de ejecutar, conversiones comprobadas a `i64` y una ruta fallible para calcular páginas sin panic ni wrap. Conservar la convención actual de página 0/1 como primera página. Rechazar tamaño cero con error claro y documentar la ruta compatible para constructores existentes.
- Aceptación: `qry002_` prueba cero, `i64::MAX`, `i64::MAX + 1`, `u64::MAX` y overflow de multiplicación en debug/release; límites normales conservan SQL y parámetros. Ninguna entrada inválida produce parámetros negativos ni panic.

## QRY-003

**P1 · Aplicar políticas al alias real de la entidad raíz.**

- Dependencias: ninguna.
- Archivos: `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/context.rs`, tests de tenant y soft-delete.
- Caso: `query_with(SelectQuery::from_entity_as::<E>("root"))` combina un `FROM` con alias con filtros automáticos que referencian la tabla original.
- Entregable: validar que el `FROM` corresponde a la entidad `E` y usar su referencia efectiva para tenant/soft-delete en `query_with` y `with_select_query`. Rechazar cambios de tabla/schema incompatibles antes de SQL.
- Aceptación: `qry003_` cubre raíz normal/aliased, tenant ausente/incompatible, `with_deleted`, `only_deleted`, proyecciones y agregados. SQL Server con dos tenants devuelve solo las filas del tenant activo; un AST de otra entidad falla antes del driver.

## QRY-004

**P1 · Validar el alcance de tablas y alias.**

- Dependencias: QRY-003 para integrar la ruta pública con políticas.
- Archivos: `crates/sql-orm-sqlserver/src/compiler.rs`, `crates/sql-orm-query/src/expr.rs`, tests del compilador.
- Caso: una consulta de `Order` filtrada por `Other::id` se compila sin haber unido `Other`.
- Entregable: validar referencias en proyecciones, filtros, ordenamiento, agrupaciones, `HAVING` y cada `JOIN ON`; aceptar únicamente fuentes visibles y alias declarados. Preservar self-joins con alias diferentes. Preparar validación por ámbito para QRY-010.
- Aceptación: `qry004_` rechaza tabla ausente, alias inexistente y referencia a un join aún no visible en `ON`; acepta joins válidos y self-joins. Mensajes identifican la referencia inválida sin incluir valores de parámetros.

## QRY-005

**P1 · Limitar en SQL las operaciones `first`.**

- Dependencias: QRY-002.
- Archivos: `crates/sql-orm/src/dbset_query.rs`, AST de selección/agregación y `crates/sql-orm-sqlserver/src/compiler.rs`.
- Caso: `first()` y `first_as()` envían una consulta sin límite implícito.
- Entregable: un límite máximo de una fila en SQL para consulta simple, proyección, agrupación y `include` singular. Conservar filtros, joins, orden y offset existentes; una consulta sin orden puede elegir cualquier fila, sin inventar orden estable. Mantener `take/limit` actuales con requisito de orden hasta un cambio explícito de contrato.
- Aceptación: `qry005_` inspecciona SQL limitado con/sin orden y con página previa; SQL Server prueba conjuntos vacíos y múltiples filas. No implementar `include_many.first()` cortando las filas del join: corresponde a QRY-012.

## QRY-006

**P1 · Evitar materialización parcial silenciosa de entidades.**

- Dependencias: ninguna.
- Archivos: `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/query_projection.rs`, tests de proyecciones e includes.
- Caso: `.select(E::id).all()` conserva el tipo de entidad completa; un include posterior reemplaza la proyección anterior.
- Entregable: validar antes de I/O que `all/first` reciben todas las columnas persistidas requeridas de la raíz con aliases compatibles; rechazar proyecciones parciales o expresiones sustitutas con un mensaje que dirija a `all_as/first_as`. Evitar que `select(...).include(...)` descarte silenciosamente una proyección incompatible. Conservar proyecciones completas válidas.
- Aceptación: `qry006_` cubre campos requeridos y opcionales omitidos, columnas renombradas, entidad completa, DTO parcial válido y ambas rutas de include. Un campo opcional omitido tampoco debe simular una entidad completamente cargada. Documentar una futura separación por tipos sin romper la firma actual por accidente.

## QRY-007

**P1 · Validar tipos de operandos y aridad de funciones.**

- Dependencias: QRY-001 y QRY-004.
- Archivos: `crates/sql-orm-core/src/lib.rs`, `crates/sql-orm-query/src/expr.rs`, `crates/sql-orm/src/query_predicates.rs`, macros y compilador.
- Caso: `id_i64.eq("abc".to_owned())`, `amount_i64.contains("abc")` y `LOWER()` sin argumentos se aceptan.
- Entregable: propagar la metadata necesaria y validar operaciones conocidas antes del driver; texto solo para operaciones textuales, compatibilidad numérica explícita y número de argumentos válido para funciones allowlisted. Conservar el escape hatch de funciones explícitamente unsafe y describir sus límites.
- Aceptación: `qry007_` incluye incompatibilidades anteriores y casos válidos de columnas, aliases, nulos, numéricos y fechas. Registrar en el plan la estrategia de compatibilidad; si se introduce una columna con tipo de campo, hacerlo de manera aditiva con fixtures `trybuild` positivos/negativos y migración documentada, sin sustituir globalmente `EntityColumn<E>` en esta tarea.

## QRY-008

**P2 · Incorporar pertenencia a listas (`IN`/`NOT IN`).**

- Dependencias: QRY-001 y QRY-007.
- Archivos: `crates/sql-orm-query/src/predicate.rs`, `crates/sql-orm/src/query_predicates.rs`, compilador y fixtures públicos.
- Entregable: nodos de pertenencia y métodos públicos parametrizados; lista vacía se traduce a falso para `IN` y verdadero para `NOT IN`. Rechazar elementos nulos en el helper inicial con indicación de componer `is_null/is_not_null`, evitando una semántica accidental de `NOT IN (..., NULL)`.
- Aceptación: `qry008_` cubre listas vacías, un elemento, múltiples valores, tipos incompatibles y orden determinista de parámetros. Aplicar el límite de parámetros existente contando toda la consulta; no presentar múltiples cláusulas `OR IN` como solución al límite total. SQL Server verifica inclusión/exclusión y textos con comillas.

## QRY-009

**P2 · Agregar `DISTINCT` y conteo distinto explícito.**

- Dependencias: QRY-004 y QRY-007.
- Archivos: AST de selección/agregación, `crates/sql-orm/src/dbset_query.rs`, compilador y tests de agregados.
- Entregable: proyección `DISTINCT` y `COUNT(DISTINCT expresión)` con API explícita. Mantener `count()` como conteo de filas del join antes de paginar; preservar que agregados escalares y `exists/any` ignoran proyección/orden/paginación. Definir y validar combinaciones con `ORDER BY` antes de SQL.
- Aceptación: `qry009_` prueba dos raíces con tres dependientes totales: conteo de filas 3 y conteo de PK raíz distinta 2; cubrir nulos y conjunto vacío. Verificar `.take(...).count()` con el contrato conservado. Si se solicita contar una proyección distinta de varias columnas, implementar subconsulta soportada o rechazarla expresamente; no emitir sintaxis inválida de SQL Server.

## QRY-010

**P2 · Subconsultas correlacionadas y filtros de existencia.**

- Dependencias: QRY-003, QRY-004 y QRY-008.
- Archivos: AST de consultas/expresiones/predicados, builder, compilador y tests de navegación.
- Entregable: `EXISTS/NOT EXISTS` y `IN (subconsulta)` como predicados, con ámbitos de alias, parámetros compartidos y políticas de cada entidad. Añadir una ruta explícita para seleccionar raíces por existencia de hijos sin filtrar la colección que luego se carga.
- Aceptación: `qry010_` cubre correlación válida, referencia exterior inexistente, alias repetidos en ámbitos distintos y numeración global de parámetros. SQL Server verifica una orden con un ítem coincidente y otro no coincidente: la orden pasa el filtro de existencia y el include completo conserva ambos ítems visibles. No cambiar el significado SQL del `.filter(...)` actual sobre un alias unido.

## QRY-011

**P2 · Ejecutar `include_many(...).split_query()`.**

- Dependencias: QRY-003, QRY-004, QRY-008 y QRY-010.
- Archivos: `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/context.rs`, tests de navegación y tracking.
- Entregable: seleccionar raíces y cargar hijos por FK en lotes; ninguna consulta por raíz. Conservar tenant, soft-delete, orden de raíces y reutilización de snapshots trackeados. Distinguir filtro de raíces y filtro explícito de colección. Documentar consistencia entre consultas y comportamiento dentro de una transacción existente.
- Aceptación: `qry011_` verifica raíces sin hijos, varias raíces, claves duplicadas por joins, límites de parámetros por lote y cero raíces sin consulta de hijos. SQL Server verifica el grafo y el número de consultas; errores intermedios no dejan colecciones presentadas como completamente cargadas. PK/FK compuestas no soportadas deben fallar antes de ejecutar, con alcance documentado.

## QRY-012

**P2 · Primera raíz y paginación con colecciones completas.**

- Dependencias: QRY-002, QRY-005 y QRY-011.
- Archivos: builder y tests públicos/runtime de navegación.
- Entregable: `first()` y paginación de raíces en el constructor de colección usando una estrategia que cargue todos sus hijos. Registrar el contrato de estrategia: usar el loader seguro o devolver un error explícito para combinaciones todavía no implementadas; nunca limitar filas del join como sustituto de limitar raíces.
- Aceptación: `qry012_` cubre el caso `filter(Order::id.eq(id)).include_many::<OrderItem>("items")?.first().await?`: cero órdenes da `None`; una orden con tres ítems devuelve los tres. Con varias órdenes y página de tamaño 1 se conserva el orden y la colección completa, incluso al filtrar existencia por un hijo. Validar contra SQL Server.

## QRY-013

**P2 · Encadenar includes independientes.**

- Dependencias: QRY-011 y QRY-012.
- Archivos: builders de include, materializadores y tests de navegación/tracking.
- Entregable: permitir dos navegaciones independientes de la raíz, singular + colección y dos colecciones, con plan de carga explícito y aliases únicos. Preservar reutilización de snapshots y evitar productos cartesianos mediante la estrategia de carga. Registrar el diseño compatible antes de cambiar tipos públicos; includes anidados quedan en QRY-017.
- Aceptación: `qry013_` prueba orden con cliente, dos ítems y dos pagos: una raíz, un cliente, dos ítems y dos pagos, sin duplicados. Cubrir colección vacía, navegación opcional, tenant y filtros; SQL Server y fixtures públicos deben verificar la cadena completa.

### Contrato de composición de QRY-013

El primer include conserva su tipo público. Al añadir otro, el constructor pasa
a representar varias navegaciones independientes de la misma raíz. La consulta
selecciona las raíces una vez y carga cada relación en lotes de claves sobre la
misma conexión. Cada relación conserva sus políticas de visibilidad, filtro y
alias. Los filtros de raíz usan columnas de raíz, joins explícitos o
`where_has`. Las rutas y los aliases de carga deben ser únicos. Las relaciones
singulares ausentes quedan vacías y las colecciones ausentes se cargan vacías.

## QRY-014

**P2 · Ordenar por expresiones.**

- Dependencias: QRY-004 y QRY-007.
- Archivos: `crates/sql-orm-query/src/order.rs`, `crates/sql-orm/src/query_order.rs`, builder y compilador.
- Entregable: representar expresiones de ordenamiento, conservando los atajos `column.asc/desc`; aceptar multiplicación y funciones conocidas. Registrar una ruta compatible para el `OrderBy` público existente y mantener la validación de ámbitos.
- Aceptación: `qry014_` cubre `price * quantity`, `LOWER(name)`, varios criterios y expresiones con parámetros; verificar que los parámetros de `ORDER BY` y paginación mantienen orden estable. SQL Server debe devolver el orden esperado con valores distintos y desempate explícito por PK.

## QRY-015

**P2 · Componer filtros y joins después de agrupar.**

- Dependencias: QRY-003 y QRY-004.
- Archivos: `DbSetGroupedQuery` en `crates/sql-orm/src/dbset_query.rs`, AST de agregación y fixtures públicos.
- Entregable: exponer filtros de filas y joins en el constructor agrupado; `filter` compila a `WHERE` y `having` a `HAVING`. Conservar las políticas de raíz ya aplicadas y la regla actual de políticas explícitas en joins manuales. Documentar que entrar a `group_by` descarta proyección/orden/paginación previos y que la paginación de grupos se configura después.
- Aceptación: `qry015_` compara filtro/join antes y después de `group_by` con el mismo SQL efectivo y resultados; `HAVING` no se desplaza a `WHERE`. Cubrir tenant/soft-delete una sola vez, parámetros y página de grupos contra SQL Server.

## QRY-016

**P2 · Componer expresiones agregadas.**

- Dependencias: QRY-007, QRY-009 y QRY-015.
- Archivos: `crates/sql-orm-query/src/aggregate.rs`, builder, compilador y tests de agregados.
- Entregable: aritmética sobre agregados y comparación de agregados en `HAVING`, además de una proyección de varios agregados escalares sin `GROUP BY`. No convertir valores de negocio en fragmentos SQL.
- Aceptación: `qry016_` cubre `SUM(sales) - SUM(costs)`, `HAVING SUM(sales) > SUM(costs)` y DTO con count/sum en una consulta; rechazar agregados anidados inválidos y columnas no agrupadas. Probar nulos, conjunto vacío, tipos de resultado y división por cero con contrato explícito en SQL Server.

## QRY-017

**P3 · Diseñar extensiones restantes sin prometer soporte actual.**

- Dependencias: cerrar el bloque P1 y revisar resultados de P2 antes de priorizar.
- Archivos: sección 8 del plan maestro, `docs/tasks.md` y guías de consultas.
- Entregable: decisiones y tareas separadas para columnas con tipo de campo en compilación, includes anidados, `CASE`, CTE, ventanas y `UNION`. Para cada capacidad, aportar un caso consumidor, AST propuesto, compatibilidad, políticas y matriz de pruebas; solo abrir implementación de los casos priorizados. Los nombres nuevos deben marcarse como propuestas.
- Aceptación: cada extensión elegida queda dividida en entregables de AST, compilador, API y runtime; lo diferido sigue figurando como no disponible. Esta ficha no autoriza una reescritura conjunta de todas las extensiones.

[Diseño de las seis extensiones, prioridades propuestas y criterios de aceptación por capa](extensiones-consultas.md).
