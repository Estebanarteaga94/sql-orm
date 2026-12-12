# Contributing

This repository is a Rust workspace for a SQL Server-first, code-first ORM built on Tiberius. Contributions should preserve the project architecture and keep changes small, traceable, and validated.

## Architecture Rules

- `sql-orm-core` owns contracts, metadata, shared types, and errors.
- `sql-orm-macros` owns derives and generated metadata.
- `sql-orm-query` owns the query AST and must not generate SQL.
- `sql-orm-sqlserver` owns SQL Server query and DDL compilation.
- `sql-orm-tiberius` owns execution, connections, rows, transactions, and Tiberius adaptation.
- `sql-orm-migrate` owns migration snapshots, diffs, operations, and filesystem helpers.
- `sql-orm-cli` owns command-line workflows.
- `sql-orm` owns the public user-facing API and prelude.

Do not introduce multi-database abstractions in this phase. SQL Server is the only target.

## Before Changing Code

Start with the [crate overview](docs/architecture/overview.md) and the [guide inventory](docs/inventario-guia.md) to locate the implementation and its public chapter. Maintainers with a local task board also use these operational notes:

- `docs/instructions.md`
- `docs/tasks.md`
- `docs/worklog.md`
- `docs/context.md`
- `docs/plan_orm_sqlserver_tiberius_code_first.md`

If there is a conflict about contracts, metadata shape, or crate responsibilities, the master plan wins.

## Workflow

1. Pick one concrete issue or task. Maintainers using the local board track it in `docs/tasks.md`.
2. Move it to `En Progreso` before implementation when that file is part of the active tracked workflow.
3. Inspect the current code before editing.
4. Make the smallest change that completes the task.
5. Validate with the narrowest relevant checks, and broaden validation when the blast radius is larger.
6. Update operational documentation when behavior, state, or decisions change.
7. Commit completed and validated work.

When a file is intentionally ignored by `.gitignore`, do not modify it as part of a repository-wide documentation change unless the user explicitly asks for local-only notes.

## Validation

Use the checks that apply to the change:

```bash
cargo fmt --all --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets --all-features
```

For targeted changes, run focused tests first. For public API, macros, migrations, or query compilation, prefer adding or updating focused unit tests, snapshot tests, and `trybuild` fixtures.

The SQL Server integration job creates a disposable SQL Server 2022 Developer
database. Configure the repository Actions variable `MSSQL_ACCEPT_EULA=Y`
once the license has been accepted. Each run generates its own password and
records each passing fixture in the job summary.

To reproduce the integration job locally, set `SQL_ORM_TEST_CONNECTION_STRING`
to a disposable test database and run `bash .github/scripts/test-sqlserver.sh`.
These fixtures create and drop tables. The script checks each exact test name
and enables `pool-bb8` for the pooled transaction case. It also exercises nullable
comparisons, tenant visibility on aliased roots, paged relationship loading and
ungrouped and grouped reports against the server.

## Documentation

For a public change, update the chapter named in the [guide inventory](docs/inventario-guia.md) in the same PR. Use the following sources to decide what the guide can promise.

| Change | Source of the claim | What to update and verify |
| --- | --- | --- |
| Method signature, return type or derive output | Public facade, prelude and generated impl at the target revision | Update rustdoc and the chapter example. For a replacement, give the old and new calls, the dependency for each, and any change to execution or error timing. Compile both sides of the [upgrade example](docs/version-compatibility.md). |
| Cargo feature or dependency requirement | The affected crate's manifest and the consumer's manifest and lockfile | Show the dependency declaration in the installation or feature chapter. Compile with the documented feature configuration, including any feature forwarded by a consumer derive. |
| CLI command or flag | Parser and command handler in the matching CLI revision | Update the command in the walkthrough. Run it from the documented working directory and verify the resulting artifacts or database state. |
| Runtime behavior with the same signature | A fixture that exercises the operation against the supported backend | State the observable result, such as which child rows load or which tenant can update a row. Link the fixture and run the relevant SQL Server check. |

Put changes introduced since the latest release under [Unreleased](CHANGELOG.md#unreleased). Keep examples for a published dependency pinned to that package. For changes to the advertised capabilities or starting commands, also update the root README. For a new chapter, add it to the [guide menu](docs/README.md).

## Git Hygiene

- Do not revert unrelated user changes.
- Do not use destructive Git commands unless explicitly requested.
- Keep generated or local-only files out of Git.
- Commit only the files needed for the task.

## Pull Request Expectations

A useful PR should include:

- a clear problem statement;
- a small implementation scope;
- tests or a reason tests are not applicable;
- for a public change, the affected chapter, supported dependency or revision, and the command or fixture used to verify the example;
- notes about any remaining limits or risks.


<a id="vista-previa-de-la-guía"></a>

## Preview the guide

Write all project documentation in English, including navigation labels, tutorials, API references, design notes and release guidance. Keep Rust identifiers and expected program output consistent with the source.

From the repository root, use [uv](https://docs.astral.sh/uv/) to start the local preview:

```sh
uvx --with mkdocs-material==9.6.21 --from mkdocs==1.6.1 mkdocs serve
```

Open the local address printed by the command. Replace `serve` with `build` to render the guide under `target/guia/`. The [guide home page](docs/README.md) also defines the site menu. Each level-two section lists its chapters. Add new pages to Git and to the menu so they appear in the preview. The strict build checks internal links and anchors.

The **ORM guide** CI job builds the tracked pages from a fresh checkout. A missing menu destination, an unlisted chapter, a broken internal link or an unknown chapter fragment fails the strict build. Stage new chapters before running this check locally because the guide uses the Git index to select pages.

Run `python3 .github/scripts/check-guide-examples.py` to compile the two Rust blocks in the [upgrade walkthrough](docs/version-compatibility.md#upgrade-a-collection-read-from-rc2). It uses the quickstart lockfile for the released example and the external mapping consumer for the checkout example. The SQL Server integration job exercises both consumer applications on empty databases, including their migrations and writes.

## Where to read the guide

GitHub renders the [guide menu](docs/README.md) from the selected branch or tag. Follow its relative links to keep reading the same revision. To share a reproducible chapter, use the GitHub file permalink for the tested commit. The generated site is distributed as a local preview. Run the preview command above for live editing, or serve the strict build with `python3 -m http.server 8422 --bind 127.0.0.1 --directory target/guia` and open `http://127.0.0.1:8422/`. The repository uses GitHub Markdown for hosted reading.
