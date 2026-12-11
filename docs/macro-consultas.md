<a id="consultas-con-query-uso-en-main-y-diseño-original"></a>

# Query macros on main and the original design

<a id="filtrar-órdenes-por-un-producto"></a>

## Find orders containing a product

On main, `where exists` selects qualifying orders, `include` loads their lines, products and payments, and `page` counts orders. Choose the terminal after the macro block.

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

Each returned order can also contain lines for other products. The [SQL Server fixture](../crates/sql-orm/tests/stage20/nested_paths.rs) compares the fluent and macro queries and counts database reads. Use the [fluent builder](diseno-constructor-consultas.md#query-on-main) and its `where_missing` method for absence on a nested path.

<a id="diseño-original"></a>

## Original design

The following sections preserve the proposed grammar, conceptual examples and acceptance criteria. For the syntax shipped on main, see the [tested macro examples](../README.md#query-builder).

<a id="consulta-de-una-entidad-con-relaciones"></a>

## Query an entity and its relationships

```rust
let book = query! {
    from l: Book in (db.books.query());
    where l.id == @id;
    include l.publisher, l.copies;
}
.first().await?;
```

The proposed expansion is ordinary Rust. The macro alias identifies the source, and the fields and relationships resolve against the generated book selectors.

```rust
let book = db.books.query()
    .filter(Book::id.eq(id))
    .include(Book::publisher)
    .include(Book::copies)
    .first().await?;
```

Before applying `?`, both forms return a result containing an optional book. The terminal limits roots and each returned book retains its full collection. A child path can continue from a copy to its branch. An invalid path should highlight the failing segment.

<a id="colecciones-condiciones-dinámicas-y-páginas"></a>

## Collections, dynamic filters and pages

```rust
let mut base = db.books.query();
if let Some(prefix) = prefix {
    base = base.filter(Book::title.starts_with(prefix));
}

let books = query! {
    from l: Book in (base);
    where exists l.copies as e (e.available == true);
    include l.copies.branch, l.reviews;
    order by l.id asc;
    page @number size 20;
}
.all().await?;
```

The macro accepts a builder with an existing optional filter. Existence lowers to a relationship predicate, paths to includes, and the page clause to `paginate(PageRequest::new(number, 20))`. Loading strategy and root pagination follow the same plan as a fluent query.

<a id="join-y-proyección-a-un-dto"></a>

## Join and project into a DTO

```rust
let summaries = query! {
    from l: Book in (db.books.query());
    left join l.publisher as ed;
    select BookSummary { id: l.id, title: l.title, publisher: ed.name };
    order by l.title asc;
}
.all().await?;
```

An alias distinguishes a joined source even when the same model appears twice. DTO field names become SQL output aliases for `FromRow`. The expansion corresponds to the [fluent join and projection](diseno-constructor-consultas.md#flat-queries-joins-and-reports).

<a id="reporte-con-agrupación"></a>

## Build a grouped report

```rust
let rows = query! {
    from p: Loan in (db.loans.query());
    where p.days > 0;
    group by p.branch_id;
    having count_rows() >= @minimum;
    select BranchSummary {
        branch_id: p.branch_id,
        loans: count_rows(),
        days: sum(p.days),
    };
    order by sum(p.days) desc;
}
.all().await?;
```

The sum is one aggregate expression reusable in the projection and ordering. Expansion uses the same grouping, HAVING and DTO rules as the [fluent report](diseno-constructor-consultas.md#flat-queries-joins-and-reports). The ORM compiler generates SQL and assigns parameters.

<a id="gramática-inicial-y-parámetros"></a>

## Proposed grammar and parameters

| Construct | Meaning |
| --- | --- |
| `from alias: Model in (expression);` | One required root. Evaluate the Rust expression once and check its builder type. |
| `where predicate;`, `having predicate;` | Combine successive predicates in their scope with AND. Support parentheses, negation, comparisons, conjunction and disjunction, in descending precedence. |
| `@name`, `@{expression}` | Bind Rust values and data literals. Evaluate once per occurrence. Compute a shared side effect before the block. |
| `x is null`, `x is not null`, `x in @values` | Use the builder's null and membership rules. Choose dynamic structural elements, such as columns or ordering, from typed Rust expressions. |
| `where exists a.rel as b (predicate);` | Filter roots. The target alias is local to the predicate. |
| `include a.path, a.other;` | Accumulate relationship loads. Dotted paths traverse metadata. Expansion and plan construction perform no I/O. |
| `inner join a.rel as b;`, `left join a.rel as b;` | Introduce a source alias. For a custom ON predicate, pass a prebuilt query as the root. Exposing its aliases to the macro requires an explicit binding. |
| `group by expr, ...;`, `select Dto { field: expr, ... };`, `distinct;` | Select groups or DTO rows with unique output names. Aggregate operations share the AST contract. |
| `order by expr asc, expr desc;`, `take value;`, `page number size count;` | Append ordering and request a result window. Use the builder's rules for limits, tie-breakers and incompatible windows. |

End each clause with a semicolon and declare names before use. Filter, ordering and include clauses compose according to the result shape. The original plan enabled grammar incrementally as the corresponding fluent operations became available.

<a id="implementación-y-diagnósticos"></a>

## Implementation and diagnostics

1. Use the derive's typed field and navigation descriptors to check source, target and operand types.
2. Parse tokens with `syn`, emit Rust with `quote` and preserve source spans. Resolve the facade when the consumer renames the dependency and use hygienic temporary names.
3. Diagnose invalid syntax, duplicate or unknown aliases, incompatible windows and obvious result-shape conflicts. Leave Rust type errors and dynamic combinations to the common validators. A graph-to-DTO diagnostic should point readers to a join.
4. Generate facade expressions and plans. Use existing parameter binding, tenant and soft-delete policies, transactions, loading and materialization. Both interfaces share the SQL compiler.

<a id="pruebas-de-equivalencia-para-aceptar-la-macro"></a>

## Equivalence tests

| Case | Expected evidence |
| --- | --- |
| Book by key with a publisher and copies | Compare result types and roots for a missing book, a book with no copies and one with twelve. |
| Page with sibling collections and a nested path | Compare plans, statement SQL and binds, batch reads and graphs, including empty pages and policy-hidden targets. |
| Outer-join DTO and grouped branch report | Check aliases, nullability, aggregate types, rows and final parameter order for filters and HAVING. |
| Parameters and mixed composition | A quoted value stays bound. Count evaluations per occurrence and retain fluent filters before and after the macro. |
| Errors | Compile fixtures for invalid relationships, duplicate or missing aliases, incompatible operands and graph/DTO mixing. Compare dynamic errors before execution. |
| External consumer | Compile with a renamed dependency, models in a separate module and local names resembling macro temporaries. |

The original delivery plan stabilized the builder first, added filters and includes next, and extended joins, DTOs and grouping after their fluent equivalents passed contract tests. Both forms must compose with the same semantics.
