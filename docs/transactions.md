# Connections, transactions and diagnostics

A context owns the sets and change tracker for a unit of work. A direct context uses one shared SQL Server connection. A pool can serve several contexts and supply a physical connection for each operation. For a request-oriented application, create a context for the unit of work, supply its tenant and audit values, and pass that context to the code participating in the request. [Context configuration](configuracion.md#3-register-the-map-and-configure-the-connection) · [Write lifecycle](tracking-unit-of-work.md#choose-when-to-write)

## Open a direct connection

With a derived `AppDb`, `AppDb::connect(&url).await?` uses the adapter defaults. Read the connection string from application configuration. The following example sets a five-second connection deadline, a thirty-second query deadline and a two-second health-check deadline. The durations are application choices.

```rust
use sql_orm::prelude::*;
use std::time::Duration;

let options = MssqlOperationalOptions::new()
    .with_timeouts(MssqlTimeoutOptions::new()
        .with_connect_timeout(Duration::from_secs(5))
        .with_query_timeout(Duration::from_secs(30)))
    .with_health(MssqlHealthCheckOptions::enabled(MssqlHealthCheckQuery::SelectOne)
        .with_timeout(Duration::from_secs(2)))
    .with_tracing(MssqlTracingOptions::enabled())
    .with_slow_query(MssqlSlowQueryOptions::enabled(Duration::from_millis(250)));
let db = AppDb::connect_with_options(&url, options.clone()).await?;
db.health_check().await?;
```

The explicit health check executes `SELECT 1 AS [health_check]` and expects the value one. Its deadline falls back to the query timeout when no health-specific timeout is supplied. A successful probe verifies connectivity and a simple read. To verify the application schema or permissions, follow it with a representative mapped read. [Health-check implementation](../crates/sql-orm-tiberius/src/connection.rs) · [SQL Server integration test](../crates/sql-orm-tiberius/tests/sqlserver_integration.rs)

## Pool Support

In the crate that derives `AppDb`, forward an application feature to the ORM dependency. The derive evaluates its `from_pool` feature gate in the consuming crate. Add this to the consumer manifest alongside the existing `sql-orm` dependency:

```toml
[features]
pool-bb8 = ["sql-orm/pool-bb8"]
```

Build or run the consumer with `--features pool-bb8`. Build the pool once and pass a clone to `from_pool` for each new context. To carry operational settings into pooled connections, pass the configured connection to the pool builder.

```rust
let config = MssqlConnectionConfig::from_connection_string_with_options(&url, options)?;
let pool = MssqlPool::builder()
    .max_size(10)
    .acquire_timeout(Duration::from_secs(2))
    .connect_with_config(config).await?;
let db = AppDb::from_pool(pool.clone());
```

The acquire timeout bounds the wait for a pool checkout. The connect timeout applies to opening a physical connection. The query deadline applies when executing a command. These are adapter or pool settings. A query's `take`, page size or joined-row limit controls how many rows it requests or accepts. [Pool builder](../crates/sql-orm-tiberius/src/pool.rs) · [Query limits](query-builder.md#pagination-and-limits)

## Basic Usage

The following example uses the user model from the public CRUD fixture and starts with an empty test table. The first transaction commits one row. The second inserts another row and then returns an application error.

```rust
let saved = db.transaction(|tx| async move {
    tx.users.insert(NewPublicCrudUser {
        name: "Committed".to_owned(),
        active: true,
    }).await
}).await?;

let result = db.transaction(|tx| async move {
    tx.users.insert(NewPublicCrudUser {
        name: "Rolled Back".to_owned(),
        active: false,
    }).await?;
    Err::<(), _>(OrmError::transaction("cancel this change"))
}).await;

assert_eq!(result.unwrap_err().message(), "cancel this change");
assert!(db.users.find(saved.id).await?.is_some());
assert_eq!(db.users.query().count().await?, 1);
```

Run the transaction tests at the end of this page to reproduce both outcomes using direct connections and a pool. [Fixture with model definitions and assertions](../crates/sql-orm/tests/stage5_public_crud.rs)

## Semantics

The ORM begins a transaction before entering the closure. It commits on `Ok(value)` and returns the value to the caller. On a closure error it attempts rollback. A successful rollback returns the original error. If finalization fails, the caller receives that failure. A generated ID observed inside the closure is provisional until commit. [Graph rollback examples](relaciones-y-escritura-de-grafos.md#what-survives-a-rollback)

## Use the Transaction Context

Issue transactional reads and writes through the closure's `tx`. Pass it to helper functions that participate in the same operation. The outer context and handles sharing its active transaction scope cannot acquire the connection while the closure owns it.

## Runtime State

The transaction context inherits the tenant, audit and soft-delete settings and shares the parent context's tracking registry. Calling `tx.save_changes().await?` participates in the outer transaction. [Policy values at write time](entity-policies.md#configure-a-request-and-verify-an-audited-write)

## Pool Implementation

Outside a transaction, a pooled context checks out a connection per operation. Inside a transaction, the ORM holds one checkout for the whole closure, including BEGIN and finalization. The integration fixture sets `max_size(1)`, performs several operations, rolls back a second insert and reads the committed row afterward. This also verifies that transactional calls can complete without acquiring a second connection.

<a id="no-savepoints"></a>

## Nested transactions and savepoints

Calling `tx.transaction(...)` inside an active transaction returns an error. The public API provides one closure boundary. Some ORM operations, including immediate graph inserts, use an internal savepoint to roll back just the failed write inside a committable outer transaction. [Graph write contract](relaciones-y-escritura-de-grafos.md#what-survives-a-rollback)

## Retry Behavior

Retries default to disabled. Configure them through `MssqlOperationalOptions::with_retry` and `MssqlRetryOptions::enabled(max_retries, base_delay, max_delay)`. The adapter retries eligible read operations on classified transient driver errors. A raw read opts in with `.read_only()`. Writes and transaction closures are not replayed automatically. Within a transaction, reads also run without automatic retry. [Raw SQL retry contract](raw-sql.md#retry-contract) · [Adapter retry implementation](../crates/sql-orm-tiberius/src/executor.rs)

## Instrumentation

To inspect a deferred query before execution, call `query.inspect(QueryTerminal::All)?`. Its root plan includes the parameterized SQL and the ordered parameter types. Batch templates describe reads whose actual keys depend on the root result. [Inspection example](query-builder.md#choose-what-one-result-represents)

To observe actual execution, install a Rust tracing subscriber in the application and enable adapter tracing. The `orm.query.start`, `orm.query.finish` and `orm.query.error` events include SQL text and a parameter count. Parameter logging supports `Redacted` and `Disabled`. Bound values stay out of these events, but literal text embedded directly in raw SQL is part of the statement. The independently configured `orm.query.slow` warning includes elapsed time and the configured threshold. Transaction targets include `orm.transaction.begin`, `orm.transaction.commit`, `orm.transaction.rollback` and `orm.transaction.error`. [Telemetry fields and targets](../crates/sql-orm-tiberius/src/telemetry.rs)

## Diagnose a failure

| Symptom | Check |
| --- | --- |
| Connection setup fails | Parse the URL with `MssqlConnectionConfig::from_connection_string`, then connect and run the explicit health check. Check the host, port, database and login used by that process. |
| A pooled operation waits for a connection | Check the acquire deadline, pool capacity and long-running transaction closures. Verify that calls inside a closure use its `tx`. |
| A read exceeds its deadline | Compare the configured query timeout with the query duration. Inspect the SQL, bind types and load plan. A health probe and a mapped read exercise different amounts of work. |
| A query fails before sending SQL | Inspect it with the intended terminal and check its aliases, projections and tenant settings. `OrmError::kind()` distinguishes compilation, connection, mapping, execution, transaction and concurrency errors. |
| SQL succeeds but row materialization fails | Compare the selected column names, SQL types and nullability with the DTO's `FromRow` mapping. [DTO projections](projections.md) |

## Validation

Set `SQL_ORM_TEST_CONNECTION_STRING` to a disposable SQL Server database with permission to create and drop test tables. From the repository root, run:

```sh
cargo test --locked -p sql-orm --features pool-bb8 --test stage5_public_crud transaction -- --test-threads=1
cargo test --locked -p sql-orm-tiberius --test sqlserver_integration sqlserver_adapter_health_check_succeeds_against_real_database -- --exact
```

The first command checks direct commit, rollback, outer-context rejection and pool-backed transactions. The second checks the adapter's health probe against the server. Set the connection variable before running these tests so the database cases execute.
