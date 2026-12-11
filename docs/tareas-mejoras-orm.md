# Tareas de mejora del ORM

Corte del 10 de diciembre de 2026 sobre `67d9924`. Las fichas amplían las [17 tareas de corrección y composición](query-construction-tasks.md). Cada ficha define un entregable independiente; su ejecución se sigue por ID en el tablero local `docs/tasks.md`. Las macros y los nuevos métodos son propuestas hasta superar su criterio de aceptación.

## Por dónde empezar

1. Iniciar QRY-001, QRY-002 y QRY-003 para corregir nulos, paginación y políticas. En paralelo se pueden preparar VAL-001, VAL-002, API-001 y las correcciones documentales DOC-001 a DOC-003.
2. Seguir las dependencias existentes hasta QRY-011, QRY-012 y QRY-013. El primer hito de usuario es conservar `first/all` y paginar raíces con colecciones completas. API-002 y API-003 añaden la entrada tipada sobre esa capacidad.
3. Completar rutas anidadas y reportes antes de cerrar la paridad de `query!`. La vía de `sql!` puede comenzar en SQL-001: analiza T-SQL literal y tiene su propia cadena de dependencias.
4. Las tareas P3 cubren ampliaciones posteriores. La validación offline de `sql!` funciona sin configurar una base en cada compilación. La integración en editor y la comprobación conectada se entregan por separado.

**Trazabilidad.** QRY-001–007 cubren corrección; QRY-008–010, conjuntos y existencia; QRY-011–013, carga y paginación; QRY-014–016, órdenes y agregados. QRY-017 conserva la decisión sobre extensiones como CTE, ventanas, `CASE` y `UNION`. Las fichas API implementan la fachada y las extensiones priorizadas sobre esos contratos. Las tareas DOC cubren los cinco hallazgos de revisión: versiones y tracking en DOC-001, primer recorrido en DOC-002, predicados y políticas en DOC-003.

**Evidencia de cierre.** Aplicar la [validación común](query-construction-tasks.md#validación-común). En la ficha local registrar comando y resultado del fixture público, snapshot o integración indicado, así como las limitaciones observadas. Un diseño se verifica documentalmente; una capacidad de runtime requiere el comportamiento ejecutado. P1 corresponde a corrección y bases de validación, P2 a ampliaciones funcionales y P3 a extensiones posteriores.

## Constructor fluido

### API-001

**P1 · Compatibilidad y contrato del constructor.**

La [matriz de compatibilidad y sus ejemplos](../crates/sql-orm/src/query_contract.md) también forman parte de la documentación Rust de `DbSetQuery`.

- Dependencias: ninguna.
- Entregable: Definir en `sql-orm` las formas entidad, grafo, DTO y grupo y sus terminales. Elegir una entrada aditiva para relaciones tipadas; conservar `.query()` y las firmas publicadas. Especificar qué se acumula, qué crea un ámbito y qué combinación devuelve error.
- Aceptación: Matriz de llamadas antes/después para `include`, `select`, `group_by`, `take` y `first`. Fixtures de un consumidor legado y ejemplos objetivo. Incluye proyección repetida, dos ventanas y página antes de agrupar; documenta la diferencia con el comportamiento legado de QRY-015.

### API-002

**P2 · Generar símbolos tipados de columnas y relaciones.**

- Dependencias: API-001, QRY-007, QRY-017.
- Entregable: Implementar en `core`, `macros` y la fachada la estrategia aditiva de símbolos con tipo de campo, origen, destino y cardinalidad. Admitir texto prestado cuando el campo lo permita. Reutilizar la metadata de `Entity`.
- Aceptación: `trybuild` acepta dos relaciones distintas al mismo destino y una comparación de texto con `&str`. Rechaza relación ajena, operador textual sobre un entero y tipos incompatibles. El consumidor legado sigue compilando.

### API-003

**P2 · Conservar terminales y filtros al incluir relaciones.**

- Dependencias: API-002, QRY-012, QRY-013.
- Entregable: Exponer sobre la fachada tipada la carga de varias relaciones ya implementada por QRY. Preservar filtros opcionales, orden, página, `first/all` y clonación de una base. Los conteos omiten joins exclusivos de carga; los joins explícitos conservan su cardinalidad.
- Aceptación: `filter → include → first` devuelve `None`, una raíz vacía o una raíz con doce hijos. `include → filter → paginate → all` conserva veinte raíces distintas, sus hijos y un desempate estable. Repetir la misma ruta no duplica cargas. Comparar filas, orden, conteos y número de sentencias en SQL Server.

### API-004

**P2 · Resolver rutas anidadas y joins por relación.**

- Dependencias: API-003, QRY-010, QRY-017.
- Entregable: Implementar descriptores de ruta en la fachada y su carga por nivel. Integrar `where_has`, joins por navegación, alias de autojoin y políticas por destino; preservar las reglas de joins manuales.
- Aceptación: Una consulta filtra padres por existencia y carga todos sus hijos visibles, el destino opcional del segundo nivel y una colección hermana. Cubrir dos tenants, fila oculta, ausencia de nietos, conexión transaccional, deduplicación de rutas y fallo de lote sin devolver un grafo parcial.

### API-005

**P2 · Exponer proyecciones y agregados componibles.**

- Dependencias: API-002, QRY-006, QRY-014, QRY-015, QRY-016.
- Entregable: Conectar la selección de DTO, funciones tipadas, alias y expresiones agregadas reutilizables con `all/first`. Conservar el ámbito de `WHERE` y `HAVING`, tipos SQL y nulabilidad. Diagnosticar combinaciones que borrarían filtros, selección o ventana.
- Aceptación: Un DTO de `LEFT JOIN` admite un destino ausente. Un reporte reutiliza la misma suma en selección y orden, filtra antes de agrupar aunque `filter` aparezca después, y pagina grupos. Grafo más DTO en ambos órdenes, alias duplicado y columna sin agrupar fallan antes del driver.

## Macros de consulta

### MAC-001

**P2 · Implementar el núcleo diferido de `query!`.**

- Dependencias: API-002, API-003.
- Entregable: En `sql-orm-macros`, analizar raíz, filtros, includes, parámetros y orden/página. Expandir a la fachada con spans de origen y reexportar desde `sql-orm`. Permitir filtros previos y terminales Rust posteriores.
- Aceptación: Macro y cadena producen igual tipo, SQL y parámetros para clave simple y página. Un argumento con efectos se evalúa una vez por aparición. Compila con dependencia renombrada y desde otro crate; un campo inexistente identifica el token.

### MAC-002

**P2 · Ampliar `query!` a relaciones, DTO y reportes.**

- Dependencias: MAC-001, API-004, API-005.
- Entregable: Añadir `exists`, includes anidados, aliases de joins, `select`, `distinct`, `group by` y `having` mediante el mismo plan fluido.
- Aceptación: Pares de fixtures comparan resultados, orden de parámetros y lecturas por lote para consulta con existencia, DTO con join externo y reporte agrupado. Alias fuera de ámbito, dos ventanas y proyección incompatible producen diagnósticos localizados.

## T-SQL literal comprobado en compilación

### SQL-001

**P2 · Definir y analizar el subconjunto inicial de T-SQL.**

- Dependencias: ninguna.
- Entregable: Elegir con un corpus reproducible un analizador del dialecto y delimitar el primer corte a una lectura `SELECT` estática. Compartir con `raw_sql` las reglas de parámetros `@Pn`; conservar el texto y los rangos de bytes para el diagnóstico.
- Aceptación: Fixtures de SELECT, alias, joins soportados, comentarios, identificadores entre corchetes, cadenas con comillas y parámetros repetidos. Rechazar sintaxis incorrecta, aridad incorrecta y construcciones fuera del subconjunto con mensajes distintos. Verificar que los contratos de `raw()` existentes se conservan.

### SQL-002

**P2 · Resolver tablas, columnas y alias contra un snapshot offline.**

- Dependencias: SQL-001.
- Entregable: Usar el `ModelSnapshot` versionado indicado por el consumidor. Definir resolución de esquema, alias, columnas ambiguas, tipos y nulabilidad del subconjunto. Registrar versión/huella del catálogo y dependencia de compilación sobre el archivo.
- Aceptación: Desde un proyecto consumidor sin conexión, aceptar SQL válido; señalar tabla/columna desconocida y referencia ambigua. Cambiar solo el snapshot obliga a revalidar. Probar esquema no predeterminado y distinguir objeto externo no catalogado de error sintáctico.

### SQL-003

**P2 · Exponer `sql!` y sus diagnósticos en Rust estable.**

- Dependencias: SQL-002.
- Entregable: Implementar la macro para un literal y argumentos Rust. Generar el enlace de parámetros y ejecución reutilizando el camino de SQL manual. Documentar mapeo de salida a `FromRow` y alcance de comprobación de tipos. El texto sigue el contrato explícito de políticas de raw SQL.
- Aceptación: `cargo check` pasa para una consulta válida sin conexión y falla con una columna mal escrita o un parámetro faltante. `trybuild` verifica literal, línea/columna SQL y fragmento con indicador, incluyendo multilínea, escapes y Unicode. Probar resultado y parámetros contra SQL Server y aceptación de un literal raw de Rust.

### SQL-004

**P3 · Validar metadatos externos con SQL Server de forma opcional.**

- Dependencias: SQL-003.
- Entregable: Añadir a la CLI una comprobación explícita para vistas y objetos externos al snapshot mediante descripción de resultados; definir cómo versionar/refrescar la metadata y cómo informar SQL no describible.
- Aceptación: Una vista válida y otra con forma cambiada producen resultados distinguibles. La compilación offline usa la metadata guardada. Sin conexión se obtiene un diagnóstico en el comando que la requiere; consultas, tokens y credenciales sensibles quedan fuera del informe.

Implementado en la CLI con `catalog describe` y `catalog check`. La integración describe una vista en SQL Server, valida el catálogo guardado, detecta un cambio de tipo y comprueba el diagnóstico al desaparecer el objeto. [Uso y actualización del catálogo](raw-sql.md#external-view-and-table-catalogs) · [Prueba de integración](../crates/sql-orm-cli/tests/external_catalog.rs)

### SQL-005

**P3 · Resaltar el rango exacto del error en el editor.**

- Dependencias: SQL-003.
- Entregable: Exponer los diagnósticos del analizador a una integración de editor mediante rangos de fuente. En Rust estable el mensaje de compilación señala el literal y muestra el fragmento SQL; el editor traduce el rango interno.
- Aceptación: Una prueba de integración marca solo la columna errónea en un literal normal, raw y multilínea. Cubrir escapes, caracteres multibyte, coordenadas del protocolo y desaparición del diagnóstico al corregir el texto.

Implementado con un adaptador de `cargo check` para rust-analyzer. La prueba abre un consumidor externo, verifica los rangos UTF-16 publicados por el servidor y corrige las cuatro consultas en la misma sesión. [Configuración](raw-sql.md#highlight-sql-errors-in-the-editor) · [Prueba LSP](../.github/scripts/test-sql-editor.py)

## Verificación y operación

### VAL-001

**P1 · Ejecutar integración real con SQL Server en CI.**

- Dependencias: ninguna.
- Entregable: Preparar una base efímera en el workflow, ejecutar casos de CRUD, transacciones, aislamiento por tenant y relaciones y exigir evidencia de conexión y pruebas ejecutadas. Mantener los checks rápidos del workspace.
- Aceptación: El trabajo falla si falta la conexión o no corre ningún caso real. Con la base disponible verifica commit/rollback y filas de dos tenants. Deja un resumen reproducible, sin credenciales; los flujos con `pool-bb8` prueban la feature activa.

Completada. GitHub Actions ejecutó los 32 casos de integración contra SQL Server Developer, incluidos los recorridos de transacciones y aislamiento. [Registro del trabajo](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48717199501/job/149754544276)

### VAL-002

**P1 · Aplicar el límite de filas del include durante la lectura.**

- Dependencias: ninguna.
- Entregable: En Tiberius y `DbSetQueryIncludeMany`, contar filas durante la lectura y abortar al observar límite + 1 sin materializar todo el join. Definir cierre/drenaje del stream para reutilización segura de la conexión.
- Aceptación: Probar exactamente N y N+1 con un contador de filas materializadas, error sin grafo parcial y una consulta posterior en la misma conexión. La ruta explícita sin límite conserva su contrato.

### VAL-003

**P2 · Inspeccionar SQL, políticas y plan de carga sin ejecutar.**

- Dependencias: QRY-003, QRY-011.
- Entregable: Exponer desde la fachada una vista del plan efectivo. Mostrar SQL parametrizado, tipos y fases de carga; identificar los lotes dependientes de claves todavía desconocidas. Reutilizar compilador y planificador.
- Aceptación: Inspeccionar una raíz con alias y colección no hace E/S. Snapshot con predicados de tenant/borrado lógico y forma de lotes; al ejecutar, contrastar plantillas y sentencias observadas sin registrar valores sensibles.

### VAL-004

**P2 · Certificar el recorrido completo de consultas.**

- Dependencias: API-004, API-005, MAC-002, VAL-001, VAL-003.
- Entregable: Integrar en CI el caso de existencia de un hijo, página de raíces, dos rutas de carga y políticas, junto con el reporte por grupos. Compartir datos de prueba para las formas fluida y macro.
- Aceptación: Contra SQL Server comprobar páginas sin pérdidas, todos los hijos visibles, cero consultas de hijos para página vacía, límites de parámetros y conteo de lecturas por lote al aumentar el número de padres. Comparar los resultados con SQL de referencia.

La [prueba de certificación](../crates/sql-orm/tests/stage20/nested_paths.rs) ejecuta ambas API sobre las mismas órdenes, líneas y pagos. Compara las identidades y colecciones de cada página con un `JOIN` y un `EXISTS` escritos en SQL, y los totales por orden con un `GROUP BY` independiente. Hay datos de otro tenant y filas con borrado lógico tanto en las raíces como en los hijos. La página vacía ejecuta una lectura. Con capacidad para dos claves por lote, cargar pagos de 1, 2, 3 y 5 órdenes requiere respectivamente 1, 1, 2 y 3 lecturas de hijos.

El [script de integración](../.github/scripts/test-sqlserver.sh) ejecuta el caso por su nombre exacto, `val004_certifies_policy_scoped_graphs_and_groups`. Verificado localmente con SQL Server Developer 2022. La ejecución alojada pasó el mismo caso. [Registro de GitHub Actions](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48717199501/job/149754544276)

## Persistencia con claves compuestas

### PK-001

**P3 · Implementar claves compuestas en CRUD.**

- Dependencias: ninguna.
- Entregable: Partir del [diseño de claves compuestas](tracking-unit-of-work.md#composite-primary-key-design). Representar explícitamente la clave ordenada y completar find/insert/update/delete con todos sus componentes y políticas.
- Aceptación: Dos filas con el primer componente igual se leen y modifican por separado. Probar clave incompleta, tipos erróneos, aislamiento por tenant, concurrencia y compatibilidad con clave simple.

Implementado en `DbSet` con componentes por nombre y parámetros ordenados por metadatos. La prueba en SQL Server cubre inserción, actualización con rowversion, borrado, claves inválidas y aislamiento por tenant. [API](api.md#composite-keys-in-dbset-crud) · [Prueba de integración](../crates/sql-orm/tests/composite_crud.rs)

### PK-002

**P3 · Integrar claves compuestas con Active Record y tracking.**

- Dependencias: PK-001.
- Entregable: Propagar la identidad completa a Active Record, registro de identidades, reconciliación y `save_changes`. Documentar los límites restantes para FK compuestas en grafos.
- Aceptación: Dos identidades que comparten un componente conservan snapshots independientes. Una identidad duplicada respeta las reglas existentes. Probar rollback y conflicto de concurrencia; rutas de grafo aún no soportadas fallan antes de E/S.

PK-002 verificada localmente en SQL Server Developer. Los casos cubren claves asignadas y generadas, aislamiento entre snapshots, claves duplicadas, cambios de identidad rechazados y reintento tras rollback de una unidad de trabajo con conflicto de rowversion. Las mutaciones de relaciones con PK o FK compuesta se rechazan antes de abrir la transacción. [Uso y límites](api.md#composite-keys-in-dbset-crud) · [Pruebas SQL Server](../crates/sql-orm/tests/composite_crud.rs)

## Documentación de adopción

La [renovación integral de la guía pública](plan-guia-orm.md) se sigue en DOC-006 a DOC-022. Incluye inventario de la API, menú, capítulos, validación automática y mantenimiento por versión.

### DOC-001

**P1 · Corregir el historial y las garantías de persistencia.**

- Dependencias: ninguna.
- Entregable: Contrastar tags y commits para corregir el changelog, README, seguridad y release. Explicar con tres casos cuándo escribe CRUD directo, cuándo escribe `save_changes` y qué registra un include.
- Aceptación: La capacidad indicada para cada versión tiene referencia verificable. Las guías coinciden sobre pool, tracking y downgrade; las mejoras posteriores a la etiqueta se identifican en `Unreleased`.

### DOC-002

**P1 · Hacer ejecutable el quickstart desde una base vacía.**

- Dependencias: ninguna.
- Entregable: Usar un modelo coherente de principio a fin, una migración y la misma consulta en README, guía y fixture del consumidor. Recuperar la fila antes de eliminarla.
- Aceptación: Con un proyecto nuevo se genera y aplica el esquema, se inserta, recupera, actualiza y elimina una fila. Registrar comando, versión y resultado; la prueba de compilación usa el código publicado.

### DOC-003

**P1 · Publicar garantías de consultas y matriz de políticas.**

- Dependencias: ninguna.
- Entregable: Ilustrar nulos, orden/límite y primera fila con Rust y SQL efectivo. Documentar por separado raíz, navegación incluida, join manual y raw SQL en una tabla con un caso de tenant y borrado lógico.
- Aceptación: Cada ejemplo remite a una prueba de comportamiento de la versión documentada. Mostrar el filtro del destino en `ON`, la raíz preservada y qué predicados escribe el consumidor en join manual y raw SQL.

## Relaciones nativas y escritura de grafos

[Diseño y ejemplos para crear y editar una orden](relaciones-y-escritura-de-grafos.md). Las siguientes fichas están pendientes.

### REL-001

**P1 · Mapear navegaciones Option y Vec en el derive.**

- Requiere API-002.
- Inferir el destino y la cardinalidad en campos anotados. Generar un único descriptor para la constante y fields(). Una columna Option sin atributo de navegación conserva su mapeo escalar.
- Criterio de aceptación. trybuild compila belongs_to y has_one con Option, has_many con Vec, dos FK al mismo destino y modelos con wrappers. Rechaza una colección en belongs_to y una FK incompatible señalando el campo.

Implementada en el derive. La prueba de compilación cubre referencias nativas, colecciones, wrappers y dos FK al mismo destino. Los casos negativos comprueban el diagnóstico en el campo y en la FK. [Modelo de ejemplo](../crates/sql-orm/tests/ui/entity_native_navigation.rs) · [Guía de navegación](navigation.md#native-navigation-fields)

### REL-002

**P2 · Cargar relaciones nativas desde el constructor existente.**

- Requiere REL-001, API-004.
- Extender los setters generados y la materialización compartida para referencias y colecciones nativas.
- Criterio de aceptación. En SQL Server comparar filas y planes con wrappers para include directo, joined y tres saltos de then. Cubrir destino ausente, colección vacía, páginas con hijos completos y filtro de tenant.

Verificada localmente contra SQL Server Developer 2022 en el caso de CI `val004_certifies_policy_scoped_graphs_and_groups`. Los dos modelos comparten transacción, tablas y políticas. Se comparan planes, sentencias ejecutadas y valores, incluyendo dos tenants, borrado lógico, páginas con 12 o cero líneas y tres llamadas a `then`. [Prueba de paridad](../crates/sql-orm/tests/stage20/native_paths.rs)

### REL-003

**P1 · Planificar la escritura de padres e hijos con claves generadas.**

- Requiere Seguimiento actual de relaciones con FK simple.
- Ampliar el planificador existente para entradas de grafo y reutilizar el CRUD de cada entidad. Propagar claves tras cada inserción y reconciliar identidades solo tras el éxito de la unidad de trabajo.
- Criterio de aceptación. Validar orden y propagación con clave identity, hijo repetido y FK contradictorias. Comprobar rollback, políticas de tenant y auditoría y transacción ambiente sin commit prematuro.

Implementada y probada sobre SQL Server Developer 2022 con registros explícitos. Se verificaron claves generadas, hijo repetido, dos padres en conflicto, FK contradictoria, tenant, auditoría, rollback externo y reintento. [Prueba de integración](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-004

**P2 · Registrar una orden nueva con sus líneas en add_tracked.**

- Requiere REL-001, REL-003.
- Reconocer líneas nuevas en una raíz Added y enviarlas al plan común durante save_changes. Distinguir referencias existentes de dependientes nuevos.
- Criterio de aceptación. Registrar solo la orden con cero o dos líneas. Comprobar IDs y FK después del guardado, cliente existente intacto y cero escrituras en un segundo guardado.

Implementada en el flujo de registro de la raíz y guardado diferido. SQL Server Developer 2022 verifica las claves en memoria y en las filas, el cliente existente, el segundo guardado y el reintento tras rollback. [Prueba de integración](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-005

**P2 · Editar grafos cargados con seguimiento.**

- Requiere REL-002, REL-003.
- Ofrecer first_tracked sobre consultas con include. Conservar identidades y valores originales por ruta para detectar altas y modificaciones en Option y Vec y reconciliarlas con las mutaciones explícitas de los wrappers.
- Criterio de aceptación. Cargar dos de diez líneas, editar una y añadir otra. Verificar un UPDATE, un INSERT y las ocho restantes intactas. Cubrir reordenamiento, navegación omitida, cambio de referencia, desvinculación opcional, FK obligatoria, borrado explícito y conflicto de rowversion.

Implementada y validada con SQL Server Developer 2022. El caso REL-005 compara datos y rowversion de las diez filas iniciales, comprueba el rollback y el reintento, y cubre referencias anidadas, rutas omitidas, claves opcionales y obligatorias, borrado explícito y operaciones de wrappers. [Prueba de integración](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-006

**P2 · Insertar la orden y sus líneas con DbSet::insert.**

- Requiere REL-001, REL-003.
- Definir el mapeo de NewOrder y NewLine sobre las relaciones declaradas. Ejecutar inmediatamente el plan y devolver el grafo materializado con claves y valores generados por el servidor.
- Criterio de aceptación. El consumidor llama una vez a insert sin suministrar order_id en NewLine. Verificar listas vacías y múltiples, entrada plana previa y error al insertar la segunda línea sin filas parciales.

Implementada con `#[orm(relation = Order::Lines)]` en la entrada. La prueba de SQL Server verifica una colección vacía, dos líneas, tres niveles de inserción, una raíz con valores predeterminados, IDs y rowversion, políticas de tenant y auditoría, y rollback con conexión directa y pool. [Prueba de integración](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-007

**P2 · Validar y publicar ejemplos de lectura y escritura de grafos.**

- Requiere REL-004, REL-005, REL-006.
- Compilar ejemplos de consumidor y documentar el alcance efectivo de ambas rutas de escritura junto con la carga filtrada y las operaciones explícitas de eliminación.
- Criterio de aceptación. Ejecutar en SQL Server creación inmediata y diferida, edición, fallo intermedio, reintento tras rollback confirmado y rollback externo. Contrastar filas persistidas, identidades devueltas y estado del tracker. Ejecutar regresiones de wrappers y CRUD plano.

Validada localmente en SQL Server Developer 2022. La suite ejecuta el ejemplo de consumidor, los casos de rollback y reintento, cuatro regresiones de navegación explícita y el CRUD plano. [Cómo ejecutar el ejemplo y la suite](relaciones-y-escritura-de-grafos.md#ejemplo-ejecutable)

## Ergonomía de los métodos de relación

REL-008, REL-009 y REL-010 están implementadas y verificadas localmente. La [referencia de relaciones](relationships.md) describe la API disponible hoy.

### REL-008

**P2 · Unificar los joins inferidos bajo `inner_join_relation` y `left_join_relation`.**

- **Punto de partida.** MAP-010 ya implementó los joins por FK estructurada y la API de rutas también acepta navegaciones. Revisar las variantes `try_inner_join_navigation` y `try_left_join_navigation` para consolidar el comportamiento y documentar un único par recomendado.
- **Entregable.** Usar el mismo mecanismo de resolución de columnas, alias y políticas donde los contratos sean equivalentes. Conservar los joins con predicado manual. Mantener la propagación de errores con `?` en los builders que devuelven `Result` y los errores diferidos hasta el terminal en `ComposedQuery`. Comprobar las diferencias de visibilidad y SQL de las llamadas existentes antes de delegarlas o deprecarlas.
- **Aceptación.** Un reporte que parte de una FK sin navegación sigue compilando y devuelve las mismas filas al añadir el campo de navegación. Probar el selector público en ambas definiciones, incluidas las colisiones entre el nombre de la FK y el de la navegación. Comparar SQL, parámetros y DTO para `INNER` y `LEFT`, en entidades derivadas y mapas externos. Cubrir dos FK al mismo destino con alias, FK nula, destino oculto por políticas y composición después de `include`. Un `LEFT JOIN` conserva la raíz cuando el destino queda oculto. Reutilizar el [fixture de paridad](../crates/sql-orm/tests/foreign_key_queries.rs).

Implementada. Los dos builders comparten la resolución de los joins de compatibilidad. Los joins recomendados mantienen las políticas de destino; la [prueba de paridad](../crates/sql-orm/tests/foreign_key_queries.rs) compara consultas, parámetros y resultados con y sin navegación, en ambos modos de mapeo.

### REL-009

**P2 · Cargar una colección desde `db.entry(&mut entidad).load(relación)`.**

- **Punto de partida.** `DbSet::load_collection` y `load_collection_tracked` ya resuelven la carga explícita de colecciones con clave simple. La segunda ruta conserva el estado del handle y reutiliza las identidades del contexto. [Implementación actual](../crates/sql-orm/src/context.rs)
- **Entregable.** Exponer la misma llamada para una entidad derivada ordinaria y para un `Tracked<T>`, conservando la semántica de cada ruta. Resolver el conjunto desde el contexto y reutilizar el cargador existente. Precisar la selección de mapa antes de ampliar la API a modelos externos: dos mapas pueden compartir el mismo tipo de dominio y clave.
- **Aceptación.** Compilar `db.entry(&mut order).load(Order::Lines).await?` tanto para una orden obtenida con `find` como con `find_tracked`. Crear la entrada no ejecuta SQL. La carga devuelve únicamente hijos visibles y representa la colección vacía. Cargar una orden sin cambios conserva el estado `Unchanged` y un `save_changes()` inmediato produce cero escrituras. Verificar que la carga respeta las ediciones de un hijo ya seguido y la transacción activa. Rechazar en compilación una relación de otra raíz o una FK sin navegación. La primera entrega cubre colecciones con clave simple.

Implementada para `DbSet` derivado. `entry` toma prestados el modelo y su conjunto; ambos tipos de handle pasan por el mismo cargador de colecciones. En SQL Server se verificaron la transacción activa, la visibilidad del tenant, la colección vacía y las ediciones pendientes del hijo. [Prueba de carga](../crates/sql-orm/tests/stage20/nested_paths.rs)

### REL-010

**P2 · Documentar la migración y certificar el uso desde una aplicación.**

- **Dependencias.** REL-008 y REL-009.
- **Entregable.** Actualizar `relationships.md` y los ejemplos del README con las firmas entregadas. Añadir una tabla de equivalencias para los dos joins de navegación y los dos cargadores explícitos. Registrar la compatibilidad o deprecación acordada en el changelog. Mantener `include`, `then`, `where_has` y `where_missing` como entradas para cargar o filtrar; explicar `joined`, `aliased` y los límites de filas junto al caso que los necesita.
- **Aceptación.** Compilar los ejemplos a través de la API pública. Un consumidor debe poder filtrar por una relación sin navegación, proyectar un reporte con un join y cargar una colección sobre una entidad ya obtenida. Ejecutar las regresiones de las llamadas previamente soportadas y los escenarios SQL Server de las dos fichas antes de presentar la nueva sintaxis como disponible.

Completada. El consumidor externo compila el [ejemplo público](../crates/sql-orm/tests/ui/relationship_methods_valid.rs) y trybuild rechaza los dos descriptores incompatibles. Los 32 escenarios de la suite SQL Server pasaron localmente. [Migración de métodos](relationships.md#migrating-existing-calls)

## Reajuste de navegación y documentación

Estas fichas cubren el reajuste de la API de navegación del ORM. La [guía de navegación](navigation.md) recoge el uso actual. REL-008 a REL-010 ya cubren los joins inferidos y la carga explícita mediante `entry`.

REL-011–014 y DOC-004–005 verificadas localmente. Los [escenarios de órdenes](../crates/sql-orm/tests/stage20/nested_paths.rs) cubren existencia, ausencia, filtros reordenados, grupos y errores antes de SQL. El [fixture de mapas externos](../crates/sql-orm/tests/external_relationships.rs) compara el plan y los valores de parámetros con la ruta de compatibilidad. Los métodos y ejemplos corresponden a Unreleased.

### REL-011

**P2 · Unificar existencia y ausencia para relaciones directas y rutas anidadas.**

- **Dependencias.** REL-008 y MAP-010.
- **Entregable.** Permitir que `where_has` y `where_missing` reciban una FK tipada, una navegación o una ruta de consulta con `then`. Compartir la construcción de la subconsulta correlacionada. Conservar las llamadas existentes a `where_has_relation`, `where_has_path` y los filtros directos, incluidos alias y predicados ya admitidos.
- **Aceptación.** Compilar consumidores con derive y mapa externo. En SQL Server, comparar filas y parámetros con las llamadas actuales. Para órdenes → líneas → producto, probar una orden vacía, otra con productos coincidentes y no coincidentes, una FK nula y un destino oculto por tenant o borrado lógico. La ausencia niega la existencia de la ruta completa. Añadir una prueba que combine el filtro con un include de todas las líneas visibles.

### REL-012

**P2 · Vincular el filtro de carga a una ruta explícita.**

- **Dependencias.** API-004.
- **Entregable.** Ofrecer una forma tipada de expresar qué navegación recibe el predicado, incluso entre varios includes o en un salto anidado. Conservar la semántica de `filter_included` sobre el último tramo seleccionado. Reutilizar el cargador y sus políticas.
- **Aceptación.** Con dos rutas hermanas y una anidada, invertir el orden de los includes y comprobar que se filtran los mismos hijos y se conservan las mismas raíces y la misma página. Verificar carga por lotes y con join donde se admita. Un fixture de compilación rechaza una ruta de otra raíz.

### REL-013

**P2 · Acordar el manejo de errores entre constructores.**

- **Dependencias.** REL-011 y REL-012.
- **Entregable.** Comparar las firmas sobre entidad, grafo, grupo y DTO. Diseñar una transición para encadenar joins y predicados de ruta manteniendo un punto predecible de validación. Registrar qué llamadas públicas usan `?` hoy y el coste de cambiar su retorno. Esta ficha entrega la decisión de compatibilidad antes de modificar firmas.
- **Aceptación.** Incluir ejemplos antes/después para un join seguido de proyección y para una ruta inválida. Especificar qué devuelven inspección y ejecución ante un alias en conflicto, cómo se conserva el primer error y cómo se migra un consumidor existente.

Decisión de compatibilidad. Los constructores de entidad, grafo y grupo conservan los métodos de relación con `Result` y las llamadas existentes con `?`. Para diferir errores se reutiliza `.composed()` antes de aplicar los predicados o joins. Al proyectar un DTO o pasar a un include se conserva el primer error. La [guía del constructor](query-builder.md#navigation-composition-on-main) compara ambas cadenas para un mismo reporte.

### REL-014

**P2 · Aplicar el contrato acordado a las consultas de navegación.**

- **Dependencias.** REL-013.
- **Entregable.** Implementar la transición seleccionada en los constructores afectados y compartir la validación de rutas. Preservar el comportamiento de políticas y alias de los joins de compatibilidad.
- **Aceptación.** Compilar consumidores actuales y nuevos. Comparar SQL y parámetros para rutas válidas. Verificar que inspección y ejecución reportan el error según el contrato y que una consulta inválida no llega a ejecutar SQL.

### DOC-004

**P2 · Actualizar las guías de navegación y consultas.**

- **Dependencias.** REL-011 y REL-012.
- **Entregable.** Actualizar navigation.md, relationships.md y query-builder.md. Mostrar una consulta directa y otra anidada, existencia y ausencia, filtrado de raíces frente a filtrado de hijos y la forma recomendada de cargar una colección desde entry. Identificar las llamadas de compatibilidad y sus diferencias de políticas.
- **Aceptación.** Vincular ejemplos a fixtures compilables. Mostrar qué órdenes y líneas devuelve cada filtro con datos mixtos. Verificar enlaces y anclas, y distinguir la API disponible en main de la versión publicada.

### DOC-005

**P2 · Sincronizar la referencia pública y la guía de migración.**

- **Dependencias.** REL-014 y DOC-004.
- **Entregable.** Actualizar la referencia de API, rustdoc del constructor, enlaces del README y changelog Unreleased. Documentar dónde se detectan los errores y cuándo una llamada necesita `?`. Revisar los ejemplos de `query!` que expresen las mismas consultas y señalar el alcance que realmente admite la macro.
- **Aceptación.** Validar snippets de uso actual y migración desde un consumidor del ORM. Comprobar cada equivalencia contra sus firmas, revisar enlaces desde el menú del README y asociar cada cambio a la versión o rama que lo contiene.

## Mapeo externo y dominio independiente

[Contrato propuesto y ejemplo de uso](mapeo-externo-de-entidades.md). MAP-001 a MAP-004 forman el primer recorrido de lectura. Las fichas REL conservan la especificación de escritura de grafos.

### MAP-001

**P1 · Definir EntityMapping y el puente al modelo actual.**

- Sin dependencias previas.
- Separar tipo de mapa y tipo de resultado, con metadatos estáticos y materialización desde Row. Especificar la adaptación de Entity y FromRow y evitar implementaciones de traits ajenos sobre modelos ajenos.
- Criterio de aceptación. Un mapa manual local a infraestructura materializa un modelo de otro crate desde una fila de prueba. El camino con derive sigue compilando.

Implementada. Un mapa de infraestructura materializa un empleado de otro crate y conserva los errores de conversión y del constructor de dominio. El adaptador `DerivedMapping<E>` reutiliza los metadatos y la materialización de la entidad existente. [Prueba de aceptación](../crates/sql-orm/tests/entity_mapping.rs)

### MAP-002

**P1 · Diseñar la configuración fluida y los campos tipados.**

- Requiere MAP-001.
- Definir EntityConfiguration y EntityBuilder con selectores como `Employee::id` para clave y propiedades. Probar cómo conservar el tipo de un campo externo y validar los operandos de consulta. Reutilizar la representación de columnas y sus tipos.
- Criterio de aceptación. Compilar ejemplos con campos renombrados, alias Rust y Option. trybuild detecta un campo inexistente, un acceso privado y una opción incompatible con el tipo.

Implementada con selectores manuales de infraestructura. El mismo campo tipado conserva nombre SQL, alias Rust y nulabilidad al configurar columnas y construir predicados. Las pruebas de compilación cubren operandos, opciones, campos inexistentes y privacidad. [Ejemplo y alcance](mapeo-externo-de-entidades.md#configuración-fluida-disponible)

### MAP-003

**P1 · Generar el mapeo a partir de la configuración externa.**

- Requiere MAP-002.
- Implementar el atributo sobre el bloque de configuración. Generar metadatos, el trait local de extensión y el materializador a partir de un único registro de cada campo. Verificar desde otro crate el uso de `Employee::id` con el trait importado y la desambiguación entre mapas. Incluir una vía explícita para getters y fábrica de dominio.
- Criterio de aceptación. Una sola declaración produce el símbolo de consulta y la columna correcta. Probar un modelo público, otro con invariantes y error de fábrica, registro duplicado y diagnóstico para sintaxis no admitida.

Implementada. El atributo genera metadatos, selectores y materialización para un modelo de otro crate. La aceptación cubre dos mapas del mismo modelo, campos renombrados, valores opcionales, fábrica con error y diagnósticos de configuración. [Sintaxis y alcance](mapeo-externo-de-entidades.md#mapeo-generado-disponible)

### MAP-004

**P1 · Integrar MappedDbSet y consultas en DbContext.**

- Requiere MAP-003.
- Registrar conjuntos externos y derivados en el mismo contexto. Conservar el constructor y materializar el modelo externo en first y all.
- Criterio de aceptación. Un consumidor de dos crates obtiene Vec<Employee>, con filtro, orden y parámetros iguales a la ruta derive. El dominio compila aisladamente sin sql-orm ni dependencias transitivas del ORM.

Implementada. El consumidor compila con dominio e infraestructura separados. El caso MAP-004 compara el SQL y los tipos de parámetros, y comprueba filas, orden y materialización sobre una misma transacción en SQL Server. [Uso del contexto](mapeo-externo-de-entidades.md#consultas-desde-dbcontext)

### MAP-005

**P2 · Integrar CRUD y materialización tras escritura.**

- Requiere MAP-004.
- Traducir claves y valores del mapa a las rutas existentes de insert, update y delete. Reconstituir el modelo con los valores que devuelve SQL Server.
- Criterio de aceptación. Insertar y recuperar identity, actualizar un campo, comprobar un conflicto de rowversion y borrar por clave simple. Validar rollback dentro de la transacción del contexto.

Implementada con `#[entity_mapping(Model, writable)]`. La integración contrasta valores devueltos y persistidos, conflicto de versión, fila ausente, borrado por clave y rollback externo. También cubre el rechazo de la fábrica posterior a la sentencia SQL. [Uso de la API](mapeo-externo-de-entidades.md#escritura-de-modelos-externos) · [Prueba de SQL Server](../crates/sql-orm/tests/external_crud.rs)

### MAP-006

**P2 · Incluir mapas externos en migraciones y políticas.**

- Requiere MAP-004 y MAP-005.
- Exponer los metadatos al snapshot y al exportador que consume la CLI. Asociar los tipos reutilizables de tenant, auditoría y borrado lógico a cada mapa y obtener sus valores del contexto.
- Criterio de aceptación. Comparar snapshot y diff de ambos modos para el mismo esquema. Un contexto mixto exporta ambas tablas. En SQL Server comprobar aislamiento de tenants, visibilidad y auditoría también al escribir con MAP-005.

Implementada. La CLI genera la migración de un contexto mixto y la comparación con el esquema derivado no produce operaciones. En SQL Server se verificaron lecturas, inserciones, actualizaciones y borrados lógicos con dos tenants, incluidos los valores persistidos de auditoría. [Configuración y verificación](mapeo-externo-de-entidades.md#migraciones-y-políticas-de-mapas-externos)

### MAP-007

**P2 · Integrar relaciones externas y seguimiento de cambios.**

- Requiere MAP-005, MAP-006 y MAP-011.
- Integrar los grafos materializados por MAP-011 con la unidad de trabajo. Precisar la identidad para dos mapas del mismo tipo de dominio. Integrar Option/Vec y escritura de grafos con las entregas REL correspondientes.
- Criterio de aceptación. Una edición en un hijo cargado por include anidado se persiste una sola vez, incluso si dos rutas alcanzan su identidad. Dos mapas sobre tablas distintas con el mismo modelo y clave no mezclan snapshots. Para grafos nativos ejecutar los escenarios REL existentes.

Implementada. Una tabla temporal de SQL Server registró una sola actualización para dos rutas hacia el mismo hijo. Un segundo mapa con el mismo modelo y clave actualizó su propia tabla. Las pruebas también cubren conflictos de edición, rowversion obsoleta, altas de agregados y rollback. [Seguimiento de grafos externos](mapeo-externo-de-entidades.md#seguimiento-y-escritura-de-grafos-externos)

### MAP-008

**P2 · Validar el consumidor externo y documentar la adopción.**

- Requiere MAP-007 y MAP-010.
- Publicar el ejemplo dominio/infraestructura, documentar el registro gradual junto al derive y el tratamiento de campos privados. Registrar capacidades y límites realmente verificados.
- Criterio de aceptación. Compilar los ejemplos, ejecutar trybuild y regresiones del workspace y validar lectura, escritura, relaciones y migraciones en SQL Server. Comparar resultados y SQL con los fixtures del derive.

Implementada. El consumidor compila el dominio por separado, exporta el contexto mixto y aplica la migración a una base vacía. Se comprobó la FK generada, la edición del hijo y la lectura posterior en SQL Server. Las pruebas de paridad comparan SQL, parámetros y resultados con derive. [Guía y consumidor ejecutable](../examples/external-mapping/README.md)

### MAP-009

**P2 · Declarar una FK externa con cero, una o dos navegaciones.**

- Requiere MAP-003 y MAP-006.
- Registrar el vínculo una vez en el mapa dependiente. Resolver destino, PK y FK incluso cuando ninguna entidad tenga un campo de navegación. Registrar por separado los campos opcionales de ida y vuelta.
- Criterio de aceptación. Comparar snapshots para las cuatro combinaciones: una sola FK y ningún diff al añadir solo la inversa. Verificar en SQL Server FK obligatoria, opcional y única para uno a uno. Distinguir dos FK a Department.

- Implementada. La prueba `external_relationships` compara los cuatro snapshots, distingue dos FK al mismo destino y verifica en SQL Server nulabilidad, integridad referencial y unicidad.

### MAP-010

**P2 · Consultar por FK sin navegación con derive y mapeo externo.**

- **Modelo derivado.** Partir de la FK estructurada que ya reconoce `#[derive(Entity)]`. Generar un selector tipado del vínculo aunque el modelo tenga únicamente `department_id`. El selector escalar de la columna conserva su uso en filtros por ID. Este tramo puede empezar con la metadata actual.
- **Mapa externo.** Requiere MAP-004 y MAP-009. El registro del mapa debe producir el mismo tipo de selector que el derive. Resolver las columnas origen y destino una sola vez a partir de la FK y compartir esa lógica en `where_has`, `where_missing` y los joins inferidos `INNER` y `LEFT`. Mantener compatibles las llamadas existentes con navegaciones.
- **Aceptación en SQL Server.** Ejecutar la misma consulta con ambos modelos y comparar filas, SQL parametrizado y parámetros. Cubrir filtro escalar por ID, existencia y ausencia por un atributo del destino, y proyección mediante los dos tipos de join. Incluir una FK nula, un destino oculto, dos tenants, un catálogo global y dos FK hacia la misma tabla. Verificar la correlación por el campo correcto y que el filtro de visibilidad de un destino unido por `LEFT JOIN` preserve la raíz.
- **Aceptación en compilación.** Para ambos modos, un modelo con solo la FK permite esas consultas. Un fixture negativo rechaza `include` sobre el selector de vínculo y su uso como salto de carga en `then`. Otro positivo carga la dirección que sí declara un campo. REL-001 y REL-002 conservan el alcance de materializar `Option` y `Vec`.

- Implementada. `foreign_key_queries::map010_query_parity` compara ambos modos en SQL Server. `query_only_link_invalid` verifica los límites de carga en compilación.

### MAP-011

**P2 · Habilitar include y then solo en direcciones materializables.**

- Requiere MAP-004, MAP-009 y REL-002 para los campos nativos.
- Generar el selector de navegación y su asignación al campo en cada extremo configurado. Para Option y Vec, reutilizar la materialización descrita en REL-002.
- Criterio de aceptación. Cubrir la matriz de cuatro combinaciones con trybuild: aceptar cada dirección declarada y rechazar el selector de vínculo sin destino de carga, la dirección ausente y un salto then sin campo. En SQL Server verificar colección inversa vacía, ruta anidada y raíz visible con destino oculto.

- Implementada. Las pruebas de compilación cubren los cuatro modelos de dominio y los saltos ausentes. En SQL Server, `map011_loads_external_navigations` verifica ambas direcciones, anidación, una colección vacía y un destino oculto.
