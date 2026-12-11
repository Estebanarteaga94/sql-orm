# Constructor de consultas: diseño y API en main

## Consultar hoy

Una orden puede tener líneas de varios productos. Esta consulta selecciona las órdenes que tienen al menos una línea del producto «shared» y carga **todas las líneas visibles** de cada orden seleccionada:

```rust
let path = Order::Lines.then(Line::Product);
let orders = db.orders.query()
    .where_has(path, Product::fields().name.eq("shared"))?
    .include(Order::Lines)
    .order_by(Order::id.asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

Para seleccionar las órdenes sin coincidencias, usa `where_missing(path, predicado)?`. Una orden vacía cumple esa condición. Para conservar las órdenes y limitar **qué hijos se cargan**, usa `include_filtered(ruta, predicado)`. Una segunda llamada a `include` añade otra ruta desde la raíz. En un constructor ordinario, los predicados de relación devuelven `Result` en la llamada. Con `.composed()` puedes encadenarlos y consultar el error al inspeccionar o ejecutar. [Ejemplos de navegación](navigation.md) · [Contrato por constructor](query-builder.md#navigation-composition-on-main) · [Prueba en SQL Server](../crates/sql-orm/tests/stage20/nested_paths.rs)

## Diseño original

Las secciones siguientes conservan los escenarios y alternativas que motivaron el constructor. Sus fragmentos ilustran la propuesta inicial. Para copiar una firma de la versión de desarrollo o consultar diferencias con rc.2, usa la [guía del constructor](query-builder.md). La [guía de la macro](macro-consultas.md) muestra el mismo caso con `query!`.

## La regla de composición

`query()` inicia un plan diferido. Cada llamada indica qué filas interesan, qué relaciones cargar, cómo ordenar o qué forma devolver. Mientras el resultado siga siendo una entidad, añadir una relación debe conservar `filter`, `order_by`, `paginate`, `include`, `first` y `all`. La ejecución ocurre al esperar un terminal. Una cadena puede necesitar varias sentencias SQL y aun así tener un solo punto de ejecución para la aplicación.

Por ejemplo, en un catálogo de biblioteca, un libro tiene una editorial, muchos ejemplares y muchas reseñas. Cada ejemplar pertenece a una sede. Esta consulta pide un solo libro con su editorial y sus ejemplares:

```rust
let libro = db.libros.query()
    .filter(Libro::id.eq(id))
    .include(Libro::editorial)
    .include(Libro::ejemplares)
    .first()
    .await?; // Option<Libro>
```

Un libro con doce ejemplares ocupa una posición y conserva los doce. Un libro sin ejemplares produce `Some(libro)` con la colección cargada y vacía. Una clave inexistente produce `None`. En la API anterior al selector tipado, `include_many::<Ejemplar>("ejemplares")?` devolvía un tipo que solo ofrecía `all()` como terminal. El consumidor tenía que extraer la primera raíz del vector. La propuesta conserva la cardinalidad que pidió el consumidor. [Constructor actual](../crates/sql-orm/src/dbset_query.rs)

## Qué operaciones conserva cada resultado

| Resultado del plan | Operaciones que deben seguir disponibles | Terminales y significado |
| --- | --- | --- |
| Entidad raíz, con cero o más relaciones | Filtros, joins, orden, página e includes independientes o anidados | `all() → Vec<E>` y `first() → Option<E>`. La unidad de paginación del grafo es la raíz. |
| Filas proyectadas a un DTO | Filtros y joins de los orígenes en ámbito, expresiones, orden y página | `select_as::<D>(...).all() → Vec<D>` y `first() → Option<D>`. Las columnas seleccionadas alimentan `FromRow`. |
| Grupos | `filter` y joins sobre filas de entrada, `having` sobre grupos, proyección de claves y agregados, orden y página de grupos | `select_as::<D>(...).all()` o `first()` devuelven DTO de grupo. |
| Escalar | Se elige sobre un plan de filas o una expresión agregada | `exists()`, `count()`, `count_distinct(col)`, `sum/avg/min/max` terminan la consulta. Para proyectar varios agregados se construye un único DTO. |
| Valor ya materializado | Métodos normales de Rust; carga explícita si se decide hacer otra lectura | Un acceso a un campo de navegación nunca inicia E/S implícita. |

**Cambiar de forma requiere una decisión visible.** Una proyección parcial devuelve un DTO. Cargar un grafo y proyectar a la vez un DTO plano son instrucciones incompatibles en esta versión del diseño: se rechazan en cualquier orden y el diagnóstico indica usar un join y una proyección para obtener campos relacionados. Un grupo solo puede proyectar claves o agregados. Las operaciones incompatibles deben fallar al compilar Rust cuando el tipo lo permita, o al validar el plan antes de ejecutar. Ninguna llamada puede descartar trabajo anterior en silencio.

**Elegir el terminal.** `find(id)` sigue siendo el atajo de `DbSet` para una clave simple. Si se han configurado relaciones o filtros, la ruta general es `filter(...).first()`. `first` devuelve como máximo una raíz y no comprueba unicidad. Si se añade `single()`, deberá distinguir cero, una y varias raíces y detectar el segundo resultado antes de cargar las colecciones. En reportes el resultado de `first` sería el primer grupo o DTO; no se aplican reglas de identidad de entidad a filas planas.

### Repetición, orden y reutilización

- Dos `filter` se combinan con `AND`. `and`, `or` y `not` conservan la agrupación explícita. Dos `having` se combinan de la misma forma en su propio ámbito.
- Cada `order_by` añade un nivel de desempate. `include` acumula rutas; repetir una ruta idéntica se deduplica. Si dos configuraciones de la misma ruta son incompatibles, el diagnóstico identifica la ruta.
- Una lista o tupla selecciona varias columnas o claves de agrupación a la vez. En el diseño nuevo, una segunda proyección completa se rechaza. Para una selección dinámica se construye la lista antes de `select_as` y se comprueba que satisface el DTO. La API legada conserva su comportamiento de reemplazo.
- `take` y `paginate` fijan la ventana de resultados. En el diseño nuevo, configurar dos ventanas en el mismo ámbito es ambiguo y se rechaza. `first` sobre una página conserva su desplazamiento. Aplicar `group_by` o `distinct` tras paginar exige declarar si la página pertenece a un resultado intermedio mediante una subconsulta; mientras esa composición esté pendiente, se devuelve un error.
- Una función puede recibir y devolver el constructor sin conexión adicional. Los filtros opcionales usan Rust ordinario. Un plan reutilizado para un listado y un total produce dos ejecuciones explícitas; se puede clonar la base antes de consumirla.

```rust
let mut base = db.libros.query();
if let Some(texto) = busqueda {
    base = base.filter(Libro::titulo.contains(texto));
}
let total = base.clone().count().await?;
let pagina = base.include(Libro::ejemplares)
    .order_by(Libro::titulo.asc())
    .order_by(Libro::id.asc())
    .paginate(PageRequest::new(numero, 20))
    .all().await?;
```

## Relaciones, filtros y páginas

El derive de entidad expondría símbolos de relación que conservan origen, destino y cardinalidad. `Libro::ejemplares` permite inferir FK y destino. Una ruta como `Libro::ejemplares.then(Ejemplar::sede)` mantiene explícita la navegación hija. Dos FK hacia la misma tabla se distinguen por la relación declarada. Una relación muchos a muchos puede recorrerse a través de una entidad de enlace explícita. La persistencia y el tracking del grafo siguen sus propios contratos.

**Filtrar al padre y cargar los hijos son operaciones distintas.** Para devolver libros con al menos un ejemplar disponible y mostrar *todos* sus ejemplares:

```rust
let libros = db.libros.query()
    .where_has(Libro::ejemplares, Ejemplar::disponible.eq(true))
    .include(Libro::ejemplares.then(Ejemplar::sede))
    .include(Libro::resenas)
    .order_by(Libro::id.asc())
    .paginate(PageRequest::new(numero, 20))
    .all().await?;
```

`where_has` representa un `EXISTS` correlacionado y conserva la cardinalidad de la raíz. Si se quieren *solo* los ejemplares disponibles como filas del resultado, se consulta `Ejemplar` con su filtro o se proyecta un DTO. Una colección deliberadamente parcial necesita un contrato propio que la distinga de una colección completamente cargada.

**Plan de ejecución propuesto.** Elegir las identidades de la página aplicando políticas, filtros y orden estable con desempate único. Un join a una relación singular puede traerla con la raíz. Para las colecciones, cargar por lotes de claves visibles, asociar por PK/FK y preservar el orden de las raíces. Un join de carga también es válido si conserva las raíces completas. Dos colecciones hermanas no deben multiplicarse entre sí. Una página vacía no consulta hijos. Los lotes respetan el presupuesto de parámetros de cada sentencia; una página normal con una colección puede necesitar dos lecturas, una página grande puede necesitar más. El costo depende de las rutas y los lotes, nunca de una lectura por padre. Si falla una carga, la operación devuelve error antes de entregar un grafo parcial.

`first` acota la selección de raíces en SQL y carga después sus relaciones. En consultas sin orden explícito, `first` simple conserva la posibilidad de obtener una coincidencia sin garantía sobre cuál. Para paginar se exige orden; el ORM puede completar el desempate con la PK cuando la identidad está disponible. Para DTO distintos y grupos, el consumidor debe proporcionar las claves de desempate aplicables. Una carga en varias sentencias debe reutilizar la transacción activa. Si se necesita una vista consistente durante escrituras concurrentes, se debe elegir una transacción con aislamiento adecuado.

## Consultas planas, joins y reportes

Un join cambia los orígenes disponibles para filtros y proyecciones. Un include carga una relación en el objeto de salida. La API debe admitir joins internos y externos, alias explícitos en autojoins y columnas con nombre repetido. En un `LEFT JOIN` los campos opcionales del lado derecho se representan como `Option<T>`. Una referencia a una tabla ausente o a un alias fuera de ámbito falla antes de enviar SQL.

Si un join explícito multiplica filas, una proyección plana conserva esas filas. Una página de entidades con un grafo debe elegir identidades distintas de la raíz antes de recortar. Si se intenta ordenar esas raíces por una columna de una colección que puede tener varios valores por raíz, se exige definir el criterio, por ejemplo el máximo por raíz, o elegir una proyección plana.

```rust
let fichas = db.libros.query()
    .left_join(Libro::editorial)
    .select_as::<FichaLibro>((
        Libro::id,
        Libro::titulo,
        Editorial::nombre.as_("editorial"),
    ))
    .order_by(Libro::titulo.asc())
    .all().await?;
```

`FichaLibro` declara `id`, `titulo` y `editorial: Option<String>`. Las proyecciones admiten columnas, expresiones aritméticas y funciones tipadas como `lower()`. Los nombres de salida son únicos. Para un autojoin se propone un símbolo de origen por alias, reutilizado tanto en el `ON` como en la proyección; una columna ambigua requiere indicar su origen.

Para un reporte de préstamos por sede, el usuario escribe la suma una vez. La misma expresión se puede proyectar y ordenar sin reconstruir nodos internos:

```rust
let dias = Prestamo::dias.sum_expr();
let filas = db.prestamos.query()
    .group_by(Prestamo::sede_id)
    .filter(Prestamo::dias.gt(0))
    .having(count_rows().gte(minimo))
    .order_by(dias.clone().desc())
    .select_as::<ResumenSede>((
        Prestamo::sede_id,
        count_rows().as_("prestamos"),
        dias.as_("dias"),
    ))
    .all().await?;
```

`filter` sigue significando `WHERE` aunque se escriba después de `group_by`. `having` traduce a `HAVING`. El orden de la llamada por sí solo no crea una subconsulta. Una proyección, un orden o una página previa que perdería su significado al agrupar exige reexpresión en su ámbito o una subconsulta. El tipo de cada expresión debe respetar el tipo SQL compilado. Un DTO cuenta con el tipo que devuelve `COUNT` o con una conversión explícita. En una entrada vacía, `COUNT(*)` vale cero; `SUM/AVG/MIN/MAX` pueden devolver `NULL` y requieren campos opcionales. Para `count()` se conserva el contrato de la fachada, que devuelve `i64`.

| Intención | Contrato objetivo |
| --- | --- |
| Saber si existe una fila o una relación | `exists()` devuelve un booleano. `where_has` o un predicado de subconsulta conserva un constructor componible. |
| Contar antes de paginar | `count()` cuenta filas coincidentes de los joins explícitos antes de la ventana, como hoy. Los includes de carga no inflan el conteo. Para contar libros únicos tras un join a colección, usar `count_distinct(Libro::id)`. |
| Deduplicar y comparar conjuntos | `distinct` se aplica a la proyección. `IN` y `NOT IN` usan parámetros, con lista vacía equivalente a falso y verdadero respectivamente. Los elementos nulos requieren una condición explícita. |
| Expresar ausencia o comparar valores | `is_null/is_not_null` y comparación con nulo literal tienen semántica SQL de nulidad. Una comparación columna a columna conserva la lógica ternaria. Valores prestados como `&str` se aceptan donde el tipo de campo lo permita. |
| Cálculos agregados | Reutilizar expresiones en `SELECT`, `HAVING` y orden; admitir varios agregados en un DTO sin agrupación, aritmética y comparación entre agregados según tipo, nulabilidad y reglas de SQL Server. |
| Consultar el resultado de otra consulta | Un ámbito explícito distingue contar una página, filtrar grupos ya proyectados o correlacionar un alias exterior. CTE, ventanas, `CASE` y `UNION` requieren diseños posteriores del AST y del alcance de columnas. Mientras tanto existe [SQL parametrizado](raw-sql.md). |

## Políticas, validación y compatibilidad

- **Tenant y borrado lógico.** Conservar las políticas obligatorias de la raíz incluso si usa alias. Aplicar las políticas del destino en includes, filtros de existencia y lotes. En una navegación opcional, filtrar el destino en el `ON` conserva la raíz. Cada relación de una ruta anidada debe validar su ámbito. Un join manual legado mantiene sus reglas documentadas; un join tipado por navegación nuevo debe declarar y probar el filtrado del destino. Un include o join de carga no registra automáticamente objetos en tracking.
- **Momento del error.** El derive comprueba campos y relaciones estáticas. El compilador de Rust resuelve tipos de origen/destino y operandos cuando el símbolo los conserva. El plan valida alias dinámicos, límites, operaciones incompatibles y tenant antes de E/S. El terminal devuelve un solo `Result` para la ruta tipada normal; los errores de conexión o materialización llegan allí también.
- **Límites verificables.** En paginación numerada, conservar la equivalencia existente de página 0 y 1 para la primera página; rechazar tamaño cero y desbordamientos al calcular el desplazamiento o convertir a los tipos de SQL Server. En relaciones con PK/FK compuestas, exigir soporte de identidad y asociación para todas las columnas o un error explícito antes de ejecutar.
- **Escapes y escrituras.** SQL manual conserva sus parámetros, su mapeo y su contrato de políticas explícitas. `insert/update/delete`, tracking y `save_changes` siguen siendo operaciones explícitas de escritura. El constructor descrito aquí se dedica a lecturas.
- **Evolución.** Añadir primero `first` y composición a los builders existentes resuelve casos reales sin romper firmas. Rust no permite sobrecargar por argumento las formas `include::<T>("nombre")?` e `include(Relacion)` con retornos distintos. Para una versión compatible, introducir la forma tipada con otro nombre (por ejemplo `with`); reservar `include(Relacion)` para una revisión mayor o una fachada nueva explícita. Aplicar la misma precaución a joins y `group_by(...) ?`. Preservar las reglas existentes de `select` y ventanas en la fachada legada y documentar una migración con ejemplos equivalentes.

## Entrega y criterios de aceptación

| Incremento | Evidencia que debe existir antes de anunciar soporte |
| --- | --- |
| Composición de lectura | Fixtures públicos para `filter → include → first`, `include → filter → paginate → all` y filtros opcionales. Pruebas negativas con campo ajeno, operando incompatible y proyección parcial como entidad. Relacionado con QRY-001 a QRY-007. |
| Relaciones y cardinalidad | SQL Server real con 0, 1 y varias raíces, sin hijos y con más hijos que el tamaño de página. Dos relaciones independientes, filas ocultas por política, alias de raíz, presupuesto de parámetros, páginas consecutivas sin pérdidas ni duplicados y conteo de sentencias por lote. Una ruta anidada requiere prueba independiente. QRY-008 a QRY-013 y QRY-017. |
| Reportes y composición | Fixture de DTO, snapshots de SQL y parámetros, y prueba SQL Server para join externo, nulos, `DISTINCT`, `EXISTS`, grupos vacíos, `WHERE` después de agrupar, `HAVING` y orden por expresión. QRY-008 a QRY-010 y QRY-014 a QRY-016. |
| Macro opcional | Cada ejemplo tiene pareja fluida con la misma forma de resultado, plan de carga, SQL, parámetros y diagnóstico equivalente. La [propuesta de macro](macro-consultas.md) especifica su validación. |

Las [fichas de implementación](query-construction-tasks.md) conservan sus dependencias. La [referencia de relaciones](relationships.md) documenta las firmas entregadas y la migración de las llamadas anteriores.
