# Consultas con `query!`: uso en main y diseño original

## Filtrar órdenes por un producto

`query!` está disponible en la rama de desarrollo. En este ejemplo, `where exists` selecciona la orden, `include` carga sus líneas, los productos y los pagos, y `page` cuenta órdenes. El terminal se elige después del bloque.

```rust
let orders = query! {
    from o: Order in (db.orders.query());
    include o.lines.product, o.payments;
    where exists o.lines.product as product (product.name == "shared");
    order by o.id asc;
    page 1 size 1;
}
.all().await?;
```

El resultado puede incluir líneas de otros productos en la misma orden. La prueba del ORM compara esta consulta con su equivalente fluido y comprueba el número de lecturas. Para expresar ausencia en una ruta anidada, usa `where_missing` en el constructor fluido. Para asociar un filtro a un tramo de carga, usa `include_filtered`. [Comparación ejecutable](../crates/sql-orm/tests/stage20/nested_paths.rs) · [Equivalente fluido](diseno-constructor-consultas.md#consultar-hoy)

## Diseño original

Las secciones siguientes conservan la gramática propuesta, ejemplos conceptuales y criterios de aceptación. La sintaxis comprobada para la rama de desarrollo se puede consultar en los [ejemplos de la macro](../README.md#query-builder).

## Consulta de una entidad con relaciones

```rust
let libro = query! {
    from l: Libro in (db.libros.query());
    where l.id == @id;
    include l.editorial, l.ejemplares;
}
.first().await?;
```

La expansión conceptual es Rust ordinario. `l` identifica el origen en la macro; los campos y relaciones se resuelven contra los símbolos generados para `Libro`:

```rust
let libro = db.libros.query()
    .filter(Libro::id.eq(id))
    .include(Libro::editorial)
    .include(Libro::ejemplares)
    .first().await?;
```

En ambos casos el resultado es `Result<Option<Libro>, OrmError>` antes de aplicar `?`. El terminal limita las raíces; cada libro conserva su colección completa. Una ruta hija se escribe `include l.ejemplares.sede`. Una ruta inválida debe señalar el segmento concreto, por ejemplo `sede` si el modelo de ejemplar carece de esa relación.

## Colecciones, condiciones dinámicas y páginas

```rust
let mut base = db.libros.query();
if let Some(prefijo) = prefijo {
    base = base.filter(Libro::titulo.starts_with(prefijo));
}

let libros = query! {
    from l: Libro in (base);
    where exists l.ejemplares as e (e.disponible == true);
    include l.ejemplares.sede, l.resenas;
    order by l.id asc;
    page @numero size 20;
}
.all().await?;
```

El bloque toma el constructor que ya tiene el filtro opcional. `exists` expande a `where_has(Libro::ejemplares, Ejemplar::disponible.eq(true))`. Las rutas se traducen a includes y `page` a `paginate(PageRequest::new(numero, 20))`. El plan elige la página de libros que tienen ejemplares disponibles y carga todos sus ejemplares visibles. Tanto el Rust anterior al bloque como el terminal posterior forman parte de la misma consulta diferida.

## Join y proyección a un DTO

```rust
let fichas = query! {
    from l: Libro in (db.libros.query());
    left join l.editorial as ed;
    select FichaLibro { id: l.id, titulo: l.titulo, editorial: ed.nombre };
    order by l.titulo asc;
}
.all().await?;
```

`ed` conserva la identidad del origen aunque el mismo modelo aparezca en dos joins. Los identificadores de `FichaLibro { ... }` asignan nombres de salida SQL para `FromRow`. La expansión equivale al `left_join` y `select_as::<FichaLibro>` de la [consulta fluida](diseno-constructor-consultas.md#consultas-planas-joins-y-reportes). El campo `editorial` debe admitir `NULL`. Para contratos `FromRow` escritos a mano se valida el mapeo en ejecución; el macro por sí solo no puede inspeccionar la definición de un DTO situado en otro crate.

## Reporte con agrupación

```rust
let filas = query! {
    from p: Prestamo in (db.prestamos.query());
    where p.dias > 0;
    group by p.sede_id;
    having count_rows() >= @minimo;
    select ResumenSede {
        sede_id: p.sede_id,
        prestamos: count_rows(),
        dias: sum(p.dias),
    };
    order by sum(p.dias) desc;
}
.all().await?;
```

`sum(p.dias)` representa una expresión agregada reutilizable en proyección y orden. La expansión usa `group_by`, `having` y `select_as`, con los mismos tipos y reglas que el [reporte fluido](diseno-constructor-consultas.md#consultas-planas-joins-y-reportes). El compilador del ORM conserva la responsabilidad de generar `GROUP BY`, `HAVING` y `ORDER BY` y de asignar parámetros.

## Gramática inicial y parámetros

| Construcción | Significado |
| --- | --- |
| `from alias: Modelo in (expr_rust);` | Una raíz obligatoria. Se evalúa la expresión una vez; el tipo del constructor debe coincidir con el modelo. |
| `where predicado;`, `having predicado;` | Cada aparición se combina con `AND` dentro de su ámbito. Se admiten paréntesis, `&&`, `||`, `!` y comparaciones. Precedencia de mayor a menor: paréntesis, negación, comparación, conjunción, disyunción. |
| `@nombre`, `@{expr_rust}` | Un valor Rust ligado como parámetro. Cada aparición evalúa su expresión una vez. Literales de datos también se parametrizan. Para una expresión con efectos que se deba compartir, calcular el valor en Rust antes del bloque. |
| `x is null`, `x is not null`, `x in @valores` | Mismos nodos y reglas de nulos/listas que el constructor. Campos, tablas, alias y direcciones de orden son símbolos estructurales. Para elegirlos dinámicamente se selecciona entre expresiones tipadas en Rust. |
| `where exists a.rel as b (predicado);` | Filtra raíces por existencia. `b` solo existe dentro del predicado. |
| `include a.ruta, a.otra;` | Acumula cargas por relación. Los puntos recorren metadatos. No hacen E/S durante la expansión ni durante la construcción del plan. |
| `inner join a.rel as b;`, `left join a.rel as b;` | Añade un origen visible desde la declaración del alias. La primera versión abreviaría joins por navegación. Para un `ON` arbitrario se usa el constructor tipado y se pasa el plan en `from`; la exposición de sus alias previos a la macro requerirá un vínculo explícito. |
| `group by expr, ...;`, `select Dto { campo: expr, ... };`, `distinct;` | Selecciona grupos o filas DTO, con nombres de salida únicos. `count_rows`, `sum`, `avg`, `min` y `max` usan el contrato del AST correspondiente. |
| `order by expr asc, expr desc;`, `take valor;`, `page valor size valor;` | Añade criterios de orden y configura una ventana. La macro comparte la validación de límites, desempates y ventanas incompatibles del constructor. |

Cada cláusula termina en `;`. Los nombres deben estar en ámbito antes de usarlos. Las cláusulas de filtros, orden e includes admiten composición conforme al tipo de resultado. En la primera entrega se habilitaría únicamente la gramática cuyo plan ya soporte el ORM. CTE, ventanas, operaciones de conjuntos y SQL manual conservan rutas independientes hasta que exista un AST revisado.

## Implementación y diagnósticos

1. El derive `Entity` publica descriptores de columnas y navegaciones con origen y destino. La macro de consulta usa esos descriptores y la fachada pública. Esto permite que el compilador de Rust detecte campos inexistentes y tipos incompatibles aunque los modelos provengan de otro crate.
2. `sql-orm-macros` analiza los tokens con `syn` y genera llamadas Rust con `quote`. Conserva los spans para subrayar la cláusula o campo erróneo. La fachada `sql-orm` reexportaría `query!`. La expansión debe resolver la ruta de la fachada incluso cuando el consumidor renombre la dependencia e introducir nombres temporales higiénicos.
3. El análisis de la macro detecta errores sintácticos, alias no declarados en el bloque o duplicados, dos ventanas y combinaciones de forma evidentes. Los tipos Rust y el validador común cubren el resto. Por ejemplo, `include l.ejemplares` junto a `select FichaLibro { ... }` debe explicar cómo obtener campos relacionados mediante join.
4. La expansión crea expresiones y planes de la fachada. Los valores viajan por el mecanismo existente de parámetros. Las políticas de tenant, borrado lógico, ejecución transaccional, estrategia de carga y materialización se aplican por el mismo camino que en consultas escritas a mano. Mantener un único compilador SQL evita diferencias entre ambas sintaxis.

## Pruebas de equivalencia para aceptar la macro

| Caso | Verificación |
| --- | --- |
| Libro por clave, con editorial y ejemplares | Mismo tipo de resultado y mismas raíces, incluidos libro ausente, libro sin hijos y libro con doce hijos. |
| Página con dos colecciones y una ruta anidada | Comparar plan, SQL y parámetros por sentencia, número de lecturas por lote y grafo final con la consulta fluida. Incluir una página vacía y destinos ocultos por políticas. |
| DTO con join externo y reporte por sede | Comparar alias, nulabilidad, tipos de agregados y filas. Verificar parámetros del filtro y del `HAVING` en su orden final. |
| Parámetros y composición mixta | Un valor con comillas sigue ligado. Una expresión contada con un contador de prueba se evalúa una vez por aparición. Un filtro previo al bloque y otro añadido después se conservan. |
| Errores | Fixtures `trybuild` para atributo de relación equivocado, alias duplicado o desconocido, operando incompatible y mezcla de grafo con DTO. Casos dinámicos producen el mismo `OrmError` antes del driver. |
| Consumo desde otro crate | Compilar con la dependencia renombrada, modelos en un módulo distinto y nombres locales iguales a los temporales de expansión. |

**Orden propuesto.** Primero estabilizar el constructor y su plan. Después introducir `query!` para filtros, includes y terminales externos; ampliar a joins, DTO y agrupaciones cuando sus equivalentes fluidos superen las pruebas de contrato. Ambas formas deben poder mezclarse en un mismo repositorio y conservar la misma semántica.
