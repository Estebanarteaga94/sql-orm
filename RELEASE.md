# Release Checklist

The latest tag in this checkout is `v0.2.0-rc.2`. Before preparing another release, compare the candidate commit with the previous tag and review the [unreleased changes](CHANGELOG.md#unreleased).

The [external mapping consumer](examples/external-mapping/README.md) uses the release checkout for both the ORM and CLI. With `DATABASE_URL` pointing to an empty disposable database, run `bash .github/scripts/test-external-mapping.sh` to apply the mixed-context migration and verify a tracked aggregate edit.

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

## Promote the guide to a release

1. Compare the candidate commit with the previous release tag. Match the public changes to the [changelog](CHANGELOG.md#unreleased) and the [version matrix](docs/version-compatibility.md). Move entries included in the candidate into its version section and leave later changes under Unreleased. The workspace version alone cannot establish which commits a package contains.
2. Check the affected chapters, root README, [installation instructions](docs/use-without-downloading.md) and [quickstart](docs/quickstart.md). For example, promoting typed collection includes changes the dependency label for the new call. Keep the old `include_many::<Post>("posts")?` example tied to rc.2, including its tag and version-specific rustdoc link. Maintain existing chapter fragments used by prior release notes.
3. Before publication, exercise the candidate using a path or pinned Git dependency and the CLI from the same revision. When changing a dependency label in the upgrade chapter, update the label-to-consumer pairing in the [guide example check](.github/scripts/check-guide-examples.py). Keep a locked consumer for each version the walkthrough compares. Run the guide checks below and the affected runtime fixtures.
4. Once the release artifacts are available, verify the tag resolves to the intended commit and the published crate's `.cargo_vcs_info.json` identifies the packaged source. Confirm the version-specific docs.rs link opens, pin the registry dependency and matching CLI in the released walkthrough, refresh its lockfile, then repeat that walkthrough from an empty project or database. The tagged sources and previous version's guide remain the reference for users staying on that release.

```sh
uvx --with mkdocs-material==9.6.21 --from mkdocs==1.6.1 mkdocs build --strict
python3 .github/scripts/check-guide-examples.py
```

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

- Immediate graph inserts propagate simple parent keys into mapped child inputs. The SQL Server release suite covers failure on the second child and rollback in an ambient transaction. [Insert mapping](docs/relaciones-y-escritura-de-grafos.md#create-an-order-with-insert)

- `first_tracked()` captures the included graph for editing through `save_changes()`. SQL Server coverage includes filtered dependents, reference changes, rowversion conflicts and rollback. [Integration test](crates/sql-orm/tests/stage21_graph_runtime.rs)

- Tracked creation of native collections is covered by the SQL Server release suite, including empty collections, existing customer references and rollback followed by retry. [Tracked order example](docs/relaciones-y-escritura-de-grafos.md#create-or-edit-with-save_changes)

- Explicitly tracked graphs now propagate generated parent keys in a single save. The release suite verifies tenant and audit policies, conflicting assignments and retry after rollback. [SQL Server graph fixture](crates/sql-orm/tests/stage21_graph_runtime.rs)

- Native navigation reads share the wrapper load plans for direct includes, joined reads, paged collections and nested paths. [SQL Server parity fixture](crates/sql-orm/tests/stage20/native_paths.rs)

- Unreleased entity derives map annotated `Option<T>` and `Vec<T>` navigation fields. The compile tests cover inferred targets, repeated foreign keys and invalid declarations. [Mapping example](docs/navigation.md#native-navigation-fields)

- SQL Server is the supported backend. In rc.1 and rc.2, explicit single-primary-key tracking and `save_changes()` are stable. Relationship mutations listed under Unreleased require a later commit.
- For `pool-bb8`, verify commit and rollback on the pinned connection. [Transaction guarantees](docs/transactions.md#pool-support)
- For the CLI, verify both the downgrade script and the explicit `--execute` path using a reversible migration and matching checksums. [Migration guide](docs/migrations.md)

- The SQL Server release suite verifies that two nested paths produce one child update, a second map of the same domain type writes independently, and rollback restores a newly added aggregate. [External tracking test](crates/sql-orm/tests/mapped_tracking.rs)

- The external navigation suite loads nested graphs in both directions, preserves empty inverse collections and hides soft-deleted targets. [External navigation tests](crates/sql-orm/tests/external_relationships.rs)

- The SQL Server release suite compares typed foreign-key queries for derived entities and external maps, including nullable keys, multiple tenants, a global catalog and soft-deleted targets. [Parity test](crates/sql-orm/tests/foreign_key_queries.rs)
