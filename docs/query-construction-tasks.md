<a id="tareas-de-corrección-y-composición-de-consultas"></a>

# Query correctness and composition tasks

This historical plan records the October 17, 2026 audit of the local rc.2 code. See the [query builder](query-builder.md) and [aggregations](aggregations.md) for shipped behavior.

<a id="ejecución-y-seguimiento"></a>

## Execution and tracking

P1 fixes existing behavior, P2 adds capabilities and P3 evaluates future designs. Reproduce the case, add a regression and implement the smallest compatible change. Keep the AST in the query crate, SQL compilation in the SQL Server crate, execution in Tiberius and the public API in the facade. Document migration implications before changing public types. Coordinate sequential edits to shared compiler and builder code.

The ignored local instructions, task board, context and worklog record execution. Track each ID once from pending through in progress to verified completion. Create that local board on fresh checkouts if needed. Record actual commands, results and any verification gaps. These tasks do not include publishing a release.

<a id="validación-común"></a>

## Common validation

Name focused regressions with the task prefix, such as `qry001_`, and verify that the filter runs at least one test. Run focused crate checks, `cargo fmt --all --check` and `cargo check --workspace` for Rust changes. API and AST changes require compile fixtures and snapshots, followed by the workspace tests, Clippy and dependency audit from CI.

For SQL Server cases, inject `SQL_ORM_TEST_CONNECTION_STRING` through the environment without logging credentials. Confirm actual database execution before closing the task. Update public capability claims only after verification.

```sh
cargo test -p sql-orm-sqlserver qry001_
cargo test -p sql-orm qry001_
cargo test -p sql-orm --test trybuild
```

Extend the stage 20 navigation, stage 24 aggregate and stage 16 soft-delete runtime fixtures. Add tenant runtime coverage alongside the builder and context unit tests.

<a id="secuencia-recomendada"></a>

## Recommended sequence

Start with QRY-001 through QRY-007, then complete QRY-008 through QRY-010. QRY-011 and QRY-012 address orders with complete collections. Follow the remaining composition dependencies before evaluating QRY-017. The [related backlog](tareas-mejoras-orm.md) covers the typed facade, macros, persistence, SQL Server validation and documentation.

## QRY-001

**P1 · Explicit null comparisons**

- **Dependencies.** None.
- **Code references.** `crates/sql-orm-sqlserver/src/compiler.rs`, `crates/sql-orm/src/query_predicates.rs`.
- **Deliverable.** Normalize Eq and Ne with an explicit SqlValue::Null or TypedNull on either side to IS NULL or IS NOT NULL. Preserve column-to-column and non-null comparisons.
- **Acceptance.** Check both null representations, both sides, two null literals, boolean composition and subsequent bind numbers. For rows [NULL, 7], equality to None returns only NULL and inequality only 7.

## QRY-002

**P1 · Validate limits and pagination arithmetic**

- **Dependencies.** None.
- **Code references.** `crates/sql-orm-query/src/pagination.rs`, `crates/sql-orm/src/page_request.rs`, `crates/sql-orm-sqlserver/src/compiler.rs`.
- **Deliverable.** Check conversions to i64 and use fallible offset arithmetic. Keep page zero and page one equivalent. Reject zero size and document a compatible path for existing constructors.
- **Acceptance.** Test zero, i64::MAX, i64::MAX + 1, u64::MAX and multiplication overflow in debug and release. Valid inputs retain SQL and binds. Invalid inputs must never panic, wrap or produce negative parameters.

## QRY-003

**P1 · Apply root policies to the actual source alias**

- **Dependencies.** None.
- **Code references.** `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/context.rs`.
- **Deliverable.** Validate that the FROM source matches the entity and use its effective alias for tenant and soft-delete predicates in query_with and with_select_query. Reject mismatched tables or schemas before execution.
- **Acceptance.** Test ordinary and aliased roots, missing or incompatible tenants, with_deleted, only_deleted, projections and aggregates. Two-tenant SQL Server results must remain isolated. Reject another entity's AST before the driver.

## QRY-004

**P1 · Validate table and alias scope**

- **Dependencies.** QRY-003.
- **Code references.** `crates/sql-orm-sqlserver/src/compiler.rs`, `crates/sql-orm-query/src/expr.rs`.
- **Deliverable.** Check sources in projections, filters, ordering, grouping, HAVING and each JOIN ON. Support distinct aliases in self-joins and prepare nested scopes.
- **Acceptance.** Reject absent tables, undeclared aliases and forward references in ON. Accept valid joins and self-joins. Identify the invalid reference without including bind values.

## QRY-005

**P1 · Limit first-row terminals in SQL**

- **Dependencies.** QRY-002.
- **Code references.** `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm-sqlserver/src/compiler.rs`.
- **Deliverable.** Limit simple reads, DTOs, groups and singular includes to one result at the server. Preserve filters, joins, ordering and offsets. Without ordering any match is acceptable. Keep existing ordering requirements on take and limit.
- **Acceptance.** Inspect ordered, unordered and previously paged SQL. Exercise empty and nonempty sets on SQL Server. Collection graph pagination is covered by QRY-012.

## QRY-006

**P1 · Prevent silent partial entity materialization**

- **Dependencies.** None.
- **Code references.** `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/query_projection.rs`.
- **Deliverable.** Before I/O, require all mapped root columns with compatible aliases for entity reads. Direct partial results to all_as or first_as. An include must not silently replace an incompatible projection.
- **Acceptance.** Test missing required and optional fields, renamed columns, valid complete entities and partial DTOs, and both include paths. Document future typed separation without breaking the existing signatures.

## QRY-007

**P1 · Validate operand types and function arity**

- **Dependencies.** QRY-001, QRY-004.
- **Code references.** `crates/sql-orm-core/src/lib.rs`, `crates/sql-orm-query/src/expr.rs`, `crates/sql-orm/src/query_predicates.rs`.
- **Deliverable.** Carry enough metadata to validate text operations, numeric compatibility and allowlisted function arity before the driver. Document the explicit unsafe-function escape hatch.
- **Acceptance.** Reject text compared to an integer, contains on an integer and LOWER with no arguments. Cover valid aliases, nulls, numbers and dates. Any typed selector extension must be additive and include positive and negative compiler fixtures.

## QRY-008

**P2 · Add IN and NOT IN predicates**

- **Dependencies.** QRY-001, QRY-007.
- **Code references.** `crates/sql-orm-query/src/predicate.rs`, `crates/sql-orm/src/query_predicates.rs`.
- **Deliverable.** Bind list elements. Empty IN is false and empty NOT IN is true. Reject null elements in the initial helper and explain composition with explicit null tests.
- **Acceptance.** Test empty, single and multiple values, incompatible types, quoted strings, parameter order and the whole-query budget. Splitting one list across OR clauses does not reduce the total number of binds.

## QRY-009

**P2 · Add DISTINCT and explicit distinct counts**

- **Dependencies.** QRY-004, QRY-007.
- **Code references.** `crates/sql-orm/src/dbset_query.rs`.
- **Deliverable.** Distinguish joined row counts, unique column counts and distinct projected rows. Preserve the existing behavior of scalar count over a paginated source.
- **Acceptance.** Two roots with three joined rows must give count 3 and distinct root count 2. Cover nulls, empty sets and take followed by count. Use a supported subquery or reject multi-column distinct counts explicitly.

## QRY-010

**P2 · Support correlated subqueries and existence**

- **Dependencies.** QRY-003, QRY-004, QRY-008.
- **Deliverable.** Add EXISTS, NOT EXISTS and IN subqueries with local aliases, correlated references, shared bind numbering and per-entity policies. A child predicate selects roots independently of collection loading.
- **Acceptance.** Test invalid outer references, alias reuse in separate scopes and final parameter numbering. An order with one matching and one other visible line qualifies and loads both. Ordinary filters on joined aliases retain their SQL meaning.

## QRY-011

**P2 · Execute split collection loads**

- **Dependencies.** QRY-003, QRY-004, QRY-008, QRY-010.
- **Code references.** `crates/sql-orm/src/dbset_query.rs`, `crates/sql-orm/src/context.rs`.
- **Deliverable.** Read roots once, then load children by FK in batches. Preserve policies, root order and tracked snapshots. Distinguish root qualification from an explicitly filtered collection and document consistency inside and outside a transaction.
- **Acceptance.** Test roots without children, duplicate keys from joins, parameter budgets and empty pages with no child read. Check rows and statement counts on SQL Server. Reject unsupported composite keys before I/O and avoid exposing a partial graph after failure.

## QRY-012

**P2 · Page roots and load complete collections**

- **Dependencies.** QRY-002, QRY-005, QRY-011.
- **Deliverable.** Implement first and root pagination on collection builders. Choose a strategy that returns complete children or reject the combination explicitly.
- **Acceptance.** For a filtered order with three items, first returns all three. A missing key returns None. Page size one preserves order and complete collections across multiple orders, including existence-filtered roots.

## QRY-013

**P2 · Chain independent includes**

- **Dependencies.** QRY-011, QRY-012.
- **Deliverable.** Support a reference and a collection, or two sibling collections, with explicit load plans and unique aliases. Reuse snapshots and avoid cartesian products. Record compatibility before changing public types.
- **Acceptance.** Return one order with one customer, two items and two payments exactly once. Exercise empty collections, optional references, tenant policies and filters through a compiled consumer and SQL Server.

<a id="contrato-de-composición-de-qry-013"></a>

### QRY-013 composition contract

The first include retains its public type. A second include represents another branch from the same root. Read roots once and load each relationship in key batches on the same connection. Preserve policies, filters and aliases per relationship. Root predicates use root columns, explicit joins or existence checks. Require unique paths and aliases. Missing references and collections stay empty.

## QRY-014

**P2 · Order by expressions**

- **Dependencies.** QRY-004, QRY-007.
- **Code references.** `crates/sql-orm-query/src/order.rs`, `crates/sql-orm/src/query_order.rs`.
- **Deliverable.** Support arithmetic and known functions while preserving the column asc/desc shortcuts, public OrderBy migration path and source-scope checks.
- **Acceptance.** Test price times quantity, LOWER(name), multiple sort keys and parameterized expressions. Verify bind order across ordering and pagination and the expected SQL Server rows with a PK tie-breaker.

## QRY-015

**P2 · Compose input joins and filters after grouping**

- **Dependencies.** QRY-003, QRY-004.
- **Code references.** `DbSetGroupedQuery`, `crates/sql-orm/src/dbset_query.rs`.
- **Deliverable.** On grouped queries, filter still means WHERE and having means HAVING. Preserve root policies and caller-managed target policies for manual joins. Document the legacy handling of earlier selection, ordering and pagination.
- **Acceptance.** Compare equivalent filters and joins before and after group_by. Check SQL and rows, tenant and soft-delete predicates exactly once, bind order and group pagination on SQL Server.

## QRY-016

**P2 · Compose aggregate expressions**

- **Dependencies.** QRY-007, QRY-009, QRY-015.
- **Code references.** `crates/sql-orm-query/src/aggregate.rs`.
- **Deliverable.** Support arithmetic, comparisons in HAVING and multiple scalar aggregates in one DTO without GROUP BY. Bind business values.
- **Acceptance.** Verify SUM(sales) minus SUM(costs), a comparison of those sums and a count/sum DTO. Reject nested aggregates and ungrouped columns. Test nulls, empty inputs, result types and documented division-by-zero behavior.

## QRY-017

**P3 · Design the remaining extensions**

- **Dependencies.** Review P1 and P2 results.
- **Code references.** `docs/tasks.md`.
- **Deliverable.** Evaluate field-typed columns, nested includes, CASE, CTEs, SQL window functions and UNION separately. Specify a use case, AST, compatibility, policies and test matrix for each.
- **Acceptance.** Break prioritized work into AST, compiler, API and runtime deliverables. Mark proposed APIs and deferred capabilities. See the [extension designs](extensiones-consultas.md).
