# Extensiones del constructor de consultas

## Decisión de alcance

QRY-017 evaluó seis capacidades. Los campos tipados y los includes anidados ya están en `main`. `CASE`, las CTE, las ventanas y `UNION` siguen como propuestas para el constructor fluido. Los nombres de tipos y métodos que aparecen como propuestas sirven para evaluar la API. La guía del constructor describe lo que se puede usar hoy. [Constructor actual](query-builder.md) · [Contrato de compatibilidad](../crates/sql-orm/src/query_contract.md)

| Capacidad | Punto de partida de la revisión | Decisión de la revisión |
| --- | --- | --- |
| Columnas con tipo de campo | `EntityColumn<E>` identifica la entidad. El compilador del ORM comprueba operandos con la metadata disponible. | Primero, API-002. Los errores de campo pueden señalarse en Rust y los símbolos se reutilizan en relaciones y macros. |
| Includes anidados | QRY-011–013 cargan colecciones por lotes, paginan raíces y combinan relaciones independientes. | Después de API-002 y API-003, mediante API-004. Resuelve el salto de un hijo a su propia relación dentro de la misma consulta. |
| `CASE` | Las expresiones ya admiten operadores y funciones conocidas; QRY-016 permite componer agregados. | Diferir. Es el primer candidato para reportes que realmente necesiten clasificación condicional. |
| CTE | Las subconsultas de existencia y pertenencia ya tienen ámbito propio. | Diferir hasta necesitar una fuente proyectada reutilizable por nombre. |
| Ventanas | Se pueden ordenar y paginar filas y grupos. | Diferir hasta necesitar un ranking o acumulado dentro de cada partición. |
| `UNION` | Una consulta ya puede proyectar un DTO y aplicar `DISTINCT`. | Diferir hasta necesitar combinar dos proyecciones compatibles en un único resultado paginado. |

Las regresiones de P1 y los casos de P2 se verificaron localmente con SQL Server 2022 Developer. La prueba de navegación recuperó colecciones completas después de paginar las raíces y la de reportes validó las comparaciones entre agregados. API-002 ya expone campos y relaciones tipados en el checkout de desarrollo. API-004 amplía la carga directa con rutas anidadas y joins por navegación. Las cuatro extensiones SQL quedan como diseños diferidos. [Dependencias y seguimiento de la etapa](query-construction-tasks.md#qry-017) · [Fichas de la fachada](tareas-mejoras-orm.md#api-002)

## Columnas con tipo de campo

En el checkout de desarrollo, `#[derive(Entity)]` genera un descriptor `Field<E, T>` para cada columna y un `Relation<Origen, Destino, Cardinalidad>` para cada navegación. Con `sql_orm::prelude::*`, ambos están disponibles en `Entidad::fields()`. Si ya existe una columna llamada `fields`, se accede mediante `<Entidad as EntityFields>::fields()`.

Por ejemplo, para buscar facturas por importe y por nombre del cliente se puede encadenar el mismo constructor hasta la ejecución. El argumento `nombre` puede ser un `&str`. El derive toma el nombre SQL y la clave foránea de los campos declarados en las entidades.

```rust,ignore
let factura = Invoice::fields();
let cliente = Customer::fields();
let filas = db.invoices.query()
    .filter(factura.amount.gt(importe_minimo))
    .where_has_relation(factura.customer, cliente.name.starts_with(nombre))?
    .order_by(factura.id.asc())
    .all().await?;
```

`where_has_relation` infiere el destino y también está disponible después de incluir una o varias relaciones. `aliased("c")` conserva el tipo del campo. Los campos `Option<T>` admiten `is_null()`, `is_not_null()` y comparaciones con `None` o con un valor de tipo `T`. Los símbolos existentes como `Invoice::id` se pueden usar en la misma cadena.

| Entrega de API-002 | Criterio verificable |
| --- | --- |
| AST y metadata | Convertir el descriptor validado a los `ColumnRef`, `Expr` y parámetros actuales. Dos campos con el mismo tipo Rust conservan sus respectivos nombres SQL. |
| Compilador | Mantener las comprobaciones de ámbito, aridad y metadata para expresiones dinámicas y joins. Un filtro tipado y su equivalente actual producen el mismo SQL, tipo de parámetro y orden de binds. |
| API y derive | Generar símbolos sin colisionar con campos renombrados ni con los símbolos actuales. En `trybuild`, aceptar `&str` para texto, rechazar comparaciones incompatibles y comprobar el tratamiento explícito de `Option<T>` y nulos. Compilar también un consumidor legado. |
| Runtime | Comparar filas consultadas por ambas APIs sobre una raíz con alias, dos tenants, campos nulos y una fila con borrado lógico. Ambas pasan por la ruta de políticas de la raíz. |

## Includes anidados

En el checkout de desarrollo, `.include(Order::fields().items)` carga una relación directa y permite seguir con `filter`, `order_by`, `paginate` y `first/all`. Para cargar dos relaciones de la misma raíz se encadenan dos llamadas a `include`. El ORM lee primero las raíces y hace una consulta por relación y lote de claves. Repetir un descriptor reutiliza la carga. Una raíz ausente produce `None` y una colección sin coincidencias se materializa vacía. La carga por lotes requiere una clave primaria de raíz de una columna.

Se puede clonar la consulta con sus filtros para ejecutar `count()` antes de paginar. El total conserva la cardinalidad de los joins explícitos. Si un join produce varias filas por pedido, `count_distinct(Order::fields().id)` cuenta los pedidos únicos. La página usa la clave primaria para resolver empates de orden. [Ejemplo compilado de filtro opcional, total y página](../crates/sql-orm/src/query_contract.md#current-consumer-compile-checked)

**Caso.** Obtener una página de pedidos con todos sus ítems visibles, el producto opcional de cada ítem y los pagos del pedido. El constructor compone descriptores de relación en una ruta con origen, destino y cardinalidad por tramo. La entrada tipada es `.query().include(ruta)`. Una relación directa también admite `.joined()` para cargarla mediante un join.

La ruta indica que `product` parte de un ítem. El filtro de existencia selecciona los pedidos, y la carga de ítems conserva también los ítems visibles que no cumplen ese filtro.

```rust,ignore
let pedido = Order::fields();
let item = Item::fields();
let pedidos = db.orders.query()
    .where_has_relation(pedido.items, item.quantity.gt(5_i64))?
    .include(pedido.items.then(item.product))
    .include(pedido.payments)
    .order_by(Order::id.asc())
    .paginate(page)
    .all().await?;
```

También se puede reutilizar una ruta completa en `where_has_path(pedido.items.then(item.product), Product::fields().name.eq(nombre))?`. El predicado selecciona los pedidos y todas las colecciones visibles se cargan en lotes por nivel. Si se quiere restringir el producto cargado, `filter_included` después de `with(ruta)` actúa sobre el último tramo de esa ruta.

Para proyectar filas con un join, `left_join_relation(ruta)?` e `inner_join_relation(ruta)?` aplican las políticas de cada destino en el `ON`. Cada tabla unida recibe el nombre de su navegación como alias. Se puede fijar un alias por tramo mediante `.aliased("supervisor")` y usarlo en los campos del filtro o de la proyección. En `where_has_path`, los campos del destino se usan directamente salvo que se haya elegido un alias. En autorrelaciones hay que identificar con alias las fuentes repetidas.

| Entrega de API-004 | Criterio verificable |
| --- | --- |
| Plan de carga | Representar las rutas como un árbol de tramos. `items` e `items.product` comparten la lectura de ítems. Rutas idénticas se cargan una vez; configuraciones incompatibles del mismo tramo producen un error que identifica la ruta. |
| Compilador | Seleccionar primero la página de raíces y generar por nivel lotes acotados a las claves visibles del nivel anterior. Usar alias distintos en autorrelaciones y aplicar tenant y borrado lógico en cada destino. Conservar la semántica explícita de los joins manuales. |
| API | Validar que cada relación parte del destino anterior. Distinguir el predicado que califica pedidos por existencia del filtro que restringe la colección cargada. Probar una relación del origen equivocado y dos caminos distintos hacia el mismo tipo. |
| Runtime | Página de un pedido con doce ítems y dos pagos, un producto compartido y otro ausente. Comprobar colecciones completas, ausencia de filas de otro tenant, reutilización de snapshots y una lectura por lote y tramo. Un nivel vacío omite la siguiente lectura; un lote fallido devuelve error. Ejecutar también dentro de una transacción. |

El primer alcance propuesto conserva la restricción del cargador por lotes a claves simples. Cada camino tiene una longitud explícita y finita. [Carga de relaciones actual](navigation.md) · [Ficha API-004](tareas-mejoras-orm.md#api-004)

## Consultas a DTO y reportes agrupados

En el checkout de desarrollo, `select_as::<D>(campos)` fija el tipo de salida. Después de seleccionar se pueden encadenar filtros, joins, orden y página. `all()` devuelve `Vec<D>` y `first()` devuelve `Option<D>`. En un `LEFT JOIN`, el DTO declara `Option<T>` para los campos del destino que puede faltar. `as_("nombre")` da a la columna de salida el nombre que lee `FromRow`.

Este reporte suma el gasto de cada cliente y ordena los clientes por esa misma suma. El filtro de facturas activas va a `WHERE` y el mínimo de gasto va a `HAVING`. La página se aplica a los grupos resultantes.

```rust,ignore
let factura = Invoice::fields();
let gasto = factura.amount_cents.sum_expr();
let filas = db.invoices.query().composed()
    .group_by(factura.customer_id)
    .filter(factura.active.eq(true))
    .having(gasto.clone().gte(SqlValue::I64(1500)))
    .select_as::<CustomerSpend>((factura.customer_id, gasto.as_("spend")))
    .order_by(gasto.desc())
    .order_by(AggregateExpr::group_key(factura.customer_id).asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

`CustomerSpend` declara `spend: Option<i64>` para una suma sobre `BIGINT`. Para un total sin grupos se usa `composed().select_aggregate_as::<D>(...)`. Si agrupar descartaría una proyección, un orden o una ventana de filas, el terminal devuelve un error antes de ejecutar SQL. [Ejemplos compilados del ORM](../crates/sql-orm/src/query_contract.md#current-consumer-compile-checked)

## CASE

**Caso.** Etiquetar cada factura como vencida, pendiente o pagada en la proyección del listado. La primera propuesta cubre `CASE WHEN` sobre filas. El orden de las ramas decide el resultado.

| Entrega diferida | Diseño y aceptación |
| --- | --- |
| AST | Añadir a una futura versión de `Expr` un nodo con pares ordenados de predicado y resultado, y un resultado alternativo opcional. Exigir al menos una rama y tipos de resultado compatibles. |
| Compilador | Compilar ramas dentro del ámbito de la fila, con los valores de negocio parametrizados en orden textual. Probar alias fuera de ámbito y resultados incompatibles. |
| API | Exponer una expresión proyectable con alias para DTO. Mantener separadas las expresiones de fila y de agregado. Registrar la migración de los consumidores que hacen `match` exhaustivo del enum público antes de añadir la variante. |
| Runtime | Con dos condiciones verdaderas gana la primera. Con predicado desconocido por NULL se prueba la siguiente. Sin coincidencia ni alternativa se obtiene NULL. Contrastar valores y tipos de DTO con filas visibles y ocultas por políticas. |

## CTE

**Caso.** Calcular totales por cliente una vez en la definición de un reporte y referenciarlos por nombre en la consulta exterior. La primera propuesta admite CTE de lectura, sin recursión. El nombre representa una definición lógica y no implica materialización en SQL Server.

| Entrega diferida | Diseño y aceptación |
| --- | --- |
| AST | Modelar definiciones ordenadas con nombre, proyección exportada y consulta final. Una fuente CTE expone solo sus columnas proyectadas. |
| Compilador | Emitir un solo `WITH`, validar nombres duplicados, referencias adelantadas y ciclos; numerar parámetros de las definiciones y después los del consumidor. |
| API | Proponer una fuente de proyección componible que deje intacto el uso de `SelectQuery::from_entity`. Una referencia al resultado exportado produce filas de DTO. |
| Runtime | Un reporte con dos referencias a la misma definición devuelve los totales esperados. Probar definición vacía, nombres de columna repetidos y dos tenants. Cada lectura de entidad aplica sus políticas dentro de la definición; la referencia exterior trabaja con las columnas exportadas. |

## Funciones de ventana

**Caso.** Mostrar las dos últimas facturas de cada cliente conservando las columnas de cada factura. Proponer primero `ROW_NUMBER()` con partición y orden explícitos. Los marcos para acumulados y otras funciones tendrían una ficha posterior.

| Entrega diferida | Diseño y aceptación |
| --- | --- |
| AST | Modelar función, expresiones de partición y criterios de orden en una expresión de proyección. Separar el orden de la ventana del orden final. |
| Compilador | Emitir `ROW_NUMBER() OVER (PARTITION BY … ORDER BY …)`. Rechazar el uso directo en `WHERE` o `HAVING` del mismo nivel. Para filtrar el ranking se necesita un ámbito exterior, por ejemplo la CTE propuesta. |
| API | Proyectar el ranking en un DTO como `i64`. Reutilizar los criterios de orden existentes. El consumidor especifica una clave de desempate cuando requiere resultados repetibles. |
| Runtime | Dos clientes con facturas de la misma fecha, desempate por PK y una factura oculta. Verificar ranking consecutivo por cliente sobre filas visibles y las dos primeras de cada uno. Paginar el resultado exterior después de filtrar el ranking. |

## UNION y UNION ALL

**Caso.** Mostrar movimientos de ingresos y egresos en un DTO común y paginar la lista completa. La propuesta distingue la conservación de duplicados en `UNION ALL` y su eliminación en `UNION`.

| Entrega diferida | Diseño y aceptación |
| --- | --- |
| AST | Introducir un nodo de operación de conjuntos con dos consultas proyectadas y una política de duplicados explícita. Validar aridad, orden y tipos de las columnas; derivar nulabilidad de ambas ramas. |
| Compilador | Emitir cada rama con su ámbito propio y un único recorrido de parámetros. Resolver el orden exterior sobre la proyección común, cuyos nombres proceden de la primera rama; aplicar la página al conjunto. |
| API | Proponer composición de consultas que materializan DTO compatibles. Conservar los terminales de las consultas individuales. La primera entrega cubre resultados planos. |
| Runtime | Con ramas `[A, B]` y `[B, C]`, esperar cuatro filas con `ALL` y tres con eliminación de duplicados. Probar rama vacía, NULL, tipos incompatibles y numeración de binds. Aplicar tenant y borrado lógico dentro de cada rama antes de combinar; verificar la página final con orden determinista. |
