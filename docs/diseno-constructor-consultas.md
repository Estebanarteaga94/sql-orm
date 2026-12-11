<a id="constructor-de-consultas-diseño-y-api-en-main"></a>

# Query builder design and the API on main

<a id="consultar-hoy"></a>

## Query on main

An order can contain several products. Select orders that have at least one line for the shared product and load **all visible lines** on each qualifying order.

```rust
let path = Order::Lines.then(Line::Product);
let orders = db.orders.query()
    .where_has(path, Product::fields().name.eq("shared"))?
    .include(Order::Lines)
    .order_by(Order::id.asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

Use `where_missing(path, predicate)?` for orders with no match, including empty orders. Use `include_filtered` to retain orders and restrict which children are loaded. [Navigation composition](query-builder.md#navigation-composition-on-main) · [Navigation](navigation.md) · [Nested path tests](../crates/sql-orm/tests/stage20/nested_paths.rs)

<a id="diseño-original"></a>

## Original design

The remaining examples record the scenarios that motivated the design. For current signatures and rc.2 differences, use the [query builder guide](query-builder.md). The [macro proposal](macro-consultas.md) illustrates the same scenarios.

<a id="la-regla-de-composición"></a>

## Composition rule

`query()` starts a deferred plan. Each call selects rows, relationships, ordering or a result shape. Adding a relationship to an entity query should preserve filters, ordering, pagination, includes and both terminals. Awaiting the terminal executes the plan, which can require multiple SQL statements.

In a library catalog, a book has a publisher, copies and reviews. Each copy belongs to a branch. Request a single book with its publisher and copies.

```rust
let book = db.books.query()
    .filter(Book::id.eq(id))
    .include(Book::publisher)
    .include(Book::copies)
    .first()
    .await?; // Option<Book>
```

A book with twelve copies occupies one root position and retains all twelve. A book with no copies returns an entity with an empty collection. A missing key returns `None`. The older named collection loader offered only `all()`, forcing callers to take the first element of a vector. [Current implementation](../crates/sql-orm/src/dbset_query.rs)

<a id="qué-operaciones-conserva-cada-resultado"></a>

## Operations by result shape

| Result | Available composition | Terminal meaning |
| --- | --- | --- |
| Root entity or graph | Filters, joins, ordering, pagination and direct or nested includes | `all()` returns a vector and `first()` an optional root. A graph page counts roots. |
| DTO | In-scope joins, filters, expressions, ordering and pagination | `select_as::<D>(...)` supplies selected columns to `FromRow`. |
| Group | Input filters and joins, group predicates, keys, aggregates, ordering and pagination | Each materialized DTO represents one group. |
| Scalar | Choose a row plan or aggregate expression | Existence, counts and scalar aggregates terminate the query. Project multiple aggregates into one DTO. |
| Materialized value | Ordinary Rust methods and explicit loading | Reading a navigation field performs no implicit I/O. |

A partial projection selects a DTO. Reject graph loading with a flat DTO in either order and explain how to join related fields. A group projects keys and aggregates. Incompatible operations must surface an error before sending SQL.

`find(id)` remains a shortcut on the set. Use `filter(...).first()` when filters or includes are already present. First limits roots without verifying uniqueness. A proposed single-result check would distinguish zero, one and multiple roots before loading children. On reports, terminals count projected rows or groups.

<a id="repetición-orden-y-reutilización"></a>

### Repetition, ordering and reuse

- Combine repeated filters with AND and preserve explicit predicate grouping. Combine successive HAVING predicates within group scope.
- Append ordering criteria. Accumulate includes, deduplicate identical paths and diagnose incompatible settings on one path.
- Select multiple columns or keys in a single list or tuple. Reject repeated full projections in the composed design. Build dynamic columns before selection and validate the DTO. Preserve legacy replacement behavior where documented.
- Allow one window per scope. First on a page retains its offset. Grouping or applying distinct to an intermediate page requires an explicit scope or an error.
- Pass or clone a deferred builder to share filters between a listing and a count. Each terminal executes its own query.

```rust
let mut base = db.books.query();
if let Some(text) = search {
    base = base.filter(Book::title.contains(text));
}
let total = base.clone().count().await?;
let page = base.include(Book::copies)
    .order_by(Book::title.asc())
    .order_by(Book::id.asc())
    .paginate(PageRequest::new(number, 20))
    .all().await?;
```

<a id="relaciones-filtros-y-páginas"></a>

## Relationships, filters and pages

A typed descriptor preserves source, target and cardinality. A nested path continues from the previous target. Distinguish multiple foreign keys to one table by their declared relationship. Model a many-to-many path through an explicit link entity.

Select books with at least one available copy and load **all** their visible copies.

```rust
let books = db.books.query()
    .where_has(Book::copies, Copy::available.eq(true))
    .include(Book::copies.then(Copy::branch))
    .include(Book::reviews)
    .order_by(Book::id.asc())
    .paginate(PageRequest::new(number, 20))
    .all().await?;
```

A correlated EXISTS selects roots without multiplying them. To return available copies as rows, query copies directly or project a DTO. A partially loaded collection needs an explicit filtering contract.

Apply policies, predicates and stable ordering before selecting root identities. A single reference can load with the root. Load collections in batches and associate by PK/FK while preserving root order. Joined loads must retain complete roots. Independent sibling collections should avoid a cartesian product.

Limit root selection before loading children for first. Without an explicit order, a simple first can return any match. Pagination needs deterministic ordering. Use the root PK as a tie-breaker where available, and specify a unique order for distinct DTOs and groups.

<a id="consultas-planas-joins-y-reportes"></a>

## Flat queries, joins and reports

Joins expose sources for filters and projections. Includes populate model fields. Support inner and outer joins, explicit self-join aliases and repeated physical column names. Use `Option<T>` for optional right-hand values. Diagnose missing sources and aliases before execution.

A flat result retains rows multiplied by a join. A graph page selects distinct roots before cutting the page. Ordering roots by a collection needs a single value per root, such as a maximum, or a flat projection.

```rust
let summaries = db.books.query()
    .left_join(Book::publisher)
    .select_as::<BookSummary>((
        Book::id,
        Book::title,
        Publisher::name.as_("publisher"),
    ))
    .order_by(Book::title.asc())
    .all().await?;
```

The book summary has an ID, title and optional publisher name. Support columns, arithmetic and typed functions such as `lower()`. Output names must be unique. Use the same source alias in ON and the projection, and qualify ambiguous columns.

A grouped loan report can reuse the same sum in the result and ordering.

```rust
let days = Loan::days.sum_expr();
let rows = db.loans.query()
    .group_by(Loan::branch_id)
    .filter(Loan::days.gt(0))
    .having(count_rows().gte(minimum))
    .order_by(days.clone().desc())
    .select_as::<BranchSummary>((
        Loan::branch_id,
        count_rows().as_("loans"),
        days.as_("days"),
    ))
    .all().await?;
```

A row filter always means WHERE, including after grouping. HAVING applies to groups. Method order alone does not introduce a subquery. If grouping would discard a projection, ordering or page, express it in the intended scope. Match DTO types and nullability to SQL Server's aggregate output.

| Intent | Design contract |
| --- | --- |
| Membership, existence and distinct rows | Parameterize values, scope correlated references and preserve root cardinality. |
| Typed predicates | Use compatible equality, ordering and text operators. Preserve null semantics and allow borrowed text on compatible fields. |
| Aggregate calculations | Reuse expressions in projection, HAVING and ordering. Support multiple scalar aggregates and comparisons with SQL-compatible types. |
| Query a query's result | Use an explicit scope for counting a page, filtering projected groups or referencing an outer alias. CTEs, window functions, CASE and UNION require further AST design. [Parameterized SQL](raw-sql.md) |

<a id="políticas-validación-y-compatibilidad"></a>

## Policies, validation and compatibility

- Keep tenant and soft-delete predicates on the root and apply destination policies at the correct relationship scope, including ON for optional loads. Manual joins retain caller-managed target policies. Ordinary includes do not enable tracking.
- Check static fields and operand types at compile time. Validate dynamic aliases, limits, incompatible shapes and tenant context before I/O. Terminals propagate execution and materialization errors.
- Preserve first-page behavior for page numbers zero and one. Reject a zero size or overflowing offset. Support every component of a composite relationship key or fail before execution.
- Raw SQL retains explicit binds, mapping and policies. Mutations and `save_changes` remain explicit writes.
- The original migration plan considered an additive `with` method because Rust cannot overload the named and typed include signatures. The [current migration table](query-builder.md#migrating-relation-names) shows the shipped names.

<a id="entrega-y-criterios-de-aceptación"></a>

## Delivery and acceptance criteria

| Increment | Evidence |
| --- | --- |
| Read composition | Compile filter/include/first, include/filter/page/all and optional filters. Reject foreign fields, incompatible operands and partial entity projections. QRY-001 through QRY-007. |
| Relationships and cardinality | Exercise absent roots, empty collections, many children, multiple relationships, hidden targets, aliases, bind limits, consecutive pages and batch counts on SQL Server. Verify nested paths separately. QRY-008 through QRY-013 and QRY-017. |
| Reports | Check SQL, binds, DTO rows, outer joins, nulls, DISTINCT, EXISTS, empty groups, WHERE after grouping, HAVING and computed ordering. QRY-008 through QRY-010 and QRY-014 through QRY-016. |
| Optional macro | Compare each example's result shape, load plan, SQL, binds and diagnostics with its fluent counterpart. [Macro design](macro-consultas.md) |

The [implementation plan](query-construction-tasks.md) records dependencies. The [relationship reference](relationships.md) documents shipped signatures and migration paths.
