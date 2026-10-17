# Stability Audit

This audit records the public surfaces that remain deferred, blocked, or
explicitly unavailable as of the `0.2.0-rc.2` pre-release on 2026-05-22.
It is based on `README.md`, `CHANGELOG.md`, `docs/context.md`,
`docs/core-concepts.md`, `docs/api.md`, and public rustdoc in the root crate.

The master plan requested as `plan_orm_sqlserver_tiberius_code_first.md` is not
present at the repository root. The active plan file is
`docs/plan_orm_sqlserver_tiberius_code_first.md`.

The query-construction section below was refreshed on 2026-10-17 against
local source. Older runtime evidence retains its original dates and scope.

## Audit Result

The public surfaces that were previously marked as experimental were promoted
into the `0.2.0-rc.2` pre-release after Etapa 21 validation:

- `Tracked<T>`
- `EntityState`
- `DbSet::find_tracked(...)`
- `DbSet::add_tracked(...)`
- `DbSet::remove_tracked(...)`
- `DbContext::save_changes()`

These APIs are implemented, tested, and exported from the public crate for
explicit single-primary-key tracking. The current implementation keeps pending
`Added`, `Modified` and `Deleted` work in registry-owned snapshots after a
wrapper is dropped or consumed, marks `Modified` on mutable access before later
structural no-op detection, supports persistence through the existing simple-PK
CRUD routes, and does not track navigation graphs or relationship changes.
CRUD routes. Navigation loading still does not register loaded graphs
automatically, but the runtime now has a validated simple-FK relationship
persistence slice for tracked wrapper mutations: dependent insert, FK move,
optional removal as `SET NULL`, required removal rejection and conflicting
assignment rejection.

## Deferred Or Blocked Surfaces

These surfaces are documented as unavailable or blocked, not experimental:

| Surface | Current status | Next backlog stage |
| --- | --- | --- |
| `include_many(...).split_query()` | Public builder method exists, but execution returns a clear not-implemented error. Join-based collection include is the available path. | QRY-011, then QRY-012 for first/page of roots |
| Direct many-to-many navigation | Rejected; use an explicit join entity with ordinary foreign keys and supported navigation edges. | Future relationship-update design |
| Automatic lazy loading | Not available; lazy wrappers are state containers and never issue SQL by themselves. | Future explicit async loader design |
| Navigation graph tracking and relationship persistence | Simple-FK tracked relationship mutations are implemented and validated for dependent insert, FK move, optional `SET NULL`, required-removal rejection and assignment conflicts. Includes and explicit loads still do not register loaded graphs automatically. | Future relationship-update hardening |
| Query construction correctness and composition | Type/null/pagination/projection/alias gaps remain; current methods and limitations are documented in the query guide. | Etapa 30, QRY-001 through QRY-017 |
| `database downgrade` | Implemented in Etapa 23 as explicit-target script generation plus opt-in `--execute`; requires local `up.sql` checksum validation and executable `down.sql`. | Available with limits |
| `migration.rs` | Deferred from the migration MVP; current artifacts are `up.sql`, `down.sql`, and `model_snapshot.json`. | Future migrations stage |
| Composite primary key persistence | Metadata supports composite PKs, but public CRUD, Active Record, and tracking persistence remain centered on simple primary keys. | Future persistence hardening |
| Automatic policy filters over manually joined entities | Not available; `soft_delete` and `tenant` automatic filters apply to root entities and selected include predicates, not arbitrary manual joins. | Future policy/query design |

## Query Construction Review (2026-10-17)

Source review covered `DbSetQuery` and its include/grouped builders,
`sql-orm-query` ASTs, the SQL Server compiler and the Tiberius first-row path.
Seven temporary regression probes against the local crates confirmed:

| Probe | Observed current behavior | Pending task |
| --- | --- | --- |
| Numeric column compared with owned text, or used with `contains` | Accepted and compiled | QRY-007 |
| Predicate referencing a table absent from `FROM`/joins | Compiled | QRY-004 |
| `.eq(None::<i64>)` | Equality with a null parameter, not `IS NULL` | QRY-001 |
| Limit without ordering | Compiler rejects missing `ORDER BY` | QRY-005 retains this explicit limit contract |
| `u64::MAX` as a pagination limit | Converted to `-1` | QRY-002 |
| Zero pagination limit | Emitted without validation | QRY-002 |
| Allowlisted `LOWER` function with no arguments | Compiled as `LOWER()` | QRY-007 |

The probes passed by asserting these existing behaviors; they do not show
that the defects are fixed. A separate compile probe confirmed that partial
`select(...).all()` is accepted by the public Rust API. The tests lived outside
the repository; each implementation task must add permanent regression
coverage. No database queries or performance measurements were run for this
review. The root-policy alias issue and missing query shapes were established
by source inspection, not by a new runtime test.

The [query guide](query-builder.md), [aggregation guide](aggregations.md) and
[agent backlog](query-construction-tasks.md) distinguish
current behavior from target behavior. Updating documentation does not close
the implementation tasks.

## SQL Server Example Verification

`examples/todo-app` was revalidated against real SQL Server on 2026-05-17 using
local `tempdb`. The current recorded evidence covers fixture setup with
`sqlcmd`, the ignored smoke test using `DATABASE_URL`, HTTP read endpoints, and
the migration script apply path. Future release candidates should rerun the
same flow before claiming fresh validation.

## SQL Server Relationship Tracking Verification

The relationship tracking runtime matrix was validated against real SQL Server
on 2026-06-20 with `SQL_ORM_TEST_CONNECTION_STRING` configured only for the
test process. The recorded command was
`cargo test -p sql-orm --test stage21_graph_runtime`, and all four runtime
tests passed. The covered scenarios were dependent insert from a tracked
relationship mutation, FK move, optional removal as `SET NULL`,
required-removal rejection and conflicting assignment rejection.

## Rustdoc Findings

Public rustdoc already marks the same stability boundaries:

- `crates/sql-orm/src/tracking.rs` documents the explicit tracking contract
  and its runtime limits.
- `DbContext::transaction(...)` supports direct connections and, with
  `pool-bb8`, contexts created from `from_pool(...)` by pinning one physical
  pooled connection for the closure.
- `DbSetQueryIncludeMany::split_query()` documents that execution is not
  implemented.

No additional public rustdoc surface was found that presents the deferred
items above as stable.

## Documentation Consistency

The 2026-10-17 documentation update corrected stale query claims and examples:

- `count()` already preserves joins through `AggregateQuery`.
- Scalar/grouped aggregations are implemented; their guide now uses fallible
  `group_by(...)`, actual predicate constructors and matching DTO types.
- Ordinary `take/limit` examples include ordering, and known correctness gaps
  are explicit rather than presented as implemented safeguards.

The broader documentation continues to record these release boundaries:

- `README.md` lists the current limits and records real SQL Server validation
  dates for `todo-app` and relationship tracking runtime coverage.
- `CHANGELOG.md` separates the historical `0.1.0` release from the
  `0.2.0-rc.2` pre-release surface and the post-RC hardening backlog.
- `docs/api.md` and `docs/core-concepts.md` document deferred surfaces as
  current limits without treating typed aggregations or explicit simple-PK
  tracking as unavailable.
- `docs/context.md` records that Etapa 21 stabilized explicit tracking for the
  `0.2.0-rc.2` scope while leaving composite primary key tracking and broader
  graph persistence outside the validated simple-FK slice in the roadmap.

The remaining deferred items above should stay documented as limits until a
future release explicitly designs, implements, and validates them.
