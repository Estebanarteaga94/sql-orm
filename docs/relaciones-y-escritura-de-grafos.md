# Relaciones y escritura de órdenes con sus líneas

## Ejemplo ejecutable

Con `SQL_ORM_TEST_CONNECTION_STRING` apuntando a una base de pruebas de SQL Server, ejecuta desde la raíz del repositorio:

```bash
cargo run --locked -p sql-orm --example order_graph
```

El ejemplo crea y elimina dos tablas en una transacción. La conexión necesita permisos para ambas operaciones. Puedes seguir los dos recorridos en la función `write_and_edit`. Con `insert`, las líneas de entrada solo aportan su título y el resultado ya contiene sus claves. Con `add_tracked`, las claves llegan al objeto rastreado cuando se ejecuta `save_changes`. Después, `first_tracked` carga una sola línea para editarla. Para borrarla, el ejemplo la marca con `remove_tracked`, la retira del vector y guarda. Al volver a consultar, verifica que la línea excluida por el filtro sigue en la base. [Código completo](../crates/sql-orm/examples/order_graph.rs)

Para comprobar también qué ocurre si falla la segunda línea o si se revierte la transacción externa, ejecuta `bash .github/scripts/test-sqlserver.sh` sobre una base desechable. Las pruebas contrastan los datos persistidos con las claves del objeto y el estado del tracker antes de reintentar. [Casos de rollback y reintento](../crates/sql-orm/tests/stage21_graph_runtime.rs)

## Qué permite el ORM hoy

En el checkout de desarrollo, una orden declara la columna que guarda la clave y el campo por el que se navega. La relación inversa es opcional. Estos son los campos relevantes de una relación pedido–cliente con la sintaxis actual de `#[derive(Entity)]`.

```rust,ignore
// En Order
#[orm(foreign_key(entity = Customer, column = id))]
customer_id: i64,
#[orm(belongs_to(Customer, foreign_key = customer_id))]
customer: Navigation<Customer>,

// En Customer
#[orm(has_many(Order, foreign_key = customer_id))]
orders: Collection<Order>,
```

Con el prelude importado, la macro genera `Order::Customer` a partir del nombre del campo. Si un pedido tiene `billing_customer` y `shipping_customer`, genera dos constantes distintas aunque ambas apunten a `Customer`. `Order::fields().customer` reutiliza el mismo descriptor. Cuando el nombre normalizado es reservado o ambiguo, la relación sigue accesible por `fields()`. [Guía del constructor](query-builder.md#migrating-relation-names)

```rust,ignore
let pedidos = db.orders.query()
    .include(Order::Customer)
    .include(Order::Lines.then(Line::Product).then(Product::Children))
    .all().await?;
```

Cada `then` parte del destino anterior y Rust comprueba la continuidad de la ruta. Los `include` sucesivos cargan ramas de la misma raíz. El descriptor simple solicita carga por lotes. Una relación directa admite `.joined()` y una colección admite, por ejemplo, `Order::Lines.joined().max_joined_rows(500)`. Las páginas seleccionan primero las raíces para cargar sus colecciones completas. Se discutieron una clausura como `include(|o| o.customer)` y cambiar la estrategia predeterminada de las referencias. La sintaxis elegida fue la constante asociada y el comportamiento predeterminado sigue siendo por lotes. [Prueba de navegación anidada](../crates/sql-orm/tests/stage20/nested_paths.rs)

Hoy `db.orders.insert(entrada).await?` devuelve la orden insertada. Para crear sus líneas en la misma operación, la entrada declara qué colección recibe los hijos mediante el descriptor generado por el modelo. La vía con seguimiento ya admite inserciones dependientes, movimientos de FK y desvinculaciones opcionales mediante operaciones explícitas sobre wrappers con FK simple. [Implementación de insert](../crates/sql-orm/src/context.rs) · [Contrato del seguimiento actual](tracking-unit-of-work.md#relationship-change-semantics)

Un modelo derivado también puede declarar únicamente la FK. Hoy eso ya permite filtrar por su valor y hacer un join con un predicado explícito. En cambio, `where_has`, `where_missing` y los joins inferidos buscan una navegación declarada. MAP-010 propone que estas consultas también acepten un selector generado a partir de la FK, compartido con la modalidad de mapeo externo. Para cargar con `include` o `then` se sigue requiriendo un campo en la dirección recorrida. [Pruebas actuales de metadata](../crates/sql-orm/tests/stage9_relationship_metadata.rs) · [Alcance de MAP-010](tareas-mejoras-orm.md#map-010)

## Modelo con tipos nativos de Rust

En la versión de desarrollo, el derive infiere el destino a partir del campo anotado y utiliza la FK indicada para distinguir relaciones entre las mismas entidades. La creación diferida con `add_tracked` está disponible. La edición de grafos cargados está disponible mediante `first_tracked`. La creación inmediata con `insert` devuelve el grafo materializado.

```rust,ignore
#[derive(Entity, Debug, Clone)]
struct Order {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id))]
    customer_id: i64,
    #[orm(belongs_to(foreign_key = customer_id))]
    customer: Option<Customer>,
    #[orm(has_many(foreign_key = order_id))]
    lines: Vec<Line>,
}

#[derive(Entity, Debug, Clone)]
struct Line {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
    product_id: i64,
    quantity: i32,
}
```

La nulabilidad de la **columna** la expresa `customer_id`. La **navegación** `customer` empieza como `None` y `lines` como un vector vacío. Al incluirlas, el ORM asigna la referencia visible y las líneas recuperadas. Con `first_tracked` el contexto registra las rutas incluidas y conserva las entidades originales que se materializaron, incluso cuando el resultado fue vacío. Esto permite editar grafos parciales sin confundir una relación omitida con una relación eliminada. Los wrappers existentes siguen siendo válidos, incluidas las variantes lazy que distinguen explícitamente el estado de carga.

## Crear una orden con insert

Para una operación inmediata, deriva `Insertable` en ambos tipos de entrada. Vincula la colección al descriptor `Order::Lines`. El compilador verifica la entidad propietaria, la cardinalidad y el destino de los elementos.

```rust,ignore
#[derive(Insertable)]
#[orm(entity = Order)]
struct NewOrder {
    customer_id: i64,
    #[orm(relation = Order::Lines)]
    lines: Vec<NewLine>,
}

#[derive(Insertable)]
#[orm(entity = Line)]
struct NewLine {
    product_id: i64,
    quantity: i32,
}
```

La FK de la orden se obtiene de la relación. El resultado ya contiene las líneas en el orden de entrada.

```rust,ignore
let orden = db.orders.insert(NewOrder {
    customer_id,
    lines: vec![
        NewLine { product_id: producto_a, quantity: 2 },
        NewLine { product_id: producto_b, quantity: 1 },
    ],
}).await?;
```

Una entrada hija también puede declarar sus propias colecciones. Si todos los campos de la raíz admiten valores generados, predeterminados o nulos, la entrada puede contener únicamente la colección. El ORM crea la raíz con `DEFAULT VALUES` y devuelve los valores que asignó SQL Server.

El ORM inserta la orden, obtiene su clave generada y la propaga a las dos líneas. El cliente y los productos son referencias a filas existentes. Una lista vacía inserta únicamente la raíz. Si falla la segunda línea, la operación revierte también la primera y la orden. Dentro de una transacción externa, el ORM usa un punto de guardado. Si la transacción sigue siendo confirmable, el consumidor puede capturar el error y conservar escrituras anteriores. Las claves devueltas por un `insert` exitoso en esa transacción son provisionales hasta el commit. Las entradas planas de tipo `Insertable<Order>` siguen usando una sola sentencia. Un helper genérico que acepte tanto entradas planas como grafos puede usar el límite `I: sql_orm::InsertInput<Order>`.

## Crear o editar con save_changes

Para combinar la creación con otras operaciones de la unidad de trabajo, la entrada es la entidad. En el ejemplo, los constructores pertenecen a la aplicación. `add_tracked` hoy es síncrono y devuelve un `Tracked<Order>`. Al ejecutar `save_changes()`, el contexto recoge las líneas nuevas del `Vec<Line>` declarado como `has_many` en la raíz `Added`. Tanto `Order` como `Line` deben tener un `DbSet` en el contexto.

```rust,ignore
let mut nueva = Order::nueva(customer_id);
nueva.lines.push(Line::nueva(producto_a, 2));
nueva.lines.push(Line::nueva(producto_b, 1));
let orden = db.orders.add_tracked(nueva);
assert_eq!(db.save_changes().await?, 3);
assert_eq!(orden.lines.len(), 2);
assert!(orden.lines.iter().all(|linea| linea.id > 0 && linea.order_id == orden.id));
assert_eq!(db.save_changes().await?, 0);
```

Con el vector vacío se inserta únicamente la orden. Una referencia como `customer: Option<Customer>` sigue apuntando al cliente existente mediante `customer_id`. Las líneas con clave entera autogenerada empiezan con ID cero. Si una ya tiene ID, el guardado devuelve un error. Tras un rollback confirmado, la orden recupera sus líneas pendientes y se puede reintentar con el mismo objeto.

Para editar, usa `first_tracked()` sobre la consulta con sus includes y filtros. Si el filtro carga dos líneas de diez, puedes cambiar una y añadir otra en el mismo guardado. El contexto devuelve las claves y las versiones definitivas en el mismo objeto.

```rust,ignore
if let Some(mut orden) = db.orders.query()
    .include(Order::Lines)
    .filter_included(Line::product_id.aliased("lines").eq(producto_a))
    .filter(Order::id.eq(id))
    .first_tracked().await?
{
    if let Some(linea) = orden.current_mut().lines.first_mut() {
        linea.quantity = 3;
    }
    orden.current_mut().lines.push(Line::nueva(producto_b, 1));
    db.save_changes().await?;
}
```

La comparación se hace por identidad persistida y valores originales. Para una referencia `belongs_to` incluida, asignar otro destino existente actualiza la FK. Asignar `None` permite desvincular una FK opcional. Una FK obligatoria rechaza esa operación. Ante un conflicto de `rowversion`, el guardado revierte y conserva las ediciones pendientes. Reordenar el vector o guardar dos veces sin cambios adicionales debe producir cero escrituras adicionales. Si un include filtrado devuelve dos de diez líneas, las otras ocho quedan fuera de la comparación. Quitar una línea del vector por sí solo no autoriza un borrado. Desvincular una FK opcional, mover una línea a otra orden y eliminar una fila son intenciones distintas. Una FK obligatoria exige un destino válido o una eliminación explícita. Un mismo hijo encontrado por dos caminos se guarda una vez y dos asignaciones incompatibles deben producir un error.

## Contrato común de escritura

Ambas entradas deben reutilizar el planificador de dependencias y la ejecución de CRUD. Este primer alcance cubre claves simples. El mismo recorrido debe aplicar políticas de tenant, auditoría y concurrencia, ordenar inserciones padre–hijo y devolver el error de una escritura fallida. Tras un rollback, los objetos rastreados deben conservar los cambios pendientes y descartar las claves generadas por la transacción fallida. El reintento con rollback confirmado debe generar una sola orden y el número solicitado de líneas.

### Disponible con registro explícito

Con una colección declarada como `Collection<Line>`, el padre y el hijo pueden estar en estado `Added` al mismo tiempo. Para una clave `IDENTITY` entera, el siguiente flujo utiliza cero como valor inicial de los campos pendientes de generación.

```rust
let mut orden = db.orders.add_tracked(orden_nueva);
let linea = db.lines.add_tracked(linea_nueva);
orden.lines.push_tracked_related(&linea)?;
db.save_changes().await?;
assert_eq!(linea.order_id, orden.id);
```

El plan identifica cada padre por su registro en el contexto y obtiene su clave de la fila insertada. Dos referencias al mismo hijo producen una inserción. Una FK contradictoria hace fallar el guardado. Dentro de una transacción externa, las claves son provisionales hasta el commit. Un rollback confirmado restaura los valores y las relaciones pendientes para reintentar.

Las fichas distinguen el trabajo del derive, la materialización, la detección de cambios y las dos entradas de escritura. [Tareas y criterios de aceptación](tareas-mejoras-orm.md#rel-001)
