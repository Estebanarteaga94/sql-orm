# Release Checklist

The latest tag in this checkout is `v0.2.0-rc.2`. Before preparing another release, compare the candidate commit with the previous tag and review the [unreleased changes](CHANGELOG.md#unreleased).

## Preflight

Run these checks from the workspace root:

```bash
cargo fmt --all --check
cargo test --workspace --all-features
cargo package -p sql-orm-core
cargo package -p sql-orm-macros
```

Before the first dependent crate is published, `cargo package` / `cargo publish
--dry-run` for crates that depend on unpublished internal crates will fail with
`no matching package named ... found`. Publish in dependency order below and
rerun `cargo publish --dry-run` for each crate immediately before publishing it.

## Publish Order

```bash
cargo publish -p sql-orm-core
cargo publish -p sql-orm-macros
cargo publish -p sql-orm-query
cargo publish -p sql-orm-migrate
cargo publish -p sql-orm-sqlserver
cargo publish -p sql-orm-tiberius
cargo publish -p sql-orm
```

The CLI can be published after the library crates:

```bash
cargo publish -p sql-orm-cli
```

If crates.io index propagation is slow, wait briefly and retry the next crate.

## Release Notes

- SQL Server is the supported backend. In rc.1 and rc.2, explicit single-primary-key tracking and `save_changes()` are stable. Relationship mutations listed under Unreleased require a later commit.
- For `pool-bb8`, verify commit and rollback on the pinned connection. [Transaction guarantees](docs/transactions.md#pool-support)
- For the CLI, verify both the downgrade script and the explicit `--execute` path using a reversible migration and matching checksums. [Migration guide](docs/migrations.md)
