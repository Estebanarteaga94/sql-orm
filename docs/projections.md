# Typed Projections

A projection selects specific columns or expressions from SQL Server and maps them to a DTO that implements `FromRow`.

See also [Core concepts](core-concepts.md).

For example, use `Department::id.aliased("dept").as_("department")` when projecting an employee and its department after a left join. The table alias `dept` selects the joined source. The output alias `department` identifies the DTO field, whose type is `Option<i64>` because a department may be absent. [Compiled consumer](../crates/sql-orm/tests/ui/relationship_methods_valid.rs)

A projection can also filter and paginate. The SQL snapshot for active users whose name contains “a” binds `true`, `"%a%"`, offset `10`, and page size `10` as `@P1` through `@P4`. The integration test also reads the projected aliases from SQL Server. [SQL, bindings and DTO assertions](../crates/sql-orm/tests/stage18_public_projections.rs)

## Public Surface

The projection surface is available on `DbSetQuery<E>`:

- `select(...)`
- `all_as::<T>()`
- `first_as::<T>()`

On a plain `DbSetQuery<E>`, `all()` and `first()` materialize the full entity. For a partial selection, use `select_as::<Dto>(columns).all()` or the existing `select(columns).all_as::<Dto>()`.

An explicit entity projection must include every persisted column of the root
table under its mapped SQL name, including nullable columns. For example,
`users.query().select(User::id).first().await` returns a query compilation
error before acquiring a connection if the entity also maps `email`.
Use `first_as::<UserId>()` with an `id`-only DTO for this query. A computed
expression or joined column aliased as `email` cannot supply the root's
`email`. A complete selection can reorder the columns. The local development
version limits `first_as` to one row in SQL.

## Basic Example

```rust
use sql_orm::prelude::*;

#[derive(Debug, PartialEq, FromRow)]
struct UserSummary {
    id: i64,
    email: String,
}

let users = db
    .users
    .query()
    .select((User::id, User::email))
    .all_as::<UserSummary>()
    .await?;
```

`#[derive(FromRow)]` is the recommended DTO mapping path for projections. The derive reads each DTO field from a row column with the same name as the field, unless the field has an explicit alias with `#[orm(column = "...")]`.

## Aliases and Nullable Fields

Projection aliases are the contract between SQL Server results and DTO fields.

```rust
use sql_orm::prelude::*;

#[derive(Debug, PartialEq, FromRow)]
struct UserCard {
    id: i64,
    #[orm(column = "email_address")]
    email: String,
    display_name: Option<String>,
}

let cards = db
    .users
    .query()
    .select((
        User::id,
        SelectProjection::expr_as(sql_orm::query::Expr::from(User::email), "email_address"),
        SelectProjection::expr_as(sql_orm::query::Expr::from(User::email), "display_name"),
    ))
    .all_as::<UserCard>()
    .await?;
```

Rules:

- field names are used as aliases by default;
- `#[orm(column = "...")]` lets a DTO field read from a different projection alias;
- `Option<T>` fields materialize `NULL` as `None`;
- `Option<T>` fields also materialize a missing column as `None`, which is useful for DTOs shared across compatible projections;
- non-optional fields require the alias to exist and contain a compatible non-null value.

## AST Shape

The AST stores projections as `SelectProjection { expr, alias }`.

Rules:

- an empty projection keeps full-entity semantics and compiles as `SELECT *`;
- generated `EntityColumn<E>` projections receive a default alias equal to `column_name`;
- expression projections require an explicit alias;
- aliases must be stable, non-empty, and unique.

## SQL Compilation

`sql-orm-sqlserver` renders projected values with explicit aliases:

```sql
SELECT [dbo].[users].[id] AS [id], [dbo].[users].[email] AS [email]
FROM [dbo].[users]
```

The alias is part of the contract with `FromRow`: the DTO reads `"id"` and `"email"` rather than relying on driver-specific expression names.

## Expressions

Expressions need explicit aliases:

```rust
use sql_orm::prelude::*;
use sql_orm::query::SelectProjection;

#[derive(Debug, PartialEq, FromRow)]
struct UserEmailProjection {
    id: i64,
    #[orm(column = "email_lower")]
    email: String,
}

let rows = db
    .users
    .query()
    .select((
        User::id,
        SelectProjection::expr_as(
            sql_orm::query::Expr::function(
                SqlFunction::Lower,
                vec![sql_orm::query::Expr::from(User::email)],
            ),
            "email_lower",
        ),
    ))
    .all_as::<UserEmailProjection>()
    .await?;
```

The SQL Server compiler requires exactly one argument for `Lower`, `Upper`,
`Len`, `Trim`, `Year`, `Month` and `Day`. A missing or extra argument produces
an `OrmError::Compile` before execution, including inside a nested expression.
For `Expr::unsafe_function(name, args)`, the compiler checks the function
identifier and compiles each argument. SQL Server resolves its signature.

### Operand types in fluent filters

When preparing a `DbSet` query, the ORM checks `WHERE` and `JOIN ON`
predicates against the root entity and the entities supplied to typed joins
and navigation joins. Aliases identify the source of each column. For example,
given an integer `Payment::amount`, `.filter(Payment::amount.gt(3_i32))`
accepts the numeric operand and `.filter(Payment::amount.contains("3"))`
returns a compile-kind ORM error when preparing the query. This happens
before acquiring the connection.

Numeric widths can be compared, as can date and timestamp values. Text
patterns require text operands. Explicit null equality and inequality keep
their null-test semantics. A manual AST join without entity metadata, a
custom SQL type, or the result of an unsafe function can have an unknown
operand type. SQL Server resolves those types.

The same operand rules apply to expressions in the final projection, group
keys, aggregate ordering and `HAVING`. For example, `SUM` and `AVG` require
numeric inputs. A comparison of `COUNT(*)` with a text value in `HAVING`
fails during query preparation. Both first-row and all-row terminals check
the expressions they execute. A preceding projection is discarded for
`count()`, `exists()` and scalar aggregates.

For a manually constructed AST, register the joined sources and compile
through `ReadOperandTypes`. For example, if `query` is a `SelectQuery`
rooted at `Customer` with an `Order` join aliased as `o`:

```rust
use sql_orm::sqlserver::ReadOperandTypes;

let mut types = ReadOperandTypes::for_entity::<Customer>();
types.bind_join::<Order>(Some("o"));
let compiled = types.compile_select(&query)?;
```

Use `compile_aggregate` for a grouped AST. Both compilation methods also
have a `_first` variant that applies first-row pagination.

## Joins and Aliases

Projections can select columns from explicitly joined tables. Use
`column.aliased("alias")` together with aliased joins when a query references
the same table more than once, uses a self-join, or needs stable DTO aliases.

Current limits:

- aliases are explicit; the query builder does not assign table aliases automatically;
- if two projected columns share the same `column_name`, assign an explicit
  projection alias to one of them with `SelectProjection::expr_as(...)`.

This avoids ambiguous DTOs for common names such as `id`, `created_at`, or `name`.

## SQL Projections vs. In-Memory `map`

This is an in-memory transformation:

```rust
let summaries = db
    .users
    .query()
    .all()
    .await?
    .into_iter()
    .map(|user| UserSummary {
        id: user.id,
        email: user.email,
    })
    .collect::<Vec<_>>();
```

It is valid when the business flow needs full entities, but it is not a SQL projection. SQL Server still returns all selected entity columns.

Use SQL projections when you want to reduce row width, avoid materializing unused fields, or map directly into read DTOs.

## Runtime Filters

Projections reuse the effective `DbSetQuery` path. Mandatory tenant filters and soft-delete visibility for the root entity still apply before SQL compilation and execution.

Raw SQL remains different: `raw<T>()` does not apply ORM runtime filters automatically.

## Navigation Boundaries

Projection DTOs and navigation loading are intentionally separate. A query that
uses `include(...)` materializes root entities and
attaches `Navigation<T>` or `Collection<T>` values. It does not expose
`select(...)`, `all_as::<T>()` or `first_as::<T>()`.

Use `select(...).all_as::<T>()` for flat SQL DTOs. Use `include(...)` for entity graphs. If a DTO needs data from related tables,
build an explicit join and projection with aliases instead of expecting
navigation wrappers to be populated.

Both include builders accept a preceding selection of exactly the mapped root
columns. They check it when the include is added, then expand it with the
related entity columns. A partial selection or an extra projected value
returns an error at the include call.

## FromRow Derive Limits

`#[derive(FromRow)]` for projection DTOs is intentionally small:

- only structs with named fields are supported;
- tuple structs and unit structs are rejected at compile time;
- the only supported field attribute is `#[orm(column = "...")]`;
- it does not infer SQL expressions, joins, or aggregate aliases;
- it does not generate query projections from the DTO shape.

Manual `impl FromRow` is still available for DTOs that need custom decoding logic.

## Projection shape on main

Choose `select_as::<Dto>(columns)` to carry the result type through the builder and finish with `all()` or `first()`. Existing callers can still use `select(columns).all_as::<Dto>()`. Includes load an entity graph. For a DTO containing fields from two tables, join the source and explicitly project its columns. [Builder implementation](../crates/sql-orm/src/dbset_query/composed.rs)

## Limits

- Automatic table aliases.
- Navigation-property projection.
- Automatic query projection generation from DTO definitions.

Self-joins are supported with explicit table aliases. Scalar and grouped
aggregations are implemented in the separate [aggregation API](aggregations.md).

## Validation

Coverage lives in:

- `crates/sql-orm/tests/stage18_public_projections.rs`
- `crates/sql-orm/tests/stage18_from_row_derive.rs`
- `crates/sql-orm/tests/ui/query_projection_public_valid.rs`
- `crates/sql-orm/tests/ui/from_row_projection_public_valid.rs`
- `crates/sql-orm/tests/ui/from_row_tuple_struct.rs`
- `crates/sql-orm/tests/ui/from_row_unit_struct.rs`
- `crates/sql-orm/tests/ui/from_row_unsupported_attr.rs`
- SQL compiler snapshot tests in `crates/sql-orm-sqlserver`
