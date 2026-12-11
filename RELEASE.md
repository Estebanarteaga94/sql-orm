# Release Checklist

The latest tag in this checkout is `v0.2.0-rc.2`. Before preparing another release, compare the candidate commit with the previous tag and review the [unreleased changes](CHANGELOG.md#unreleased).

## Preflight

Run these checks from the workspace root:

```bash
cargo fmt --all --check
cargo test --locked --workspace --all-features
cargo package -p sql-orm-core
bash .github/scripts/test-query-consumer.sh
bash .github/scripts/test-static-catalog.sh
```

Before the first dependent crate is published, `cargo package` / `cargo publish
--dry-run` for crates that depend on unpublished internal crates will fail with
`no matching package named ... found`. Publish in dependency order below and
rerun `cargo publish --dry-run` for each crate immediately before publishing it.

## Publish Order

```bash
cargo publish -p sql-orm-core
cargo publish -p sql-orm-query
cargo publish -p sql-orm-migrate
cargo publish -p sql-orm-sqlserver
cargo publish -p sql-orm-macros
cargo publish -p sql-orm-tiberius
cargo publish -p sql-orm
```

The CLI can be published after the library crates:

```bash
cargo publish -p sql-orm-cli
```

If crates.io index propagation is slow, wait briefly and retry the next crate.

The macros crate has an optional dependency on the SQL Server compiler for
`static-sql`. Include this edge when ordering publication of matching crate versions.

## Release Notes

- The SQL Server release suite runs the order graph example and the explicit navigation regression cases alongside flat CRUD. [Runnable example](crates/sql-orm/examples/order_graph.rs)

- External mappings declare foreign keys independently of navigation fields. The SQL Server release suite checks required, optional and unique foreign keys. The snapshot test compares four navigation shapes and the mapped query tests materialize models from a separate domain crate. [External relationship tests](crates/sql-orm/tests/external_relationships.rs)

- Immediate graph inserts propagate simple parent keys into mapped child inputs. The SQL Server release suite covers failure on the second child and rollback in an ambient transaction. [Insert mapping](docs/relaciones-y-escritura-de-grafos.md#crear-una-orden-con-insert)

- `first_tracked()` captures the included graph for editing through `save_changes()`. SQL Server coverage includes filtered dependents, reference changes, rowversion conflicts and rollback. [Integration test](crates/sql-orm/tests/stage21_graph_runtime.rs)

- Tracked creation of native collections is covered by the SQL Server release suite, including empty collections, existing customer references and rollback followed by retry. [Tracked order example](docs/relaciones-y-escritura-de-grafos.md#crear-o-editar-con-save_changes)

- Explicitly tracked graphs now propagate generated parent keys in a single save. The release suite verifies tenant and audit policies, conflicting assignments and retry after rollback. [SQL Server graph fixture](crates/sql-orm/tests/stage21_graph_runtime.rs)

- Native navigation reads share the wrapper load plans for direct includes, joined reads, paged collections and nested paths. [SQL Server parity fixture](crates/sql-orm/tests/stage20/native_paths.rs)

- Unreleased entity derives map annotated `Option<T>` and `Vec<T>` navigation fields. The compile tests cover inferred targets, repeated foreign keys and invalid declarations. [Mapping example](docs/navigation.md#native-navigation-fields)

- SQL Server is the supported backend. In rc.1 and rc.2, explicit single-primary-key tracking and `save_changes()` are stable. Relationship mutations listed under Unreleased require a later commit.
- For `pool-bb8`, verify commit and rollback on the pinned connection. [Transaction guarantees](docs/transactions.md#pool-support)
- For the CLI, verify both the downgrade script and the explicit `--execute` path using a reversible migration and matching checksums. [Migration guide](docs/migrations.md)

## Roadmap for future candidates

The following designs are pending. Move individual capabilities into Unreleased
when the implementation and its acceptance tests land.

| Capability | Release evidence |
| --- | --- |
| Queries over a foreign key without a navigation field | For both derive and external maps, verify `where_has`, `where_missing` and inferred joins. Compile tests must reject `include` and `then` in directions without a loadable field. [MAP-010 acceptance criteria](docs/tareas-mejoras-orm.md#map-010) |
