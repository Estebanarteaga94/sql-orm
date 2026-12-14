<a id="relaciones-y-escritura-de-órdenes-con-sus-líneas"></a>

# Save orders and their lines

This walkthrough uses the development API on main. Choose [direct CRUD or a tracked unit of work](tracking-unit-of-work.md#choose-when-to-write) before selecting a graph write path.

<a id="ejemplo-ejecutable"></a>

## Server-generated UUIDs

In the development version after rc.3, the tracked Customer example uses `generated_on_insert(Sql::new_sequential_id)` for the parent key and `generated_on_insert(Sql::utc_now)` for its creation time. The child's own `id` is application-assigned. The map registers `CustomerNote::customer_id` as the foreign key and `Customer::Notes` as its inverse collection. [Context migration](migrations.md#change-a-default-constraint-from-the-context) · [Complete maps and SQL Server test](../crates/sql-orm/tests/generated_defaults.rs)

| Step | Parent | Child |
| --- | --- | --- |
| Register with `add_tracked` | Starts with `Uuid::nil()` and a placeholder timestamp. | Both its own UUID and its parent FK start as nil in this example. |
| Await `save_changes()` | The INSERT sends `active` and `note`. SQL Server returns `id` and `created_at` through `OUTPUT INSERTED.*`. | The ORM uses the returned parent ID for `customer_id`. It sends the child's own `id` unchanged. |
| After commit | The tracked parent exposes its assigned UUID. | Both the stored row and `parent.notes[0]` have `customer_id == parent.id`. The child's primary key is still the explicitly supplied nil UUID. |

This example uses one child. A second child with the same nil primary key would violate uniqueness. Give each application-keyed child its own ID. With immediate **derived** graph insertion, `db.orders.insert(input).await?` returns the order with populated lines, including each line's FK. With a writable **external** map, use `add_tracked` and `save_changes` for the populated graph. [Immediate order input](#run-the-example) · [Rollback and retry](tracking-unit-of-work.md#retry-a-tracked-insert-with-a-generated-key)

## Run the example

Set `SQL_ORM_TEST_CONNECTION_STRING` to a SQL Server test database. From the repository root, run the example.

```bash
cargo run --locked -p sql-orm --example order_graph
```

The example creates and drops two tables within a transaction. The account needs permission for both operations. In `write_and_edit`, immediate insertion returns generated keys for lines supplied with only a title. With `add_tracked`, the keys arrive when `save_changes` runs. The example loads one line with `first_tracked`, edits it, then marks it with `remove_tracked`, removes it from the vector and saves. A subsequent query verifies that a line excluded by the load filter still exists. [Runnable example](../crates/sql-orm/examples/order_graph.rs)

To exercise failure on a second line and rollback of an outer transaction, run `bash .github/scripts/test-sqlserver.sh` against a disposable database. The tests compare persisted rows with tracked keys and state before retrying. [Rollback and retry tests](../crates/sql-orm/tests/stage21_graph_runtime.rs)

<a id="qué-permite-el-orm-hoy"></a>

## Declare a relationship

On main, an order can declare a foreign key and a navigation field. The inverse navigation is optional. These are the relevant fields for a derived order and customer.

```rust,ignore
// On Order
#[orm(foreign_key(entity = Customer, column = id))]
customer_id: i64,
#[orm(belongs_to(Customer, foreign_key = customer_id))]
customer: Navigation<Customer>,

// On Customer
#[orm(has_many(Order, foreign_key = customer_id))]
orders: Collection<Order>,
```

Import the prelude to use `Order::Customer`, generated from the field name. Separate billing and shipping fields get distinct selectors even if both target `Customer`. `Order::fields().customer` accesses the same descriptor and remains usable when a generated name is ambiguous or reserved. [Selector naming](query-builder.md#migrating-relation-names)

```rust,ignore
let orders = db.orders.query()
    .include(Order::Customer)
    .include(Order::Lines.then(Line::Product).then(Product::Children))
    .all().await?;
```

Each `then` starts from the previous target. Rust checks the path. Successive includes from the root load sibling branches. A plain descriptor uses batched loading. Use `.joined()` for a direct relationship or `Order::Lines.joined().max_joined_rows(500)` to bound a joined collection. Pages select roots first so their collections can be loaded in full. [Nested path tests](../crates/sql-orm/tests/stage20/nested_paths.rs)

`db.orders.insert(input).await?` returns the inserted order. To insert lines in the same operation, map the input collection to the model's generated descriptor. Tracked writes also support dependent insertion, FK moves and optional unlinking through explicit wrapper operations with a single-column key. [Insert implementation](../crates/sql-orm/src/context.rs) · [Tracked relationship changes](tracking-unit-of-work.md#relationship-change-semantics)

A derived model can declare only the foreign key. Its FK selector supports existence predicates and inferred relationship joins, even without a navigation field. Loading with `include` or `then` requires a field in each direction traversed. [Relationship queries](relationships.md) · [Metadata tests](../crates/sql-orm/tests/stage9_relationship_metadata.rs) · [MAP-010](tareas-mejoras-orm.md#map-010)

<a id="modelo-con-tipos-nativos-de-rust"></a>

## Use native Rust field types

Derive infers the target from the annotated field. The declared FK distinguishes relationships between the same entities. Use `add_tracked` for deferred creation, `first_tracked` to edit a loaded graph or `insert` to create and return a graph immediately.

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

The FK field `customer_id` determines database nullability. The reference starts as `None` and the collection as an empty vector. Loading populates visible targets. With `first_tracked`, the context records included paths and original entities even when an included collection is empty. It can distinguish omitted relationships from removals when editing a partial graph. Wrappers, including lazy variants with explicit load state, are also supported.

<a id="crear-una-orden-con-insert"></a>

## Create an order with insert

Derive `Insertable` on both input types and bind the child collection to `Order::Lines`. Rust checks the owning entity, cardinality and element target.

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

The relationship supplies the order FK. The returned order contains its lines in input order.

```rust,ignore
let order = db.orders.insert(NewOrder {
    customer_id,
    lines: vec![
        NewLine { product_id: product_a, quantity: 2 },
        NewLine { product_id: product_b, quantity: 1 },
    ],
}).await?;
```

A child input may have collections of its own. If every root column is generated, defaulted or nullable, the input can contain only the collection. The ORM inserts the root with `DEFAULT VALUES` and returns server-assigned values.

The ORM inserts the order, obtains its key and writes that key to each line. Customers and products reference existing rows. An empty list inserts only the order. Failure on the second line rolls back the first line and the order. Inside an outer transaction, a savepoint lets the caller keep earlier writes if the transaction is still committable. Returned keys remain provisional until commit. Flat `Insertable<Order>` inputs use one statement. Generic helpers accepting both flat and graph inputs can use `I: sql_orm::InsertInput<Order>`.

<a id="crear-o-editar-con-save_changes"></a>

## Create or edit with save_changes

To participate in a unit of work, pass the entity itself. The constructors below belong to the application. The synchronous `add_tracked` returns `Tracked<Order>`. At `save_changes()`, the context collects new lines from the added root's `has_many` vector. Register a `DbSet` for both `Order` and `Line`.

```rust,ignore
let mut new_value = Order::new(customer_id);
new_value.lines.push(Line::new(product_a, 2));
new_value.lines.push(Line::new(product_b, 1));
let order = db.orders.add_tracked(new_value);
assert_eq!(db.save_changes().await?, 3);
assert_eq!(order.lines.len(), 2);
assert!(order.lines.iter().all(|line| line.id > 0 && line.order_id == order.id));
assert_eq!(db.save_changes().await?, 0);
```

An empty vector inserts only the order. The customer reference uses `customer_id` for an existing customer. New lines with generated integer keys start at zero. A line that already has an ID causes a save error. After a confirmed rollback, the order retains its pending lines for retry.

Load an editable graph with `first_tracked()` and the required filters and includes. If a filter returns two of ten lines, you can edit one and add a new line in a single save. The tracked object receives the resulting keys and versions.

```rust,ignore
if let Some(mut order) = db.orders.query()
    .include(Order::Lines)
    .filter_included(Line::product_id.aliased("lines").eq(product_a))
    .filter(Order::id.eq(id))
    .first_tracked().await?
{
    if let Some(line) = order.current_mut().lines.first_mut() {
        line.quantity = 3;
    }
    order.current_mut().lines.push(Line::new(product_b, 1));
    db.save_changes().await?;
}
```

The context compares persisted identity and original values. Assigning another existing target to an included `belongs_to` reference updates the FK. Assigning `None` unlinks an optional FK and fails for a required FK. A rowversion conflict rolls back the save and preserves pending edits. Reordering the vector or saving twice without further edits adds no writes. Lines excluded by the load filter remain outside the comparison. Removing a line from a vector alone does not authorize deletion. Unlinking, moving and deleting have distinct effects. A required FK needs a valid target or explicit deletion. Multiple paths to a child produce one write, while incompatible assignments produce an error.

## Edit two lines out of ten

The SQL Server fixture starts with ten lines on one order. Its tracked query includes only lines with IDs 1 and 2. Reversing those two elements and saving returns zero. Changing one title and appending a new line produces one update and one insert. After commit there are eleven lines. Every original line except the edited one retains its values and rowversion. A second save returns zero. The eight excluded rows never enter the comparison. [Partial graph fixture](../crates/sql-orm/tests/stage21_graph_runtime.rs)

Choose the operation that describes what should happen to an existing line:

| Intent | What to change | Result after saving |
| --- | --- | --- |
| Move a line | Assign another existing order to its loaded, tracked `belongs_to` reference | The dependent row's FK changes. |
| Keep a line without an order | For an optional FK, set the included order reference to `None` | The line remains and its FK becomes SQL NULL. A required FK rejects the change. |
| Delete the line | Mark the tracked child with `db.lines.remove_tracked(&mut line)` and remove it from the loaded vector | The context applies the entity's delete policy. Removing only the vector element does not schedule a delete. |

If another writer updates a versioned line after it was read, the stale tracked update returns `OrmError::ConcurrencyConflict`. The handle retains the unsaved edit. Read the current database values and reconcile the edit before attempting to save it again. [Concurrency and unlinking tests](../crates/sql-orm/tests/stage21_graph_runtime.rs)

## What survives a rollback?

| Operation on main | SQL Server state | What the caller observes |
| --- | --- | --- |
| A constraint rejects the second child of an immediate graph insert | The failed graph leaves no parent or child rows. Inside a committable outer transaction, earlier successful writes can still commit. | `insert` returns an error. No partially populated order is returned. |
| A tracked save inserts one order and two lines, then the outer transaction rolls back | All three inserts are undone. | The tracked order returns to `Added` with its original zero key and two pending lines. Saving again writes three rows and propagates the new order key to both lines. |
| A filtered tracked edit updates one line and inserts another, then the outer transaction rolls back | Neither change is committed. | The edited title remains pending and the new line's key returns to zero. A subsequent successful save applies both changes once. |

These retry results assume a **confirmed rollback**. Use the transaction context passed to the closure when issuing writes inside `db.transaction(...)`. The integration tests check database row counts as well as in-memory keys. [Graph transaction tests](../crates/sql-orm/tests/stage21_graph_runtime.rs) · [Mapped tracking tests](../crates/sql-orm/tests/mapped_tracking.rs)

<a id="contrato-común-de-escritura"></a>

## Shared write contract

Both entry points reuse dependency planning and CRUD execution for single-column keys. Graph writes apply tenant, audit and concurrency rules, order parent and child inserts and propagate failures. After confirmed rollback, tracked objects retain pending edits and discard keys from the failed transaction. Retrying should produce one order and the requested lines.

<a id="disponible-con-registro-explícito"></a>

### Register tracked children explicitly

With a `Collection<Line>`, parent and child can both be in the Added state. For integer identity columns, start generated fields at zero.

```rust
let mut order = db.orders.add_tracked(new_order);
let line = db.lines.add_tracked(new_line);
order.lines.push_tracked_related(&line)?;
db.save_changes().await?;
assert_eq!(line.order_id, order.id);
```

The context identifies the parent by its registration and takes the key from the inserted row. Two references to one child produce one insert. A contradictory FK fails the save. Keys remain provisional until an outer transaction commits. Confirmed rollback restores the pending values and relationships for retry.

The [implementation tasks and acceptance criteria](tareas-mejoras-orm.md#rel-001) cover derive support, materialization, change detection and both write paths.
