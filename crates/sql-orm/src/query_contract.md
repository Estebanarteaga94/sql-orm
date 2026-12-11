
## Query composition contract (API-001)

Start with `.query()` and pass a generated relationship descriptor to
`.include(Order::Customer)`. The associated constant and `Order::fields().customer`
refer to the same typed relationship. The same method accepts collections and
nested paths and returns a composable graph builder immediately. Use `.include(relation.joined())` for a direct left
join, or `.include(relation.joined().max_joined_rows(n))` to bound a joined collection.
Set an SQL alias on the descriptor with `.aliased("manager")`.

With the prelude imported, `Order::fields()` exposes each mapped column with its
Rust type and each navigation with its source, target and cardinality. For
example, `query.where_has(Order::fields().customer, Customer::fields().name.eq(name))?`
accepts a borrowed `&str`. It returns the same builder shape, including when
used after a single or collection include. Typed comparisons share the SQL
compiler and parameter binding path with existing column predicates.

A structured scalar FK such as `department_id` also generates a query-only selector
(`Employee::Department` for a derived entity or `EmployeeMap::Department` for an external map).
Pass it to `where_has`, `where_missing`, `inner_join_relation` or `left_join_relation`.
The scalar column remains available for filtering by ID.

Chain descriptors with `then` to load descendants. A shared prefix is fetched
once. The loader visits each depth in batches on the same connection and
attaches the graph after every batch succeeds. `where_has` and `where_missing` accept a direct relation or nested path.
Absence tests the whole path. `include_filtered(path, predicate)` restricts
the final edge and keeps its parents. The earlier `where_has_path` and
`filter_included` remain available. Relationship predicates and inferred joins
on plain entity, group and graph builders return `Result`. A composed query
preserves its first error through inspection or execution, including across a
projection or entry into an include. `inner_join_relation` and `left_join_relation` use the mapped
keys and apply destination tenant and soft-delete predicates in each join’s
ON clause. Use `relation.aliased("manager")` for repeated table sources.

| Call | Current builder | Target composition |
| --- | --- | --- |
| Include a relationship | `include(path)` infers the target and cardinality. Repeated paths load once. | Filters, ordering, root pagination, count, first and all remain available after each include. |
| Select fields | `select(a).select(b)` selects `b`. `all_as::<D>/first_as::<D>` decode a DTO. Entity terminals validate all mapped root columns. Typed `select_as::<D>` binds the output DTO and exposes `first/all`. | `select_as::<D>(fields)` establishes a DTO shape with `all/first`. Reject a second projection and combining a DTO with a graph in either order. Dynamic callers assemble the complete field list first. |
| Group rows | `group_by(keys)?` retains joins, row filters and root policies. The grouped builder accepts further row filters and joins. Legacy aggregate terminals drop earlier projection, order and pagination. Typed DTO terminals report these incompatible input shapes. `select_aggregate` sets the fields for `all_as/first_as`. | Grouping opens a scope for group keys, aggregates, `having`, group ordering and a group window. Row filters and joins address input rows on either side of `group_by`. Reject a preceding projection, order or window that would be lost. Grouping a page requires an explicit subquery. |
| Set a window | After `with`, `composed` or `select_as`, a second window in the same scope fails before I/O. On legacy chains, each `take`, `limit` or `paginate` replaces the previous window where those methods are available. A paginated SELECT requires ordering. A collection window selects roots first and uses their primary key to break ties. | One window per scope. Reject two windows, including `take(n).paginate(page)`. Page entity graphs by ordered root identities and load every visible child of those roots. |
| Fetch the first result | `first` and `first_as` return `Result<Option<_>, OrmError>`. The singular include supports `first`. A collection include loads the visible children of the first ordered root. | `first` returns one entity, graph root, projected row or group DTO according to shape. Preserve an existing page offset. An absent root yields `None`; a root with zero children yields `Some(root)` with a loaded empty collection. |

Repeated row filters combine with AND. Explicit joins add row sources and can
change cardinality. Ordering terms accumulate in call order. On a typed
graph, counting uses the filtered roots and explicit joins before pagination,
excluding joins added solely to load a relationship. DTOs represent flat rows.
A grouped DTO selects keys and aggregates; row filtering belongs to WHERE and
group filtering to HAVING.

Use `query().composed()` before grouping to keep construction and validation
in one chain. `filter` applies to input rows on either side of `group_by`.
`having`, aggregate ordering and pagination apply to groups. Selecting a DTO
also opts into strict composition. A repeated projection or mixing a projected
DTO with an include is a Rust type error. Empty projections, duplicate output
aliases, ungrouped columns and incompatible windows fail before database access.
The DTO's `FromRow` implementation decodes SQL values during materialization.
An optional field of a left-joined table maps to `Option<T>`.
Legacy terminals keep their published replacement semantics.

### Deferred entity queries with `query!`

Start with `from alias: Model in (builder);`. The source can be any Rust expression
returning a `DbSetQuery<Model>`, including a builder with conditional filters.
The alias names the mapped fields in this block. Use `where` with comparisons
(`==`, `!=`, `<`, `<=`, `>`, `>=`), `in`, or nullable-field checks
(`is null`, `is not null`). Combine predicates with `!`, `&&`, `||` or parentheses.
Repeating `where` adds an AND condition. Supply values as literals, `@name` or
`@{ Rust expression }`. Each occurrence is evaluated once when building the query
and filter values go through the builder's normal parameter binding.

Use `include a.books, a.profile;` for direct relationships and `order by a.name asc,
a.id desc;` for multiple sort keys. Choose one window per block with `take n;`
or `page n size m;` (pages start at one). Each clause ends with a semicolon.
The result is a regular builder. Continue in Rust to add optional filters,
load deeper paths, or execute a terminal. The example below adds a filter
before the macro and calls `all` after it.

A navigation path starts at the root. Use `include a.books.author;` to load
its descendants and `where exists a.books as b (b.id == @id);` to restrict
which authors qualify. The existence filter leaves the loaded collection intact.
The alias `b` is local to that predicate. An `inner join` or `left join`
exposes its alias to subsequent filters, projections and ordering.
Use `select MyDto { output_name: alias.field };` for flat rows and `distinct;`
to remove duplicates. Map nullable values from an outer join to `Option<T>`.

For reports, `group by` accepts a comma-separated list of keys. Use grouped
keys or `count_rows()`, `count(field)`, `count_distinct(field)`, `sum(field)`,
`avg(field)`, `min(field)` and `max(field)` in projections, ordering and
`having` comparisons. A projection containing only aggregates can omit
`group by` to summarize the entire input. Filters and bound values use the same
compiler as their fluent equivalents.

### Inspect a materialization before executing it

Call `inspect(QueryTerminal::All)` or `inspect(QueryTerminal::First)` on the same
builder you intend to execute. Inspection borrows the builder, compiles locally
and returns the effective SQL, including tenant and soft-delete predicates.
Errors from query construction and SQL compilation propagate before any database
access. Entity, typed DTO, grouped and included queries expose this API.
For a legacy partial projection executed with `all_as` or `first_as`, use
`inspect_as` on the row builder.

`plan.root.parameter_types[0]` describes `@P1`. Parameter values are omitted.
Joined loads have an empty `batches` list. For split loads, each entry describes
a navigation, its parent key, its maximum keys per batch and the SQL for **one**
parent key. The loader expands the final `IN` list to the actual key count.
An empty parent result skips that batch and its descendants. Nested entries use
keys returned by the preceding level. This is the ORM load plan, compiled before
SQL Server chooses indexes or physical join operators.

### Current consumer (compile-checked)

```no_run
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone)]
struct Author {
    #[orm(primary_key)]
    id: i64,
    #[orm(has_many(Book, foreign_key = author_id))]
    books: Collection<Book>,
}

#[derive(Entity, Debug, Clone)]
struct Book {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Author, column = id))]
    author_id: i64,
    #[orm(belongs_to(Author, foreign_key = author_id))]
    author: Navigation<Author>,
}

#[derive(FromRow)]
struct AuthorId { author_id: i64 }

#[derive(FromRow)]
struct Total { total: i32 }

async fn books_with_authors(books: &DbSet<Book>) -> Result<Vec<AuthorId>, OrmError> {
    query! {
        from b: Book in (books.query());
        inner join b.author as a;
        select AuthorId { author_id: a.id };
        distinct;
        order by a.id asc;
    }.all().await
}

async fn book_totals(books: &DbSet<Book>, minimum: i32) -> Result<Vec<Total>, OrmError> {
    query! {
        from b: Book in (books.query());
        group by b.author_id;
        having count_rows() >= @minimum;
        select Total { total: count_rows() };
        order by count_rows() desc, b.author_id asc;
    }.all().await
}

async fn inspect_then_fetch(authors: &DbSet<Author>) -> Result<Vec<Author>, OrmError> {
    let query = authors.query().include(Author::Books);
    let plan = query.inspect(QueryTerminal::All)?;
    assert_eq!(plan.batches[0].navigation, "books");
    assert!(plan.batches[0].max_parent_keys > 0);
    query.all().await
}

async fn macro_page(authors: &DbSet<Author>, minimum: i64, page: u64) -> Result<Vec<Author>, OrmError> {
    let base = authors.query().filter(Author::fields().id.gt(0));
    query! {
        from a: Author in (base);
        where a.id >= @minimum;
        include a.books;
        order by a.id asc;
        page @page size 20;
    }.all().await
}

async fn author_page(authors: &DbSet<Author>, minimum_id: Option<i64>) -> Result<(i64, Vec<Author>), OrmError> {
    let f = Author::fields();
    let mut base = authors.query().include(f.books);
    if let Some(id) = minimum_id {
        base = base.filter(f.id.gte(id));
    }
    let total = base.clone().count().await?;
    let rows = base.order_by(f.id.asc()).paginate(PageRequest::new(1, 20)).all().await?;
    Ok((total, rows))
}

async fn authors_with_books(authors: &DbSet<Author>, book_id: i64) -> Result<Vec<Author>, OrmError> {
    let a = Author::fields();
    let b = Book::fields();
    authors.query()
        .where_has_relation(a.books, b.id.eq(book_id))?
        .include(a.books.then(b.author))
        .order_by(a.id.asc())
        .all().await
}

async fn totals(books: &DbSet<Book>) -> Result<Vec<Total>, OrmError> {
    let b = Book::fields();
    let count = AggregateExpr::count_all();
    books.query().composed()
        .group_by(b.author_id)
        .filter(b.id.gt(0))
        .select_as::<Total>(count.as_("total"))
        .order_by(count.desc())
        .paginate(PageRequest::new(1, 20))
        .all().await
}

async fn legacy(authors: &DbSet<Author>, books: &DbSet<Book>) -> Result<(), OrmError> {
    let _: Option<Book> = books.query().include(Book::Author.joined()).first().await?;
    let _: Vec<Author> = authors.query().include(Author::fields().books.joined()).all().await?;
    let page = PageRequest::new(2, 10);
    let _: Option<AuthorId> = books.query().select(Book::id).select(Book::author_id)
        .order_by(Book::id.asc()).take(1).paginate(page).first_as().await?;
    let _: Vec<Total> = books.query().order_by(Book::id.asc()).paginate(page)
        .group_by(Book::author_id)?.select_aggregate(AggregateProjection::count_as("total"))
        .all_as().await?;
    Ok(())
}
```
