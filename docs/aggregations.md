# Typed Aggregations

On main, queries support scalar aggregates, `count_distinct` on one expression, grouped DTOs and aggregate comparisons in `having`. For a grouped report, select group keys and aggregate values into a DTO. [SQL Server integration tests](../crates/sql-orm/tests/stage24_public_aggregations.rs)

## Grouped report on main

To page customers by spend, filter the input orders, group them by customer and use `having` for the minimum group total:

```rust
#[derive(FromRow)]
struct CustomerSpend {
    customer_id: i64,
    spend: Option<i64>,
}

let f = AggregateOrder::fields();
let spend = f.total_cents.sum_expr();
let page = db.orders.query().composed()
    .group_by(f.customer_id)
    .select_as::<CustomerSpend>((f.customer_id, spend.as_("spend")))
    .filter(f.active.eq(true))
    .having(spend.clone().gte(SqlValue::I64(1500)))
    .order_by(spend.desc())
    .paginate(PageRequest::new(2, 1));
let rows = page.all().await?;
```

The active orders total 3,000 cents for customer 10 and 1,500 for customer 20. Customer 30's order is inactive and is excluded before grouping. Both remaining groups meet the bound of 1,500; page two, of size one, returns customer 20 with `Some(1500)`. Add a unique group key as a second ordering criterion when totals can tie. On a composed DTO query, `inspect(QueryTerminal::All)` checks the SQL and parameter types without executing it. [Executable report and seed data](../crates/sql-orm/tests/stage24_public_aggregations.rs)

## Goals

- Keep the public API on the root `sql-orm` crate.
- Keep aggregate intent in `sql-orm-query` as neutral AST.
- Keep SQL Server syntax generation in `sql-orm-sqlserver`.
- Keep execution in `sql-orm-tiberius` through existing compiled-query paths.
- Preserve mandatory root-entity `tenant` and `soft_delete` filters before
  aggregate compilation.
- Support scalar aggregates first, then grouped aggregates materialized through
  `FromRow` DTOs.

## Non Goals

- Do not add multi-database aggregation abstractions.
- Do not generate SQL directly from `sql-orm` or `sql-orm-query`.
- Do not attach navigation wrappers or materialize entity graphs from grouped
  aggregate queries.
- Do not infer hidden joins from navigation properties for aggregations. Joins
  remain explicit or use the existing fallible navigation join helpers.
- Do not implement window functions, rollups, cubes, or
  provider-specific advanced aggregate syntax in the first cut.

## Scalar API

`DbSetQuery<E>` exposes count, existence and scalar aggregate methods:

```rust
let total_users = db.users.query().count().await?;
let customer_count = db.orders.query().count_distinct(Order::customer_id).await?;
let has_users = db.users.query().exists().await?;
let has_users_alias = db.users.query().any().await?;

let total_cents = db
    .orders
    .query()
    .filter(Order::status.eq("paid".to_owned()))
    .sum::<i64>(Order::total_cents)
    .await?;

let average_tax_rate = db
    .orders
    .query()
    .avg::<f64>(Order::tax_rate)
    .await?;

let first_created_at = db
    .orders
    .query()
    .min::<chrono::NaiveDateTime>(Order::created_at)
    .await?;

let last_created_at = db
    .orders
    .query()
    .max::<chrono::NaiveDateTime>(Order::created_at)
    .await?;
```

Public signatures, with the common entity policy bounds shown:

```rust
impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQuery<E> {
    pub async fn count(self) -> Result<i64, OrmError>;
    pub async fn exists(self) -> Result<bool, OrmError>;
    pub async fn any(self) -> Result<bool, OrmError>;

    pub async fn sum<T>(self, column: impl Into<Expr>) -> Result<Option<T>, OrmError>
    where
        T: SqlTypeMapping + Send;

    pub async fn avg<T>(self, column: impl Into<Expr>) -> Result<Option<T>, OrmError>
    where
        T: SqlTypeMapping + Send;

    pub async fn min<T>(self, column: impl Into<Expr>) -> Result<Option<T>, OrmError>
    where
        T: SqlTypeMapping + Send;

    pub async fn max<T>(self, column: impl Into<Expr>) -> Result<Option<T>, OrmError>
    where
        T: SqlTypeMapping + Send;
}
```

Return rules:

- `count()` returns `i64` and never `Option<i64>`.
- `exists()` and `any()` return `bool`; `any()` is an alias for `exists()`.
- `sum`, `avg`, `min` and `max` return `Option<T>` because SQL Server can
  return `NULL` for empty filtered sets and for nullable expressions.
- The caller chooses `T` explicitly because current `EntityColumn<E>` values do
  not carry the Rust field type at the type level.

The scalar materializer is intentionally strict: `T` must match the
`SqlValue` shape returned by the Tiberius adapter after SQL Server has applied
its aggregate type rules. `NULL` is handled before `SqlTypeMapping` and becomes
`Ok(None)`.

| SQL Server aggregate result shape | Expected Rust `T` |
| --- | --- |
| `int`, `smallint`, `tinyint` values exposed as `SqlValue::I32` | `i32` |
| `bigint` values exposed as `SqlValue::I64` | `i64` |
| `float` values exposed as `SqlValue::F64` | `f64` |
| `decimal` / `numeric` / `money` values exposed as `SqlValue::Decimal` | `rust_decimal::Decimal` |
| `nvarchar` values exposed as `SqlValue::String` | `String` |
| `date` values exposed as `SqlValue::Date` | `chrono::NaiveDate` |
| `datetime2` / compatible datetime values exposed as `SqlValue::DateTime` | `chrono::NaiveDateTime` |
| SQL `NULL` from an empty filtered set or nullable expression | outer `Option<T>::None` |

For grouped DTOs, use `Option<T>` fields for aggregate aliases that can be
`NULL`. Manual `FromRow` implementations should read those aliases with
`row.try_get_typed::<Option<T>>("alias")?.flatten()`; `#[derive(FromRow)]`
uses the same nullable contract for optional fields.

The `count()` facade accepts the driver's integer count and returns `i64`.
A DTO reading SQL `COUNT(*)` directly should use `i32` for that alias, or a
manual mapper accepting `SqlValue::I32` and converting it. Deriving `FromRow`
for an `i64` DTO field does not perform that conversion automatically.

`count()` is implemented on the aggregate query path. It preserves joins and
effective filters and counts joined rows, not distinct roots. Scalar aggregate
operations ignore projection, ordering and pagination; `exists/any` do the
same. On the development branch, `count_distinct(expr)` counts the distinct
non-null values of one expression, including a root key after a join.
For a grouped result, use `AggregateProjection::count_distinct_as(expr, "total")`.
A grouped DTO maps the SQL Server count to `i32`, as with `COUNT(*)`.
Counts over limited subqueries or distinct multi-column projections remain pending.

## Grouped API

Grouped aggregates use a separate builder returned from `group_by(...)`.
The builder does not expose `all()` or `first()` for full entities.

```rust
#[derive(Debug, FromRow)]
struct OrderTotals {
    customer_id: i64,
    order_count: i32,
    total_cents: Option<i64>,
}

let rows = db
    .orders
    .query()
    .filter(Order::status.eq("paid".to_owned()))
    .group_by(Order::customer_id)?
    .select_aggregate((
        AggregateProjection::group_key(Order::customer_id),
        AggregateProjection::count_as("order_count"),
        AggregateProjection::sum_as(Order::total_cents, "total_cents"),
    ))
    .all_as::<OrderTotals>()
    .await?;
```

Public types:

```rust
pub struct DbSetGroupedQuery<E: Entity> { /* opaque */ }

pub trait GroupByExpressions {
    fn into_group_by_expressions(self) -> Vec<Expr>;
}

pub trait AggregateProjections {
    fn into_aggregate_projections(self) -> Vec<AggregateProjection>;
}

pub struct AggregateProjection {
    pub expr: AggregateExpr,
    pub alias: &'static str,
}

pub enum AggregateExpr {
    Binary { left: Box<Self>, op: BinaryOp, right: Box<Self> },
    GroupKey(Expr),
    CountAll,
    Count(Expr),
    CountDistinct(Expr),
    Sum(Expr),
    Avg(Expr),
    Min(Expr),
    Max(Expr),
}
```

Public builder shape (signatures only):

```rust
impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQuery<E> {
    pub fn select_aggregate<P: AggregateProjections>(self, projection: P)
        -> Result<DbSetGroupedQuery<E>, OrmError>;

    pub fn group_by<G>(self, group_by: G) -> Result<DbSetGroupedQuery<E>, OrmError>
    where
        G: GroupByExpressions;
}

impl<E: Entity> DbSetGroupedQuery<E> {
    pub fn select_aggregate<P>(self, projection: P) -> Self
    where
        P: AggregateProjections;

    pub fn try_select_aggregate<P>(self, projection: P) -> Result<Self, OrmError>
    where
        P: AggregateProjections;

    pub fn having(self, predicate: AggregatePredicate) -> Self;
    pub fn order_by(self, order: AggregateOrderBy) -> Self;
    pub fn limit(self, limit: u64) -> Self;
    pub fn take(self, limit: u64) -> Self;
    pub fn paginate(self, request: PageRequest) -> Self;

    pub async fn all_as<T>(self) -> Result<Vec<T>, OrmError>
    where
        T: FromRow + Send;

    pub async fn first_as<T>(self) -> Result<Option<T>, OrmError>
    where
        T: FromRow + Send;
}
```

`GroupByExpressions` supports the existing projection forms:
single expression, tuple, array, and `Vec`. Empty groups are rejected early.

`AggregateProjections` supports a single projection,
tuple, array, and `Vec`.

## Projection Rules

- Every aggregate expression must have an explicit non-empty alias.
- Group key projections may use their column name as the default alias when the
  expression is an entity column.
- Non-column group key expressions require an explicit alias.
- `try_select_aggregate(...)` rejects empty projection lists, empty aliases and
  duplicate aliases before execution. `select_aggregate(...)` remains as the
  infallible builder for compatibility, and the compiler still validates the
  same conditions before SQL rendering.
- Grouped queries require at least one group key and at least one projection.
- Projected non-aggregate expressions must appear in `group_by(...)`; the same
  rule applies to group-key expressions used in `HAVING` and aggregate
  `ORDER BY`.
- Non-aggregate column expressions on the right side of `HAVING` comparisons
  must also be grouped.
- Aggregate projection aliases are the contract consumed by `FromRow` DTOs.

The first cut uses runtime validation with clear `OrmError` messages inside
the builder/compiler. Compile-time rejection can be added only where the type
system already has enough information without creating a proc-macro DSL.

## Having

`HAVING` compares an aggregate expression or group key with an ordinary
expression. Use the explicit `AggregatePredicate` constructors:

```rust
let rows = db
    .orders
    .query()
    .group_by(Order::customer_id)?
    .select_aggregate((
        AggregateProjection::group_key(Order::customer_id),
        AggregateProjection::count_as("order_count"),
        AggregateProjection::sum_as(Order::total_cents, "total_cents"),
    ))
    .having(AggregatePredicate::gt(
        AggregateExpr::count_all(),
        SqlValue::I32(1),
    ))
    .all_as::<OrderTotals>()
    .await?;
```

### Computed totals and ungrouped reports

Use Rust arithmetic operators on `AggregateExpr` and assign each projected
result its DTO column name. Call `select_aggregate` directly on the root query
to fetch the totals together in one SELECT.

```rust
let sales = AggregateExpr::sum(Order::sales_cents);
let costs = AggregateExpr::sum(Order::cost_cents);
let report = db.orders.query()
    .filter(Order::active.eq(true))
    .select_aggregate((
        AggregateProjection::count_as("orders"),
        sales.clone().alias("sales"),
        (sales.clone() - costs.clone()).alias("profit"),
    ))?
    .first_as::<SalesReport>().await?;
```

For a per-customer report, call `group_by(Order::customer_id)?` before
projecting. Add `.having(sales.gt(costs))` to return profitable groups.
Comparisons also accept bound values such as `SqlValue::I64(1000)`.
Aggregate expressions can be used in aggregate ordering.

An ungrouped aggregate over empty input produces one row before any HAVING or
pagination. COUNT returns zero. SUM returns NULL for empty or all-NULL input.
Arithmetic propagates NULL. Aggregate division compiles to
`numerator / NULLIF(denominator, 0)`, so a zero denominator also yields NULL.
Use nullable DTO fields for these results. SQL Server determines arithmetic
types: summing BIGINT produces BIGINT and dividing integer totals truncates
the fractional part. COUNT(*) yields INT. Arithmetic between aggregates
requires numeric operands. An aggregate function takes a row expression;
combine two aggregate results with an operator.

## Policies, Joins, and Includes

- Root `tenant` and `soft_delete` filters are applied before aggregation.
- Joins configured before `count`, `exists`, scalar aggregates or `group_by`
  are preserved in the aggregate query AST.
- Use an inferred relationship join
  such as `left_join_relation(relation.aliased("alias"))`, followed by
  aliased columns like `T::column.aliased("alias")` in `group_by`,
  `select_aggregate`, `having`, `order_by` or scalar aggregate expressions.
- `group_by` over an aliased column does not infer a join. If the alias was not
  added to the query before execution, the local compiler rejects the missing table source before execution.
- Manual joins do not receive automatic `tenant` or `soft_delete` filters for
  joined entities in this first cut, matching the current query-builder limit.
- An include graph supports `count`, `count_distinct`, `exists` and `any`. Use the grouped builder for aggregate projections.
  Entity graph loading and aggregate DTO materialization remain separate.
- Projection `select(...)` and grouped aggregate `select_aggregate(...)` are
  separate routes.

`group_by` preserves sources, joins and effective filters but resets previous
projection, ordering and pagination. Configure group ordering/pagination
afterward. You can call `filter` and the same manual or navigation join methods
before or after `group_by`. Both forms constrain the rows entering the aggregate.
Use `having` to select groups by their totals.

```rust
let totals = db.users.query()
    .group_by(User::id)?
    .try_inner_join_navigation(User::fields().orders.aliased("o"))?
    .filter(Order::total_cents.aliased("o").gt(0_i64))
    .select_aggregate((
        AggregateProjection::group_key(User::id),
        AggregateProjection::count_as("orders"),
    ))
    .having(AggregatePredicate::gte(AggregateExpr::count_all(), SqlValue::I32(2)))
    .order_by(AggregateOrderBy::asc(AggregateExpr::group_key(User::id)))
    .paginate(PageRequest::new(1, 20))
    .all_as::<UserOrderCount>().await?;
```

This returns users with at least two positive-value orders. The DTO maps
`id` and `orders`. Root visibility applies once. For a left join, put
conditions on optional joined rows in the join's `on` predicate when roots
without matches should be retained.

The local grouped `first_as` limits the result to one group in SQL, preserving any page offset.

## SQL Server Compilation Expectations

The SQL Server compiler owns SQL rendering:

- `COUNT(*) AS [count]`
- `CASE WHEN EXISTS (...) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END AS [exists]`
- `SUM(...) AS [alias]`
- `AVG(...) AS [alias]`
- `MIN(...) AS [alias]`
- `MAX(...) AS [alias]`
- `GROUP BY ...`
- basic `HAVING ...`

Parameter order must follow the same rule as existing queries: predicates and
expressions are compiled deterministically into `@P1`, `@P2`, ...

## Validation

Existing coverage includes compiler snapshots in `sql-orm-sqlserver`, builder
unit tests in `crates/sql-orm/src/dbset_query.rs`, public fixtures
`query_aggregates_public_valid.rs` / `query_aggregates_public_invalid.rs`, and
`crates/sql-orm/tests/stage24_public_aggregations.rs`.

The runtime fixture requires `SQL_ORM_TEST_CONNECTION_STRING`; a skipped test
is not runtime validation. New acceptance cases and dependencies are recorded
in QRY-009, QRY-015 and QRY-016. Keep current behavior and proposed API examples
distinct until their implementation and checks are complete.
