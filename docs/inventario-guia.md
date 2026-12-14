<a id="inventario-editorial-de-la-guía"></a>

# Chapter inventory and evidence

This inventory compares the `v0.2.0-rc.2` tag with the development API at `ece0c01`. Start with the [public facade and prelude](../crates/sql-orm/src/lib.rs) for re-exports. The [crate manifest](../crates/sql-orm/Cargo.toml) defines the optional features `pool-bb8` and `static-sql`. Consult the [procedural macros](../crates/sql-orm-macros/src/lib.rs) and [CLI](../crates/sql-orm-cli/src/main.rs) for their respective entry points.

| Topic | Chapter and editorial action | Verification |
| --- | --- | --- |
| Released installation and CRUD | Keep the compatible library and CLI versions explicit in [installation](use-without-downloading.md) and the [quickstart](quickstart.md). | [Consumer manifest](../examples/quickstart/Cargo.toml) |
| Vocabulary, crates and configuration | Distinguish an application context from a physical connection in [concepts](core-concepts.md), [architecture](architecture/overview.md) and [configuration](configuracion.md). | [Set registration](../crates/sql-orm/src/context.rs) |
| Derived entities and external maps | Connect properties, keys and domain factories to [code-first modeling](code-first.md) and [external mapping on main](mapeo-externo-de-entidades.md). | [Two-crate consumer](../examples/external-mapping/README.md) |
| Customer with an Email value object | [Versioned Customer workflow](customer-workflow.md) | [Development consumer](../examples/customer/src/main.rs), [rc.3 mapping](../examples/customer/rc3/src/lib.rs), [SQL Server check](../examples/customer/tests/materialization.rs) |
| Entities, DTOs and groups | Check the [API reference](api.md), [queries](query-builder.md), [projections](projections.md) and [aggregates](aggregations.md) against behavior on main, including the SQL limit for `first`. | [Result shape contract](../crates/sql-orm/src/query_contract.md) and [pagination tests](../crates/sql-orm/tests/stage5_public_crud.rs) |
| SQL and macros | Document current [raw SQL](raw-sql.md) and [query! grammar](macro-consultas.md). Distinguish parameters, feature flags, offline catalog checks and editor diagnostics. | [Macro diagnostics](../crates/sql-orm/tests/sql_macro_ui.rs), [catalog](../crates/sql-orm-cli/src/catalog.rs) |
| Foreign keys, navigation directions and policies | Update older loaders in [relationships](relationships.md) and [navigation](navigation.md). Explain caller-managed target predicates for `try_*_join_navigation`. | [Aliases and policies for both mapping modes](../crates/sql-orm/tests/foreign_key_queries.rs) |
| Nested paths and child filters on main | Document `where_has`, `where_missing` and `include_filtered` by intent. Identify the compatible `where_has_path` call. | [SQL Server rows and plans](../crates/sql-orm/tests/stage20/nested_paths.rs) |
| CRUD and tracking | Collect entry points in the [API reference](api.md). Document the [tracking lifecycle](tracking-unit-of-work.md) and [limits](tracking-stability.md) by version and operation. | [ActiveRecord](../crates/sql-orm/tests/stage10_public_active_record.rs), [composite keys](../crates/sql-orm/tests/composite_crud.rs) |
| Graph writes and external tracking on main | Explain immediate insertion, deferred writes, unlinking and deletion in [graph writes](relaciones-y-escritura-de-grafos.md). | [Order and lines](../crates/sql-orm/examples/order_graph.rs), [external tracking](../crates/sql-orm/tests/mapped_tracking.rs) |
| Tenancy, soft delete and auditing | Explain [policy guarantees](entity-policies.md) by operation and source of SQL. | [External policy tests](../crates/sql-orm/tests/external_policies.rs) |
| Pooling, transactions, timeouts, retries, tracing and health | Verify defaults and rollback behavior in [transactions](transactions.md), [configuration](configuracion.md) and the public API. | [Adapter options](../crates/sql-orm-tiberius/src/lib.rs), [transaction tests](../crates/sql-orm/tests/stage5_public_crud.rs) |
| Migrations, history and downgrade | Verify commands, execution flags and destructive changes in the [migration guide](migrations.md) for each CLI version. | [CLI](../crates/sql-orm-cli/src/main.rs), [migration example](../examples/external-mapping/README.md) |
| Compatibility and releases | Use the [version matrix and upgrade examples](version-compatibility.md). See [relationship upgrades](relationships.md#migrating-existing-calls), [release guidance](../RELEASE.md) and the [changelog](../CHANGELOG.md). | [Tagged manifest](https://github.com/Estebanarteaga94/sql-orm/blob/v0.2.0-rc.2/crates/sql-orm/Cargo.toml) |
| Design, audits and planning | Preserve existing paths under [Design and history](README.md#design-and-history) and [Audits and planning](README.md#audits-and-planning) and lead readers to current guides. | [Chapter acceptance criteria](plan-guia-orm.md) |

The rc.2 release provides `pool-bb8` and the named loaders `include::<T>`, `include_many::<T>` and `include_many_as`. Main uses relationship descriptors, enables `sql!` with `static-sql` and adds `catalog describe` and `catalog check` to the CLI. [rc.2 loaders](https://github.com/Estebanarteaga94/sql-orm/blob/v0.2.0-rc.2/crates/sql-orm/src/dbset_query.rs) · [Development CLI](../crates/sql-orm-cli/src/main.rs)

The menu preserves existing page paths. An **entity** is a model, a **relationship** links rows, and a **navigation** is a field that receives loaded models. Examples use the public Rust identifiers.

The [Money design decision](multi-column-value-objects.md) records the current scalar-row workaround, proposed pair semantics and migration implications.
