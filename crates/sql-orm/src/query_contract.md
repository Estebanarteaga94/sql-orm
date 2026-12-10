
## Query composition contract (API-001)

The **current** column describes the development checkout. The **target** column
specifies the additive API for later implementation. Existing applications keep
their `.query()` calls and published signatures. The typed relation
entry `.with(Relation)` infers the target and cardinality from the
descriptor while keeping `include::<Target>("name")?` callable as written.

With the prelude imported, `Order::fields()` exposes each mapped column with its
Rust type and each navigation with its source, target and cardinality. For
example, `query.where_has_relation(Order::fields().customer, Customer::fields().name.eq(name))?`
accepts a borrowed `&str`. It returns the same builder shape, including when
used after a single or collection include. Typed comparisons share the SQL
compiler and parameter binding path with existing column predicates.

Chain descriptors with `then` to load descendants. A shared prefix is fetched
once. The loader visits each depth in batches on the same connection and
attaches the graph after every batch succeeds. `where_has_path` filters roots
by a correlated existence check. `filter_included` restricts the last
selected edge. `inner_join_relation` and `left_join_relation` use the mapped
keys and apply destination tenant and soft-delete predicates in each join’s
ON clause. Use `relation.aliased("manager")` for repeated table sources.

| Call | Current builder | Target composition |
| --- | --- | --- |
| Include a relationship | Singular `include` returns a graph builder with `first/all`. Collection `include_many` returns a builder with `first/all`. Both can chain further independent root navigations through batched reads. Legacy includes reject duplicate paths. Typed `with` loads each direct path once and keeps `filter/order_by/paginate/first/all/count` available. | `with` preserves entity terminals, filters, ordering and root pagination. Paths accumulate. Identical paths load once. Conflicting settings identify the path in the error. |
| Select fields | `select(a).select(b)` selects `b`. `all_as::<D>/first_as::<D>` decode a DTO. Entity terminals validate all mapped root columns. | `select_as::<D>(fields)` establishes a DTO shape with `all/first`. Reject a second projection and combining a DTO with a graph in either order. Dynamic callers assemble the complete field list first. |
| Group rows | `group_by(keys)?` retains joins, row filters and root policies. The grouped builder accepts further row filters and joins. It drops earlier projection, order and pagination. `select_aggregate` sets the fields for `all_as/first_as`. | Grouping opens a scope for group keys, aggregates, `having`, group ordering and a group window. Row filters and joins address input rows on either side of `group_by`. Reject a preceding projection, order or window that would be lost. Grouping a page requires an explicit subquery. |
| Set a window | After `with`, a second root window fails before I/O. On legacy chains, each `take`, `limit` or `paginate` replaces the previous window where those methods are available. A paginated SELECT requires ordering. A collection window selects roots first and uses their primary key to break ties. | One window per scope. Reject two windows, including `take(n).paginate(page)`. Page entity graphs by ordered root identities and load every visible child of those roots. |
| Fetch the first result | `first` and `first_as` return `Result<Option<_>, OrmError>`. The singular include supports `first`. A collection include loads the visible children of the first ordered root. | `first` returns one entity, graph root, projected row or group DTO according to shape. Preserve an existing page offset. An absent root yields `None`; a root with zero children yields `Some(root)` with a loaded empty collection. |

Repeated row filters combine with AND. Explicit joins add row sources and can
change cardinality. Ordering terms accumulate in call order. On a typed
graph, counting uses the filtered roots and explicit joins before pagination,
excluding joins added solely to load a relationship. DTOs represent flat rows.
A grouped DTO selects keys and aggregates; row filtering belongs to WHERE and
group filtering to HAVING.

**Compatibility boundary.** Replacement semantics remain available on the
legacy builder. Strict rules need a distinguishable builder mode from the
first ambiguous call. A proposed opt-in spelling is `query().composed()` for
chains starting with ordinary methods such as `take` or `group_by`. Starting
with a typed entry such as `query().with(...)` selects that mode directly.
This preserves the meaning of existing `query().paginate(p).group_by(k)?`
calls. New builders should reject incompatible shapes through the type system
where possible and report value-dependent conflicts before database access.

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

async fn author_page(authors: &DbSet<Author>, minimum_id: Option<i64>) -> Result<(i64, Vec<Author>), OrmError> {
    let f = Author::fields();
    let mut base = authors.query().with(f.books);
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
        .with(a.books.then(b.author))
        .order_by(a.id.asc())
        .all().await
}

async fn legacy(authors: &DbSet<Author>, books: &DbSet<Book>) -> Result<(), OrmError> {
    let _: Option<Book> = books.query().include::<Author>("author")?.first().await?;
    let _: Vec<Author> = authors.query().include_many::<Book>("books")?.all().await?;
    let page = PageRequest::new(2, 10);
    let _: Option<AuthorId> = books.query().select(Book::id).select(Book::author_id)
        .order_by(Book::id.asc()).take(1).paginate(page).first_as().await?;
    let _: Vec<Total> = books.query().order_by(Book::id.asc()).paginate(page)
        .group_by(Book::author_id)?.select_aggregate(AggregateProjection::count_as("total"))
        .all_as().await?;
    Ok(())
}
```

### Target examples (design only)

```text
books.query().select_as::<AuthorId>(Book::author_id).first().await?
books.query().composed().group_by(Book::author_id).filter(Book::id.gt(0))
    .select_as::<Total>(count_as("total")).all().await?
```

The first chain returns one flat DTO. The second filters input books before
computing one total per author. Both projections are planned for API-005.
