# Navigation properties

On `main`, a foreign key tells the ORM how two tables are related. A navigation field gives the entity a place to store the related values. Reading the field is an in-memory operation. To choose which relationships to fetch, pass their typed selectors to `include`.

## Native navigation fields

An order can expose both its lines and the order each line belongs to. Declare the foreign key once, on the dependent. Each navigation names that key.

```rust
use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct Order {
    #[orm(primary_key)]
    id: i64,
    #[orm(has_many(foreign_key = order_id))]
    lines: Vec<Line>,
}

#[derive(Clone, Entity)]
struct Line {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
    title: String,
    #[orm(belongs_to(foreign_key = order_id))]
    order: Option<Order>,
}
```

| Field | Where to declare it | What gets loaded |
| --- | --- | --- |
| `belongs_to` on `Option<T>` | Dependent, beside its FK | The referenced principal |
| `has_many` on `Vec<T>` | Principal | The visible dependents that reference it |
| `has_one` on `Option<T>` | Principal | A single visible dependent. Declare the dependent FK unique to enforce one-to-one in the database. |

Each direction is optional. If you omit `Line.order`, you can still load `Order::Lines`. If you also omit `Order.lines`, the scalar FK still supports existence filters and inferred joins. An include or a `then` hop requires a navigation field in the direction you traverse. External maps configure those directions in infrastructure. [Derived and external declarations](relationships.md#choose-the-directions-to-load) · [External map example](../examples/external-mapping/src/lib.rs)

A materialized root starts with `None` or an empty vector for omitted paths. Even a required `order_id: i64` can have an empty `order` navigation when the order was omitted or hidden by policy. Use `Option<i64>` on the FK itself when the database should allow an unassigned line.

## Including a relationship

```rust
let orders = db.orders.query()
    .filter(Order::id.eq(order_id))
    .include(Order::Lines.then(Line::Order))
    .order_by(Order::id.asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

Use `include(Order::Lines)` when you only need the lines. Each successive `then` starts from the preceding destination. Another `include` starts a separate path at the root. Repeated paths and shared prefixes share a load. The plain descriptors batch related keys, and pagination counts roots. `Order::fields().lines` selects the same navigation as `Order::Lines`. [Nested path tests](../crates/sql-orm/tests/stage20/nested_paths.rs)

### Filter roots or filter their loaded children

```rust
let orders = db.orders.query()
    .where_has(Order::Lines, Line::title.eq("urgent".to_owned()))?
    .include(Order::Lines)
    .all().await?;
```

This returns orders with at least one visible urgent line and loads **all visible lines** for those orders. To keep every order and load **only urgent lines**, put the predicate on the included edge. Orders with no matching line receive an empty vector.

```rust
let orders = db.orders.query()
    .include_filtered(Order::Lines, Line::title.aliased("lines").eq("urgent".to_owned()))
    .all().await?;
```

On `main`, `include_filtered(path, predicate)` binds the filter to the final edge in the same call, including for nested paths and direct joined includes. Moving a sibling include before or after that call preserves the filter target. Repeated uses of the same edge share a load, so their filters combine with AND. The earlier `filter_included` applies to the last edge of the selected path. Use the edge's alias when qualifying its columns. For a DTO with columns from both tables, use `inner_join_relation` or `left_join_relation` followed by `select_as::<Dto>(...)`. That route projects rows directly. [Relationship methods and compatibility calls](relationships.md#relationship-methods-on-main)

### Match or exclude a whole path

With a product navigation on each line, use the same methods for two hops:

```rust
let path = Order::Lines.then(Line::Product);
let orders = db.orders.query()
    .where_missing(path, Product::fields().name.eq("shared"))?
    .include(Order::Lines)
    .all().await?;
```

An order with zero lines qualifies. An order with both a matching product and an unrelated product is excluded. A null FK or an invisible product cannot satisfy the inner match. Change `where_missing` to `where_has` to obtain the complementary roots under the same policies. These nested calls are available on the development branch. [SQL Server fixture](../crates/sql-orm/tests/stage20/nested_paths.rs)

### What comes back for the same product filter?

Consider the tenant 7 rows in the SQL Server fixture. Order 1 has twelve visible lines. Only line 12 points to product 2. The other eleven point to a different product, have a null product key or point to a product hidden by policy. Order 2 has no lines. These examples use the same path and target ID.

```rust
let path = Order::Lines.then(Line::Product);
let product_id = Product::fields().id;

// Which orders have a visible line for product 2?
let matching = db.orders.query()
    .where_has(path, product_id.eq(2_i64))?
    .include(Order::Lines)
    .all().await?;

// Which orders have no such line?
let missing = db.orders.query()
    .where_missing(path, product_id.eq(2_i64))?
    .include(Order::Lines)
    .all().await?;

// For every visible order, populate only product 2 on its lines.
let filtered = db.orders.query()
    .include_filtered(path, product_id.aliased("product").eq(2_i64))
    .order_by(Order::id.asc())
    .all().await?;
```

| Query | Orders returned | Contents of each order |
| --- | --- | --- |
| `matching` | 1 | All twelve visible lines. The include ends at the line, so its product navigation is unloaded. |
| `missing` | 2 | An empty line collection. |
| `filtered` | 1 and 2 | Order 1 keeps all twelve lines. Only line 12 has a populated product. Order 2 has an empty collection. |

The final edge in `path` is the product reference, so filtering it preserves the intermediate lines. To trim the line collection itself, target its edge instead, for example `include_filtered(Order::Lines, Line::product_id.aliased("lines").eq(2_i64))`. The alias in each load predicate names the edge being loaded. [Seed data and SQL Server assertions](../crates/sql-orm/tests/stage20/nested_paths.rs) · [Join aliases and compatibility methods](relationships.md#migrating-existing-calls)

### Joined loading

Use `.include(Line::Order.joined())` to request a left join for a reference. For a collection, you can bound the joined result explicitly:

```rust
let orders = db.orders.query()
    .include(Order::Lines.joined().max_joined_rows(2_000))
    .all().await?;
```

An unwindowed joined collection groups related rows by root identity. Its default bound is 10,000. A standalone joined collection counts physical rows. With multiple direct relationships the limit for each joined collection counts distinct root–child pairs, including an empty-root placeholder. Use `unbounded_join()` to opt out. With `first()` or root pagination the collection loader selects roots first and fetches their children in batches. The batched collection path supports single-column keys. [Collection loading and limits](query-builder.md#split-collection-loading)

## Explicit collection loading

Use the originating derived context to load a collection after fetching its parent. Inside a transaction, use the transaction context. The same call accepts an ordinary entity from `find` and a tracked entity from `find_tracked`.

```rust
if let Some(mut order) = db.orders.find_tracked(order_id).await? {
    db.entry(&mut order).load(Order::Lines).await?;
    let lines = order.lines.as_slice();
}
```

This operation supports `has_many` on a derived `DbSet` when the navigation's local column is the root's simple primary key. Loading preserves the state of an unchanged tracked root and reuses current snapshots of children already tracked in that context. The set methods `load_collection` and `load_collection_tracked` remain available. For an external map, fetch the path with `include` on the intended `MappedDbSet`. [Compiled entry examples](../crates/sql-orm/tests/ui/relationship_methods_valid.rs)

## Wrapper types

`Navigation<T>` and `Collection<T>` also support eager loading. Use `as_ref()` to borrow the reference and `as_slice()` to borrow collection items. Choose `LazyNavigation<T>` or `LazyCollection<T>` when you need to distinguish an omitted path from a load that returned no visible rows. Their `is_loaded()` method reports that state. None of these accessors issues SQL. [Native and wrapper loading tests](../crates/sql-orm/tests/stage20/native_paths.rs)

## Runtime policies

Root queries apply the configured tenant and soft-delete filters. Batched loads apply destination visibility when fetching related rows. Joined includes and the recommended relationship joins apply it in the join condition, so a hidden child leaves a left-joined root visible. A caller-supplied root predicate on a joined column can still exclude that root. Manual joins, compatibility navigation joins and raw SQL require caller-managed destination filters. Raw SQL also requires explicit materialization of any relationships. [Read policies by query path](entity-policies.md#read-policies-by-query-path)

## Change tracking and graph writes

| Intent | API and effect |
| --- | --- |
| Read a graph | `include(...).first()` and `.all()` return ordinary values. |
| Edit loaded children | `include(Order::Lines).first_tracked()` records the loaded paths. Edit a line and call `db.save_changes().await?`. A filtered include tracks the children actually loaded. |
| Create an order with new lines | Stage the populated order with `add_tracked` and call `save_changes()`. For immediate insertion with a derived input, annotate its child inputs with `#[orm(relation = Order::Lines)]` and call `insert`. |
| Delete an existing child | Mark the child with `remove_tracked` and save. Removing an element from a native vector alone leaves the database row intact. |

Graph writes use simple keys. Tracked wrapper mutations support dependent inserts, FK moves and unlinking an optional relationship by setting its FK to SQL `NULL`. A required relationship needs a valid parent or an explicit dependent delete. Model many-to-many membership with a join entity and write its rows explicitly. For external maps, `insert` writes the mapped root's scalar values and the tracked aggregate path handles children. [Executable order example](../crates/sql-orm/examples/order_graph.rs) · [External graph tracking](mapeo-externo-de-entidades.md#track-and-write-external-graphs)

## Validation

The [navigation integration suite](../crates/sql-orm/tests/stage20_navigation_runtime.rs) exercises SQL generation and materialization against SQL Server. With `SQL_ORM_TEST_CONNECTION_STRING` set to a disposable test database, run:

```sh
cargo test --locked -p sql-orm --test stage20_navigation_runtime -- --include-ignored --test-threads=1
```
