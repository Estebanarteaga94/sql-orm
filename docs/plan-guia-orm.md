# Plan de la guía pública de sql-orm

La entrega es una guía del ORM mantenida en Git, legible dentro de GitHub y navegable como un sitio de documentación. El README actual sirve de punto de partida para el inventario. La API pública, sus pruebas y las etiquetas determinan qué se puede enseñar en cada versión.

Hoy hay guías en español e inglés bajo `docs/`, ejemplos en `examples/` y documentación Rust en los crates. El prototipo Astro de `site/` está excluido de Git. La guía debe poder reconstruirse a partir de archivos versionados. Se propone español para el recorrido principal y se conservan los nombres públicos de Rust. `todo-app` sirve como consumidor de ejemplo.

**Menú inicial para validar en DOC-007**

- **Empezar** — instalación, primer proyecto y elección de versión.
- **Modelar** — entidades, contexto, configuración, mapeo externo y claves.
- **Consultar** — constructor, DTO, agregaciones, macros, SQL manual, relaciones y navegación.
- **Guardar** — CRUD, tracking, grafos, concurrencia y políticas.
- **Operar** — conexión, transacciones, diagnóstico, migraciones y CLI.
- **Referencia** — API por versión, compatibilidad, límites, ejemplos y enlaces a rustdoc.

Empezar por DOC-006 y DOC-007. Con el menú acordado, preparar la estructura y su validación mientras se actualizan los capítulos. El tablero local conserva el estado de ejecución. Las fichas siguientes definen los entregables y su evidencia de cierre.

DOC-006 a DOC-008 verificadas localmente. La [portada](README.md) define el menú en Git y en la vista web. El [inventario](inventario-guia.md) vincula cada capítulo con evidencia y trabajo editorial pendiente. Se eligió MkDocs para renderizar las guías existentes desde Git; Astro sigue dedicado al prototipo local de portada. [Instrucciones de vista previa](../CONTRIBUTING.md#vista-previa-de-la-guía)

### DOC-006

**Inventariar la API y auditar las páginas.**

- **Dependencias.** ninguna.
- **Entregable.** Cruzar el menú del README y los Markdown versionados con los exports de sql-orm, su prelude, derives, features, CLI y ejemplos de consumidor. Registrar página, capacidad, versión, evidencia y acción: conservar, corregir, crear, fusionar o archivar.
- **Aceptación.** Cada tema público tiene destino. Cada afirmación dudosa tiene una prueba, firma o etiqueta por comprobar. Incluir métodos eliminados, alias compatibles y diferencias entre main y la última versión publicada.

### DOC-007

**Diseñar el menú y los recorridos.**

- **Dependencias.** DOC-006.
- **Entregable.** Convertir el inventario en un árbol por intención del lector. Definir títulos, rutas estables, vocabulario español y correspondencia con las páginas anteriores.
- **Aceptación.** Desde la portada se puede localizar cómo empezar desde cero, mapear un dominio existente, cargar hijos, guardar un grafo y aplicar una migración. Cada tema tiene una página canónica.

### DOC-008

**Construir la guía navegable desde Git.**

- **Dependencias.** DOC-007.
- **Entregable.** Versionar la portada, el menú, los enlaces relativos y la configuración necesaria para generar una vista web desde los mismos Markdown. Evaluar el prototipo Astro local y elegir la solución más sencilla de mantener.
- **Aceptación.** Un clon limpio permite recorrer la guía en GitHub y construir una vista previa con un comando documentado. La vista web incluye menú lateral, índice de página, anterior/siguiente y navegación usable en móvil y con teclado.

### DOC-009

**Rehacer instalación y primer recorrido.**

- **Dependencias.** DOC-006, DOC-007.
- **Entregable.** Cubrir requisitos, configuración mínima, instalación de biblioteca y CLI compatibles, primera entidad, contexto, migración, CRUD y errores de conexión frecuentes. Dar entradas identificables para la versión publicada y main.
- **Aceptación.** Un consumidor nuevo reproduce el recorrido con una base SQL Server vacía y obtiene la fila esperada. Los ejemplos indican la versión y las variables necesarias.

Verificada localmente. El [primer recorrido](quickstart.md) documenta las dos bases vacías: con los paquetes publicados se comprobó el CRUD de Ana y con el checkout se comprobó la edición de Ana María a través del departamento. La [instalación](use-without-downloading.md) identifica el origen del ORM y de la CLI.

### DOC-010

**Explicar modelos, contexto y mapeo externo.**

- **Dependencias.** DOC-007.
- **Entregable.** Cubrir tipos Rust/SQL Server, nulabilidad, PK, identity, índices, columnas generadas y configuración mediante derive o mapas en infraestructura. Mostrar registro de sets, contexto mixto y materialización de campos privados.
- **Aceptación.** El lector puede definir el mismo modelo con derive y con dominio independiente. Los ejemplos compilan y el esquema generado coincide con las columnas y claves descritas.

Verificada localmente. La [guía de modelado](code-first.md) contrasta dos declaraciones de la tabla de empleados. Se comprobaron metadatos, snapshots, materialización y paridad de consultas en SQL Server, además de exportar el snapshot del contexto mixto.

### DOC-011

**Documentar consultas, DTO y agregaciones.**

- **Dependencias.** DOC-007.
- **Entregable.** Explicar composición desde query(), filtros, nulos, alias, joins, orden, páginas, proyecciones, grupos, agregados, subconsultas e inspección. Indicar dónde se propagan errores y qué forma devuelve cada terminal.
- **Aceptación.** Una consulta paginada y un reporte agrupado se contrastan con sus filas, parámetros y límites. La referencia remite a ejemplos compilables de entidad, grafo, DTO y grupo.

### DOC-012

**Documentar macros y SQL manual.**

- **Dependencias.** DOC-007.
- **Entregable.** Explicar query!, sql!, SQL parametrizado, lectura tipada y ejecución de comandos. Detallar gramática admitida, features, catálogo cuando corresponda, diagnósticos y políticas a cargo del consumidor.
- **Aceptación.** Contrastar una consulta fluida con su macro; incluir un error de compilación reproducible, un parámetro ligado y un caso de SQL manual. Cada ejemplo indica qué se verifica al compilar y al ejecutar.

### DOC-013

**Integrar relaciones y navegación en el menú.**

- **Dependencias.** DOC-010, DOC-011.
- **Entregable.** Reutilizar las guías de REL-011–014 y DOC-004–005. Cubrir FK con cero, una o dos navegaciones, cardinalidades, entidad intermedia, Option/Vec, wrappers, include/then/joined, entry.load y límites por tipo de mapa.
- **Aceptación.** Un caso muestra las raíces y los hijos que devuelven where_has, where_missing e include_filtered. El lector encuentra los métodos compatibles y las diferencias de alias y visibilidad desde la misma página.

### DOC-014

**Explicar escrituras, tracking y grafos.**

- **Dependencias.** DOC-010, DOC-013.
- **Entregable.** Distinguir CRUD directo, Insertable/Changeset, seguimiento, save_changes, concurrencia y transacciones de escritura de grafos. Mostrar orden con líneas nuevas, edición parcial, desvinculación y eliminación.
- **Aceptación.** Ejemplos ejecutables demuestran cuándo se envía SQL, cómo se propagan las claves y qué queda tras rollback. Indicar capacidades de claves compuestas y diferencias entre mapas y derive por operación.

### DOC-015

**Documentar políticas y auditoría.**

- **Dependencias.** DOC-010, DOC-013.
- **Entregable.** Explicar declaración y activación de tenant, soft delete y auditoría. Organizar la referencia por lectura o escritura y mostrar cómo interactúan con joins, includes, tracking y SQL manual.
- **Aceptación.** Una matriz de operaciones identifica quién suministra los predicados y valores. Los ejemplos verifican un destino oculto, una raíz visible y una escritura con auditoría.

### DOC-016

**Documentar conexión, transacciones y operación.**

- **Dependencias.** DOC-009.
- **Entregable.** Cubrir conexión directa y pool, features, ciclo de vida del contexto, timeouts, retry, tracing, consultas lentas, health y clasificación de errores. Indicar cómo observar SQL y parámetros según la configuración.
- **Aceptación.** Un consumidor reproduce una transacción con commit y rollback. La guía distingue las opciones de conexión de las opciones por consulta y enlaza los errores frecuentes con un diagnóstico verificable.

### DOC-017

**Reconstruir la guía de migraciones y CLI.**

- **Dependencias.** DOC-009, DOC-010.
- **Entregable.** Explicar snapshots, creación, revisión de SQL, aplicación, historial y downgrade. Documentar opciones y versiones del CLI, cambios destructivos y diferencias entre generar y ejecutar.
- **Aceptación.** Desde una base desechable, reproducir alta, actualización y reversión; cotejar cada comando con la ayuda de la versión indicada y el estado resultante del esquema.

### DOC-018

**Crear referencia por versión y guía de migración.**

- **Dependencias.** DOC-006, DOC-011, DOC-013.
- **Entregable.** Publicar una matriz de capacidades, features y límites con enlaces a etiquetas, changelog, rustdoc y pruebas. Documentar métodos sustituidos, compatibles y retirados con ejemplos antes/después.
- **Aceptación.** Cada diferencia detectada en el inventario tiene versión o estado Unreleased y alternativa cuando exista. El lector puede averiguar qué código compila con su dependencia instalada.

### DOC-019

**Migrar el contenido y preservar enlaces históricos.**

- **Dependencias.** DOC-008, DOC-009 a DOC-018.
- **Entregable.** Reducir el README a presentación e inicio del recorrido. Conectar las guías, READMEs de crates y ejemplos, rustdoc y documentos para contribuidores. Mover diseños y auditorías a un índice histórico.
- **Aceptación.** Cada URL o ancla antigua del inventario tiene contenido vigente o una ruta explícita al reemplazo. El menú público no presenta una propuesta como capacidad disponible.

### DOC-020

**Automatizar la validación documental.**

- **Dependencias.** DOC-008; ampliar al incorporar capítulos.
- **Entregable.** Añadir a CI el build desde un checkout limpio y comprobaciones de menú, enlaces, anclas y páginas huérfanas. Asociar snippets a doctests, fixtures de compilación o pruebas SQL Server según el efecto que prometen.
- **Aceptación.** Demostrar que un enlace roto y un ejemplo con una firma obsoleta hacen fallar el control correspondiente. Los recorridos publicado y main se prueban con la dependencia que anuncian.

### DOC-021

**Validar la guía completa y su distribución.**

- **Dependencias.** DOC-019, DOC-020.
- **Entregable.** Recorrer la guía en GitHub y en la vista web, revisar los flujos de inicio, navegación y actualización y documentar cómo se distribuye. Si se elige GitHub Pages, preparar su despliegue y la URL base del repositorio.
- **Aceptación.** Verificar menú, enlaces profundos y recursos bajo la ruta real de publicación o vista previa. Registrar qué versión se validó y el enlace accesible al lector.

### DOC-022

**Integrar mantenimiento con PR y releases.**

- **Dependencias.** DOC-018, DOC-020.
- **Entregable.** Actualizar CONTRIBUTING y RELEASE con los pasos para mantener menú, ejemplos, matriz y changelog cuando cambien firmas, features, CLI o comportamiento. Identificar la fuente de cada dato que cambia con la versión.
- **Aceptación.** Simular la sustitución de un método y el paso de Unreleased a una etiqueta: se identifican las páginas y pruebas afectadas y se conserva una referencia para usuarios de la versión anterior.
