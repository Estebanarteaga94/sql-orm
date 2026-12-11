# Stability audit

## Audit result

The `0.2.0-rc.2` quickstart uses the published crates for derived entities, CRUD and migrations. The release also supports explicit single-key tracking. The table below describes the ORM on `main`. Its external mapping and graph APIs are available from a checkout or the Git revision in the README. [Published quickstart](quickstart.md) · [Installation](../README.md#installation) · [Unreleased changes](../CHANGELOG.md#unreleased)

| Area | Supported on main | Boundary |
| --- | --- | --- |
| Models and contexts | A context can register `DbSet<E>` and `MappedDbSet<M>` together. Both supply migration metadata. Reads through an external map return the domain type. | Infrastructure declares mapped fields. Private state requires accessible getters or a factory as appropriate. [Configuration](configuracion.md) |
| CRUD and identity | Derived entities support named composite keys for lookups, writes and tracking. An external writable map can track edits to a loaded model. | Graph writes require simple keys. A second live tracked handle for the same persisted identity in the same context is rejected. [Composite-key examples](api.md#composite-keys-in-dbset-crud) |
| Relationships | Structured FKs support existence filters and inferred joins. `include` loads a declared navigation and `then` continues along a typed path. `first_tracked` enables editing the loaded graph. | Ordinary `first` and `all` return data. To persist graph changes, choose a tracked terminal or an explicit write. Model many-to-many associations with a join entity. [Graph writes](relaciones-y-escritura-de-grafos.md) |
| Queries and reports | Typed fields check operands in Rust. The builder validates SQL source scope, pagination and projection shape. `query!` supports entity graphs, joined DTOs and grouped reports. | Use a DTO projection for selected columns. Use explicit SQL for window functions, CTEs and set unions. [Query composition](query-builder.md) · [Aggregations](aggregations.md) |
| Policies and raw SQL | Mapped reads and navigation loads apply configured tenant and soft-delete rules. `sql!` checks supported literal SELECT statements against a snapshot with the `static-sql` feature. | Manual joins and raw SQL require explicit predicates for related-table visibility. Snapshot validation checks the query against the supplied schema. [Policies by path](entity-policies.md#read-policies-by-query-path) · [Checked SQL](raw-sql.md#using-the-checked-sql-macro) |
| Transactions and migrations | A pooled transaction pins one physical connection. The CLI exports and applies SQL migrations and supports an explicit downgrade target. | Pooling needs `pool-bb8`. Downgrade requires a valid checksum and executable `down.sql`. The generated migration artifacts are SQL and a JSON snapshot. [Transactions](transactions.md) · [Migrations](migrations.md) |

## Query Construction Review (2026-10-17)

The original review identified null comparisons, out-of-scope columns and invalid pagination as defects. On main, equality with `None` on a nullable typed field emits `IS NULL`, an unbound source fails scope validation, and invalid SQL Server pagination bounds fail before execution. The query guide compares the tagged and current behavior for the same Rust calls. [Read guarantees by version](query-builder.md#read-guarantees-by-version)

## Verification

GitHub Actions ran the workspace checks and the SQL Server integration job on `ff3a7e0`. The job applies migrations on empty databases and runs named scenarios for graph loading, tracking, transactions, tenant visibility and grouped reports. The integration script fails if an expected case is missing or fails. [CI run](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48722418078) · [SQL Server cases](../.github/scripts/test-sqlserver.sh)
