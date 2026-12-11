<a id="extensiones-del-constructor-de-consultas"></a>

# Query builder extensions

<a id="decisión-de-alcance"></a>

## Scope decision

[QRY-017](query-construction-tasks.md#qry-017) evaluated six capabilities. Main includes typed fields and nested includes. CASE expressions, CTEs, SQL window functions and UNION remain fluent API proposals. Proposed names illustrate the design. [Current builder](query-builder.md) · [Compatibility contract](../crates/sql-orm/src/query_contract.md)

| Capability | Starting point | Decision |
| --- | --- | --- |
| Field-typed columns | Entity columns identified their entity and the compiler checked operands against metadata. | Prioritize typed selectors in API-002 and reuse them for macros and relationships. |
| Nested includes | QRY-011 through QRY-013 provided batch loading, root pagination and sibling includes. | Deliver child-to-grandchild traversal in API-004 after typed direct includes. |
| CASE | The AST supports expressions and aggregate composition. | Defer conditional classification until required by a report. |
| CTE | Existence and membership subqueries already introduce scopes. | Defer until a report needs a named projected source. |
| Window functions | Rows and groups can be ordered and paginated. | Defer partitioned ranking and running totals. |
| UNION | Queries can already project DTOs and use DISTINCT. | Defer combining compatible projections into one paginated set. |

SQL Server 2022 Developer tests covered P1 regressions, complete collections after root pagination and aggregate comparisons. [API-002](tareas-mejoras-orm.md#api-002) provides typed fields and relationships. API-004 adds nested paths and navigation joins. The four SQL extensions below have separate acceptance criteria.

<a id="columnas-con-tipo-de-campo"></a>

## Field-typed columns

Derive generates `Field<E, T>` columns and `Relation<Source, Target, Cardinality>` navigations. Import the prelude and use `Entity::fields()`. A model with a conflicting field name can qualify the trait as `<Entity as EntityFields>::fields()`.

This example filters invoices by amount and customer name on one builder. A borrowed string works for the name. Derive resolves physical columns and foreign keys.

```rust,ignore
let invoice = Invoice::fields();
let customer = Customer::fields();
let rows = db.invoices.query()
    .filter(invoice.amount.gt(minimum_amount))
    .where_has_relation(invoice.customer, customer.name.starts_with(name))?
    .order_by(invoice.id.asc())
    .all().await?;
```

`where_has_relation` infers its target even after includes. An aliased field retains its type. Optional fields support null tests and comparison with `None` or a value of the inner type. Existing selectors such as `Invoice::id` compose in the same chain.

| API-002 area | Acceptance |
| --- | --- |
| AST and metadata | Lower selectors to existing column references, expressions and binds. Preserve distinct SQL column names for fields of the same Rust type. |
| Compiler | Preserve scope, arity and metadata validation for dynamic expressions and joins. Compare SQL, bind types and order across equivalent queries. |
| API and derive | Handle renamed fields and existing symbols. Compile borrowed text and a legacy consumer, and reject invalid types. Check optional fields and nulls. |
| Runtime | Compare rows across both APIs with a root alias, two tenants, nulls and soft-deleted rows. Both paths use root policies. |

<a id="includes-anidados"></a>

## Nested includes

Include a direct relationship and continue with filters, ordering, pagination or a terminal. Add another include for a sibling branch. The ORM reads roots first, then reads children per relationship and batch of keys. Repeated descriptors reuse the load. A missing root produces `None` and an unmatched collection is empty.

Clone the filtered query to count before pagination. Explicit joins can multiply rows. Use `count_distinct(Order::fields().id)` for unique orders. A graph page counts root identities.

A page of orders can load visible items, the optional product on each item and sibling payments. Each path carries its source, target and cardinality. Use `include` for a branch and `then` for another hop.

The product hop starts at the item. The existence predicate qualifies orders without trimming the visible items that are loaded.

```rust,ignore
let order = Order::fields();
let item = Item::fields();
let orders = db.orders.query()
    .where_has_relation(order.items, item.quantity.gt(5_i64))?
    .include(order.items.then(item.product))
    .include(order.payments)
    .order_by(Order::id.asc())
    .paginate(page)
    .all().await?;
```

Reuse a complete path in an existence query. Batched loads follow the path one level at a time. Use `include_filtered` to limit the children on the selected edge. [Navigation guide](navigation.md)

For a flat projection, `left_join_relation` and `inner_join_relation` apply each target's policies in ON. The default alias comes from its navigation. Specify aliases per segment when necessary and use those aliases on projected columns.

| API-004 area | Acceptance |
| --- | --- |
| Metadata and planning | Resolve each hop's FK and alias. Reject mismatched origins. Deduplicate shared paths and preserve sibling branches. |
| SQL | Keep existence correlated to the proper parent. Apply target policies at each hop and respect parameter budgets. |
| Runtime | Verify roots, empty and optional targets, shared children, distinct tenants and policy-hidden rows. Run loads on the context transaction and propagate batch failure without returning a partial graph. |

The initial batch loader uses single-column keys and finite, explicit paths. [Navigation](navigation.md) · [API-004](tareas-mejoras-orm.md#api-004)

<a id="consultas-a-dto-y-reportes-agrupados"></a>

## DTO queries and grouped reports

`select_as::<D>(columns)` selects the output type. Filters, joins, ordering and pagination compose after selection. The terminals return `Vec<D>` or `Option<D>`. Use optional DTO fields for unmatched values on the right of a LEFT JOIN.

Sum each customer's spend and reuse the sum to order the groups. The active-invoice filter belongs in WHERE and the spend threshold in HAVING. Pagination applies to groups.

```rust,ignore
let invoice = Invoice::fields();
let spend = invoice.amount_cents.sum_expr();
let rows = db.invoices.query().composed()
    .group_by(invoice.customer_id)
    .filter(invoice.active.eq(true))
    .having(spend.clone().gte(SqlValue::I64(1500)))
    .select_as::<CustomerSpend>((invoice.customer_id, spend.as_("spend")))
    .order_by(spend.desc())
    .order_by(AggregateExpr::group_key(invoice.customer_id).asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

`CustomerSpend` uses `spend: Option<i64>` for a BIGINT sum. For an ungrouped total, use `composed().select_aggregate_as::<D>(...)`. If grouping would discard a projection, ordering or row window, the terminal fails before execution. [Compiled consumer examples](../crates/sql-orm/src/query_contract.md#current-consumer-compile-checked)

## CASE

**Proposed use case.** Project an invoice status as overdue, pending or paid. The first scope is row-level CASE WHEN with ordered branches.

| Area | Design and acceptance |
| --- | --- |
| AST | Require at least one ordered predicate/result pair and compatible result types. Allow an optional fallback. |
| Compiler | Compile branches in row scope and bind business values in text order. Reject unknown aliases and incompatible outputs. |
| API | Allow an aliased DTO expression and distinguish row and aggregate expressions. Account for exhaustive matches on the public enum. |
| Runtime | The first true condition wins. Unknown conditions continue to the next branch. Return NULL if there is no match or fallback. Verify DTO types and policy visibility. |

## CTE

**Proposed use case.** Name a customer-spend result and reuse it in a report. The first scope is a read-only, nonrecursive CTE. A named definition does not guarantee physical materialization.

| Area | Design and acceptance |
| --- | --- |
| AST | Model ordered definitions, exported columns and a final query. Restrict consumers to exported columns. |
| Compiler | Emit one WITH. Validate duplicate names, forward references and cycles. Number definition parameters before consumer parameters. |
| API | Add composable projected sources while preserving `SelectQuery::from_entity`. Materialize the exported rows into DTOs. |
| Runtime | Reference one definition twice. Test empty inputs, duplicate column names and two tenants. Apply entity policies inside each definition. |

<a id="funciones-de-ventana"></a>

## Window functions

**Proposed use case.** Return each customer's two latest invoices while preserving invoice columns. Start with ROW_NUMBER and explicit partitioning and ordering. Running totals and frame specifications require separate work.

| Area | Design and acceptance |
| --- | --- |
| AST | Model the function, partition expressions and ordering independently of the final result order. |
| Compiler | Emit ROW_NUMBER with OVER. Reject direct use in WHERE or HAVING at the same level. Filter ranks in an outer scope. |
| API | Project ranks as `i64` using existing sort expressions. Let callers supply a unique tie-breaker. |
| Runtime | Test two customers, duplicate dates, a primary-key tie-breaker and a hidden invoice. Rank visible rows per customer, filter, then paginate the outer result. |

<a id="union-y-union-all"></a>

## UNION and UNION ALL

**Proposed use case.** Combine income and expense rows into a shared DTO and paginate the whole report. UNION ALL retains duplicates and UNION removes them.

| Area | Design and acceptance |
| --- | --- |
| AST | Combine two projections with an explicit duplicate policy. Check arity, order and types. Derive nullability from both branches. |
| Compiler | Preserve branch scopes and a single bind sequence. Use first-branch output names for outer ordering. Apply pagination to the whole set. |
| API | Compose compatible flat DTO queries and preserve each branch's terminals. |
| Runtime | For [A, B] and [B, C], expect four rows with ALL and three with duplicate removal. Test empty inputs, NULLs, invalid types and bind order. Apply policies per branch, then verify deterministic final pagination. |
