# Query Builder

The public query builder does not build SQL directly from the root crate. It produces a `sql-orm-query` AST. SQL Server parameterized SQL is compiled by `sql-orm-sqlserver`, and execution happens in the Tiberius adapter.

See also [Core concepts](core-concepts.md) and
[Navigation properties](navigation.md).

This guide describes the local `0.2.0-rc.2` implementation reviewed on
2026-10-17. Corrections and extensions are tracked as QRY-001 through QRY-017
in [the agent backlog](query-construction-tasks.md).
Task status is tracked separately. Local changes since that review are identified below.

## Migrating relation names

Pass a relationship from the root model's `fields()`. For example,
`db.orders.query().include(Order::fields().items).first().await?` loads one
order with all its visible items. The same `include` accepts a singular
relationship or a nested path, such as `o.items.then(i.product)`. Its builder
supports filters, ordering and pagination immediately. The `include` clause
inside `query!` uses the same operation.

| Previous call | Current call |
| --- | --- |
| `include::<Customer>("customer")?` | `include(o.customer)` for a batched graph, or `include(o.customer.joined())` to preserve the single left join |
| `include_many::<Item>("items")?` | `include(o.items)` for a batched graph, or `include(o.items.joined())` to request a joined collection |
| `include_one(o.customer)?` | `include(o.customer.joined())` |
| `include_many(o.items)?.max_joined_rows(500)` | `include(o.items.joined().max_joined_rows(500))` |
| `include_many(o.items)?.split_query()` | `include(o.items)` |
| `where_has::<Item>("items", predicate)?` | `where_has(o.items, predicate)?` |
| `try_left_join_navigation_as::<Customer>("customer", "buyer")?` | `try_left_join_navigation(o.customer.aliased("buyer"))?` |
| `load_collection::<Item>(&mut order, "items").await?` | `load_collection(&mut order, o.items).await?` |

Here `o` is `Order::fields()` and `i` is `Item::fields()`. The descriptor
selects the mapped relationship even when two fields point at the same table.
Only an explicit SQL alias needs a string. Migrate `.with(path)` to `.include(path)`.

## Read guarantees by version

For these examples, `db.orders.query()` reads `sales.orders`, `id` is a
unique key, and `customer_id` is nullable. The table shows the relevant SQL
fragments for an entity with default visibility and no additional predicates.

| Rust chain after `.query()` | Published `0.2.0-rc.2` | Development checkout |
| --- | --- | --- |
| `.filter(Order::customer_id.is_null()).all()` | `WHERE ([sales].[orders].[customer_id] IS NULL)`; zero parameters | Same SQL. Use `is_not_null()` for assigned customers. |
| `.filter(Order::customer_id.eq(None::<i64>)).all()` | `WHERE ([sales].[orders].[customer_id] = @P1)` with a null parameter. This comparison cannot select unassigned orders. | Emits `IS NULL` with zero parameters. Use `ne(None::<i64>)` for `IS NOT NULL`. |
| `.order_by(Order::id.asc()).take(2).all()` | `ORDER BY [sales].[orders].[id] ASC OFFSET @P1 ROWS FETCH NEXT @P2 ROWS ONLY`, binding 0 and 2 | Same SQL. Omitting the order returns a query compilation error. |
| `.order_by(Order::id.asc()).first()` | `SELECT * FROM [sales].[orders] ORDER BY [sales].[orders].[id] ASC`. The terminal returns one optional entity. Add `.take(1)` before `.first()` to request one row from SQL Server. | `SELECT TOP (1) * FROM [sales].[orders] ORDER BY [sales].[orders].[id] ASC` |
| `.order_by(Order::id.asc()).paginate(PageRequest::new(3, 10)).first()` | `OFFSET @P1 ROWS FETCH NEXT @P2 ROWS ONLY`, binding 20 and 10 | The same clause binds 20 and 1, preserving the page offset. |

The rc.2 compiler tests cover null predicates, ordered pages and rejection
of a missing order. The tagged `first` implementation uses the ordinary
select compiler. [rc.2 compiler tests](https://github.com/Estebanarteaga94/mssql-orm/blob/v0.2.0-rc.2/crates/sql-orm-sqlserver/src/compiler.rs) · [rc.2 entity terminals](https://github.com/Estebanarteaga94/mssql-orm/blob/v0.2.0-rc.2/crates/sql-orm/src/dbset_query.rs)

The development first-row regression checks SQL and bound values for ordered,
unordered and paged reads. The null comparison regression is `qry001_null_equality_preserves_parameter_order`
in the local compiler tests. [First-row tests](../crates/sql-orm-sqlserver/tests/compiler_snapshots.rs) · [Compiler tests](../crates/sql-orm-sqlserver/src/compiler.rs)

## Entry Point

The normal entry point is `DbSet<T>::query()` from a derived `DbContext`.

```rust
let users = db
    .users
    .query()
    .filter(User::email.contains("@company.com"))
    .order_by(User::email.asc())
    .take(20)
    .all()
    .await?;
```

## Column Symbols

`#[derive(Entity)]` generates column symbols such as `User::email` and `User::active`. These are typed references to model columns, not reads of Rust field values.

The current type is `EntityColumn<E>`: it identifies the entity, but does not
carry the field's Rust type. Predicate methods accept any `SqlTypeMapping`
value. Rust can therefore accept a numeric column compared with a `String`.
The ORM rejects that comparison and textual predicates on a known numeric
column when compiling the query with entity metadata.

## Predicates

Public column predicates include:

- `eq`, `ne`
- `gt`, `gte`, `lt`, `lte`
- `is_null`, `is_not_null`
- `contains`, `starts_with`, `ends_with` for strings

Predicates can be composed with `and`, `or`, and `not`.

```rust
let predicate = User::email
    .contains("@company.com")
    .and(User::active.eq(true));
```

Values compile to SQL Server parameters (`@P1`, `@P2`, ...), not string interpolation.

For string equality use an owned value, for example
`User::email.eq(email.to_owned())`; the current `eq` bound does not accept
`&str`. Use `is_null()` / `is_not_null()` for null checks. In the local development compiler, equality and inequality against explicit null
literals compile to `IS NULL` and `IS NOT NULL`, including a null on the left.
Column-to-column comparisons retain ordinary SQL null semantics.

### List membership

On the development branch, pass an array, a borrowed vector, or an iterator
to `is_in` or `not_in`. Both work on aliased columns and compose with filters.

```rust
let rows = db.users.query()
    .filter(User::id.is_in(&ids))
    .filter(User::email.not_in(["archived@example.com", "O'Brien@example.com"]))
    .all().await?;
```

Each item becomes one bound parameter, in iteration order. Empty `is_in`
matches no rows and empty `not_in` matches all rows, including rows where the
column is null. For nonempty lists SQL null semantics apply. A null **list
item** produces a compile-kind ORM error before execution. To include null
column values explicitly, use `User::id.is_in(&ids).or(User::id.is_null())`.

The compiler budgets 2,098 bound values per generated statement, including
other filters, policies and pagination. Tiberius uses two additional RPC
arguments for the statement and parameter declarations. Multiple lists in
the same statement share this budget. [SQL Server capacity specifications](https://learn.microsoft.com/sql/sql-server/maximum-capacity-specifications-for-sql-server)

### Related rows and subqueries

Use `where_has` to keep each root that has a visible matching child. The
relationship metadata supplies the correlation columns. In this example,
an order with one backordered line and one available line qualifies, and the
include loads both visible lines.

```rust
let orders = db.orders.query()
    .where_has(Order::fields().lines, Line::backordered.eq(true))?
    .include(Order::fields().lines)
    .all().await?;
```

`where_has` also works after a singular or collection include.
Use `where_missing(Order::fields().lines, filter)?` for `NOT EXISTS`, or
`where_in_subquery(Order::id, Line::order_id, filter)?` to test membership
against a single selected column. These methods return a builder. The
`exists().await` terminal on a query still returns a boolean.

For a self-relation, give the child its own alias, for example
`where_has(Employee::fields().reports.aliased("report"), Employee::active.aliased("report").eq(true))?`.
A nested alias can reuse a name from an outer scope and then hides it.
Inner and outer expressions share the statement's parameter sequence and budget.

For combinations such as `OR`, build a predicate from the same root builder
with `related_subquery(Order::fields().lines, filter)?`, followed by
`.exists()`, `.not_exists()` or `.contains(outer_expr, selected_expr)`.
The facade applies the child entity's default soft-delete visibility and the
current tenant independently of the root's visibility. Manually built ASTs
using `sql_orm::query::Subquery::for_entity` require explicit policy filters,
including for joins added to their body.

## Ordering

Use `asc()` or `desc()` on generated columns:

```rust
db.users
    .query()
    .order_by(User::created_at.desc())
    .all()
    .await?;
```

Ordering is preserved in the AST and then in compiled SQL.

A SELECT accepts scalar expressions alongside mapped columns. Each call
appends one criterion. Import `sql_orm::prelude::*` for the column helpers.

```rust
let lines = db.lines.query()
    .order_by(Line::price.times(Line::quantity).desc())
    .order_by(Line::name.lower().asc())
    .order_by(Line::id.asc())
    .paginate(PageRequest::new(2, 20))
    .all().await?;
```

Use `.asc()` or `.desc()` on any existing scalar `Expr`. Aliased columns
work in the same expressions. For a collection page, all columns in the
ordering expression must belong to the root. With `distinct()`, explicitly
project a computed sort expression so SQL Server can order by that projected
item, including when it contains bound parameters.

The public column descriptor `OrderBy` keeps its fields, constructors and
column shortcuts. Builder calls accept it directly. Code constructing
`SelectQuery.order_by` as a vector now stores `SortExpr` and can convert an
existing descriptor with `order.into()`. Each entry exposes `expr` and
`direction`. Grouped queries continue to use `AggregateOrderBy`.

## Pagination and Limits

Use `take(...)` or `limit(...)` with an explicit order. Both currently compile
through `OFFSET/FETCH`, including when the offset is zero:

```rust
db.users.query().order_by(User::id.asc()).take(10).all().await?;
```

Use `PageRequest::new(page, page_size)` for explicit pages. Pages are 1-based:

```rust
db.users
    .query()
    .order_by(User::id.asc())
    .paginate(PageRequest::new(1, 25))
    .all()
    .await?;
```

SQL Server pagination requires deterministic ordering.

The compiler checks that an `ORDER BY` exists; it does not prove that the
chosen columns uniquely order rows. Page 0 and page 1 both map to offset zero.
In the local development version, select and grouped pagination reject a zero
limit or bounds exceeding `i64::MAX` before execution. Existing constructors
remain infallible. Use `request.try_to_pagination()` or `Pagination::try_page`
for immediate validation. Calling `take` or `paginate`
again replaces the previous pagination value.

## First Row

`first()` returns `Result<Option<E>, OrmError>` and `first_as::<T>()` returns
`Result<Option<T>, OrmError>`. The local development compiler emits `TOP (1)` for a
query without pagination. On a valid ordered page it preserves the offset and
fetches at most one row. Supply an explicit order when the chosen row matters.

With a collection, `first()` selects one root and loads its visible children.
An empty page returns `None`. A root with no children has a loaded empty collection.

```rust
let customer = db.customers.query()
    .order_by(Customer::id.asc())
    .include(Customer::fields().orders.joined())
    .first().await?;
```

Place `take(n)` or `paginate(page)` before or after the include. A window
orders by root columns and uses the root primary key to break ties. Without
explicit ordering it uses the root primary key ascending. On an existing
page, `first()` preserves the offset. Use `where_has` to qualify roots by
child values and `filter_included` on the include builder to restrict the children returned.

## Joins And Navigation Loading

For complete navigation-property documentation, including model syntax,
include behavior, explicit loading and current limits, see
[Navigation properties](navigation.md).

Joins are explicit. You can either provide the `ON` predicate manually or ask
`DbSetQuery` to build it from navigation metadata.

```rust
let rows = db
    .orders
    .query()
    .inner_join::<Customer>(Order::customer_id.eq(Customer::id))
    .filter(Customer::email.contains("@company.com"))
    .all()
    .await?;
```

The public API exposes `inner_join::<T>(...)` and `left_join::<T>(...)` for
manual joins.

When a relationship is declared as a navigation property, use the fallible
helpers to infer the join predicate from `EntityMetadata.navigations`:

```rust
let rows = db
    .customers
    .query()
    .try_inner_join_navigation(Customer::fields().orders.aliased("orders"))?
    .filter(Order::total_cents.aliased("orders").gte(1000_i64))
    .all()
    .await?;
```

Calling `aliased("orders")` on the relation binds the joined table to a SQL alias and can be used with
aliased public columns such as `Order::total_cents.aliased("orders")`.
Navigation joins only build SQL joins; they do not materialize related entity
graphs.

For single navigations, `include(relation.joined())` performs eager loading through a
left join and attaches the related row to `Navigation<T>`:

```rust
let orders = db
    .orders
    .query()
    .include(Order::fields().customer.joined())
    .all()
    .await?;

let customer = orders[0].customer.as_ref();
```

After `include`, the returned query still supports filters, explicit joins,
ordering, limits and pagination before `all()` / `first()`:

```rust
let orders = db
    .orders
    .query()
    .include(Order::fields().customer.joined())
    .filter(Customer::email.aliased("customer").contains("@company.com"))
    .order_by(Customer::email.aliased("customer").asc())
    .take(20)
    .all()
    .await?;
```

`include` remains part of entity materialization. The include builders expose
entity-loading methods such as `all()` / `first()` and chaining for filters,
ordering and joins, but they intentionally do not expose `select(...)`,
`all_as::<T>()` or `first_as::<T>()`. DTO projections stay on plain
`DbSetQuery` before any include is configured.

Runtime policies are applied to both sides safely. Root `tenant` and
`soft_delete` filters are added to the effective query predicate; included
entity `tenant` and default `soft_delete` filters are added to the include
`JOIN ... ON` predicate so a missing or filtered related row does not discard
the root row. Tenant-scoped included entities fail closed when the active
tenant is missing, has a different column, or has an incompatible value.

For explicit joined collection loading and joined-row limits, use `include(relation.joined())`:

```rust
let customers = db
    .customers
    .query()
    .include(Customer::fields().orders.joined().max_joined_rows(2_000))
    .filter(Order::total_cents.aliased("orders").gte(1000_i64))
    .all()
    .await?;

let orders = customers[0].orders.as_slice();
```

The filter on the `orders` alias above restricts the joined rows in `WHERE`,
so the collection contains only matching orders. To load all visible orders
for each qualifying customer, apply `where_has(Customer::fields().orders, filter)?`
and include the collection. Chain another include to load independent relationships of the same root.

```rust
let order = db.orders.query()
    .include(Order::fields().customer)
    .include(Order::fields().items)
    .include(Order::fields().payments.aliased("p"))
    .filter_included(Payment::amount_cents.aliased("p").gt(0_i64))
    .filter(Order::id.eq(order_id))
    .first().await?;
```

Plain relationship descriptors use batched loading. The ORM reads the roots once,
then reads each relationship in batches of root keys on the same connection.
Two items and two payments produce two entries in each collection. A missing
customer yields an empty navigation. Use `filter_included` on the most recent
path and `where_has` to restrict roots. Paths and aliases must be unique.
Root ordering, pagination and explicit joins remain available after a chain.
The same single-column key and transaction isolation rules as split collection
loading apply.

For an unwindowed `all()`, an explicitly joined collection groups joined rows by root
primary key. For `first()` or a window it selects root identities before
loading children in batches, even when the descriptor requests a join. Explicit joins may
qualify a root multiple times but it occupies only one place on the page.
The joined-row limit applies only when materializing a joined result.

Each joined collection defaults to a limit of 10,000. For a standalone joined collection the reader limits physical rows. In a graph with multiple direct relationships each limit counts distinct root–child pairs for its relationship, including a placeholder for each empty root. Call `max_joined_rows(...)` when the expected cardinality is known,
or `unbounded_join()` only when the caller intentionally accepts the full joined
result.

### Split collection loading

A plain `include(relation).all()` runs the root query, then
loads children in batches of distinct root keys. A root repeated by an explicit
join appears once, in first-seen order. Specify a root ordering when order
matters. An empty root result skips all child reads. Each batch fits the
statement parameter budget after accounting for policies and child filters.

```rust
let customers = db.customers.query()
    .where_has(Customer::fields().orders, Order::total_cents.gte(1000_i64))?
    .include(Customer::fields().orders)
    .order_by(Customer::id.asc())
    .all().await?;
```

This selects customers with a qualifying order and loads all their visible
orders. To restrict the collection itself, use
`.filter_included(Order::total_cents.aliased("orders").gte(1000_i64))`.
Customers with no qualifying children receive an empty collection. The child
filter belongs to the include join condition for both strategies. A normal
`.filter(...)` on a split query addresses the root and its explicit joins.
Referring to the removed loading alias there produces a scope error.

Both phases use one physical connection. Within `db.transaction(...)`, use
the supplied transaction context. Visibility across statements follows the
transaction isolation level. Under read committed, another writer can change
rows between reads. Each child batch reapplies root and child policies and
uses the current tracked snapshot for a loaded child. The ORM attaches
collections after every batch succeeds. Composite primary or relationship
keys remain unsupported on this path.

When the root entity is already materialized, use explicit loading instead of
rewriting the root query:

```rust
let mut customer = db.customers.find(7_i64).await?.expect("customer");
db.customers
    .load_collection(&mut customer, Customer::fields().orders)
    .await?;
```

This remains an explicit async call and does not add lazy loading to field
access.

Direct many-to-many navigation is not part of the executable query surface.
Represent many-to-many relationships as a normal join entity with two
`belongs_to` edges and query that entity with explicit joins or supported
includes. The ORM does not infer hidden join tables and does not persist link
adds/removes from direct collection mutations.

Lazy loading remains opt-in only. `LazyNavigation<T>` and `LazyCollection<T>`
can be used as navigation fields when the model wants loaded/unloaded state,
but the wrappers do not own a context and never issue queries from accessors,
`Debug`, `Clone` or comparison. Current loading still happens through explicit
query APIs: `include(...)` and `load_collection(...)`.
The default guidance is still to choose includes, explicit loading, joins or
projections according to the query shape instead of relying on hidden per-row
queries.

## Counts, Existence and Aggregations

On the development branch, `.distinct()` returns each projected row once.
Call it before or after `.select(...)`. When using an explicit projection,
each `ORDER BY` column must appear in that projection from the same source
or join alias. The ORM checks this before execution. An include applies
distinctness to the full row of root and related columns.

```rust
let joined = db.users.query().try_inner_join_navigation(User::fields().posts)?;
let row_count = joined.clone().take(1).count().await?;
let author_count = joined.clone().count_distinct(User::id).await?;
let authors = joined.select(User::id).distinct().order_by(User::id.asc())
    .all_as::<UserId>().await?;
```

With two authors and three matching posts, `row_count` is 3, `author_count`
is 2 and the DTO query returns two rows. `count()` counts joined rows even
after `.distinct()`. `count_distinct(expr)` counts the non-null distinct
values of one expression and returns zero for an empty input. Its Rust
signature accepts one expression. For multiple columns, `.select((a, b)).distinct()`
returns distinct pairs. Counting those pairs in a subquery remains pending.

Scalar aggregates and `exists()/any()` preserve joins, filters and root
policies and discard prior projection, ordering, distinctness and pagination.

Scalar aggregates and grouped DTO queries are implemented. See
[Typed aggregations](aggregations.md) for `group_by(...)?.select_aggregate(...)`,
`HAVING`, return types and current expression limits.

## Composition Across Builders

| Builder | Filters and joins | Ordering and pagination | Terminals |
| --- | --- | --- | --- |
| `DbSetQuery<E>` | Yes | Scalar expression ordering, `take/limit/paginate` | `all`, `first`, `_as` projections, scalar aggregates, existence |
| `DbSetQueryIncludes<E>` | Yes | Root ordering, limit, take, paginate | `first/all`, `count/count_distinct`, `exists/any` |
| `DbSetGroupedQuery<E>` | Row filters and joins before or after `group_by`; `having` filters groups | Aggregate ordering and group pagination | `all_as`, `first_as` |

Entering `group_by` preserves sources, joins and effective filters, but
discards the previous projection, ordering and pagination. Configure the
aggregate projection and page after grouping. Selecting columns or aggregate projections replaces the previous
projection rather than appending to it.

## Projections

The public API supports two separate materialization paths:

- `all()` and `first()` materialize full entities.
- `select(...).all_as::<T>()` and `select(...).first_as::<T>()` materialize DTOs with `FromRow`.

After an explicit `select`, the entity terminals check that every mapped
column, including nullable columns, comes from the root table under its SQL
column name. Columns may appear in any order. A missing, renamed or substituted
column produces a query compilation error before a connection is acquired.
Use the DTO terminals for these shapes. An include accepts an explicit
selection of exactly the root columns before adding its navigation columns.

Includes and DTO projections are mutually separate routes. Use `include(...)` when the result must be an entity graph with
`Navigation<T>` / `Collection<T>` populated. Use `select(...).all_as::<T>()`
when the result must be a flat SQL projection DTO. Raw SQL remains a third
escape hatch and does not infer navigation metadata or attach navigation
wrappers.

```rust
use sql_orm::prelude::*;

#[derive(Debug, FromRow)]
struct UserSummary {
    id: i64,
    #[orm(column = "email_address")]
    email: String,
}

let summaries = db
    .users
    .query()
    .select((
        User::id,
        SelectProjection::expr_as(sql_orm::query::Expr::from(User::email), "email_address"),
    ))
    .all_as::<UserSummary>()
    .await?;
```

Projected columns receive default aliases equal to their column names. Expressions require explicit aliases. Empty or duplicate aliases are rejected before execution.
Projection DTOs can use `#[derive(FromRow)]`; fields read aliases by field name unless overridden with `#[orm(column = "...")]`.

## Runtime Filters

`DbSetQuery<T>` does not publicly expose its internal `SelectQuery`. The effective query can add mandatory runtime filters before compilation or execution, such as soft-delete visibility and tenant security filters.

Advanced `query_with(SelectQuery)` and `with_select_query(...)` accept a
replacement AST. In the local development version, the root schema and table must match
the entity metadata. Tenant and soft-delete predicates use the root alias when supplied. The local compiler checks that column references use a declared source. Each join predicate can reference the root, earlier joins and its own target. Manual joins do
not automatically inherit the joined entity's tenant or soft-delete filters;
include joins have the policy behavior described above.

## Limits

- The public query builder does not accept arbitrary SQL fragments.
- Navigation joins are explicit and fallible.
- `include(relation)` batches references and collections. Use `include(relation.joined())` to opt into a join for that relationship.
- Direct `many_to_many` navigation is rejected; use an explicit join entity until relationship-update semantics are stable.
- Included `tenant` and `soft_delete` policies use the default visibility only; there is no include-specific visibility override yet.
- Use `select_aggregate(...)?` for multiple totals in one SELECT. Aggregate arithmetic
  and comparisons such as `.having(sales.gt(costs))` are supported.
- Predicate subqueries support existence and single-expression membership.
- The compiler checks the arity of known functions, including `LOWER`.
  Operand checks use known SQL types; manual sources without entity metadata
  and custom SQL types can defer type checking to SQL Server.
- `CASE`, CTEs, window functions and `UNION` have no dedicated AST support.
  The [QRY-017 design proposal](extensiones-consultas.md) covers these operations, typed fields and nested includes.

## Related

- Navigation properties: [navigation.md](navigation.md)
- Projections: [projections.md](projections.md)
- Aggregations: [aggregations.md](aggregations.md)
- Agent implementation tasks: [query-construction-tasks.md](query-construction-tasks.md)
- Raw SQL escape hatch: [raw-sql.md](raw-sql.md)
- Real example queries: [examples/todo-app/src/queries.rs](../examples/todo-app/src/queries.rs)
