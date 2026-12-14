<a id="tareas-de-mejora-del-orm"></a>

# ORM improvement tasks

These specifications extend the [seventeen query correctness and composition tasks](query-construction-tasks.md) reviewed at commit `67d9924` on December 10, 2026. Track execution by ID on the local board. A proposed method becomes available once its acceptance criteria are verified.

<a id="por-dónde-empezar"></a>

## Where to start

Start with QRY-001 through QRY-003 for correctness. VAL-001, VAL-002, API-001 and the first documentation corrections can proceed independently. QRY-011 through QRY-013 deliver root pagination with complete collections. API-002 and API-003 expose typed selectors. Verify nested paths and reports before macro parity. The sql! sequence starts at SQL-001. Offline validation, editor integration and optional connected checks are separate deliverables.

P1 covers correctness and foundational checks, P2 functional extensions and P3 later designs. Follow the [common validation procedure](query-construction-tasks.md#common-validation) and record commands, results and limitations in the local worklog. A runtime capability requires evidence from execution.

<a id="constructor-fluido"></a>

## Fluent query builder

### API-001

**P1 · Define the builder compatibility contract**

- **Dependencies.** None.
- **Deliverable.** Document entity, graph, DTO and group result shapes and their terminals. Specify additive typed relationship access, accumulated clauses, scopes and invalid combinations while preserving published signatures.
- **Acceptance.** Compile a legacy consumer and target examples. Compare includes, projections, grouping, take and first before and after the change, including repeated projections, two windows and pagination before grouping. Identify the legacy QRY-015 behavior.

[Public builder contract](../crates/sql-orm/src/query_contract.md)

### API-002

**P2 · Generate typed field and relationship selectors**

- **Dependencies.** API-001, QRY-007, QRY-017.
- **Deliverable.** Generate symbols carrying field type, source, target and cardinality across core, macros and facade. Reuse entity metadata and accept borrowed text where supported.
- **Acceptance.** Compile two relationships to the same target and a comparison with &str. Reject foreign relationships, text operations on integers and incompatible operands. Keep the legacy consumer compiling.

### API-003

**P2 · Retain filters and terminals after include**

- **Dependencies.** API-002, QRY-012, QRY-013.
- **Deliverable.** Expose multiple relationship loads through the typed facade. Preserve optional filters, ordering, pages, first/all and cloning. Counts exclude load-only joins but preserve explicit join multiplicity.
- **Acceptance.** Test a missing root, an empty root and one with twelve children. Page twenty distinct roots with complete children and stable tie-breakers. Deduplicate repeated paths and compare rows, order, counts and statements on SQL Server.

### API-004

**P2 · Resolve nested paths and relationship joins**

- **Dependencies.** API-003, QRY-010, QRY-017.
- **Deliverable.** Add descriptors and per-level loads. Integrate existence checks, navigation joins, self-join aliases and scoped policies. Preserve manual join rules.
- **Acceptance.** Filter parents by existence and load all visible children, an optional grandchild and a sibling collection. Cover two tenants, hidden and absent targets, transaction reuse, duplicate paths and batch failure without a partial graph.

### API-005

**P2 · Compose DTO projections and aggregates**

- **Dependencies.** API-002, QRY-006, QRY-014, QRY-015, QRY-016.
- **Deliverable.** Expose typed functions, aliases and reusable aggregates with first/all. Preserve WHERE versus HAVING, SQL types and nullability. Diagnose clauses that would silently lose a filter, projection or window.
- **Acceptance.** Allow nullable outer-join targets. Reuse a sum in selection and ordering, filter inputs after calling group_by and paginate groups. Reject graph/DTO mixing in either order, duplicate aliases and ungrouped columns before the driver.

<a id="macros-de-consulta"></a>

## Query macros

### MAC-001

**P2 · Implement the deferred query! core**

- **Dependencies.** API-002, API-003.
- **Deliverable.** Parse a root, filters, includes, parameters, ordering and pagination. Expand to the public facade with original spans. Accept an existing filtered builder and allow ordinary Rust terminals afterward.
- **Acceptance.** Compare fluent and macro types, SQL and binds for a key lookup and a page. Evaluate side effects once per occurrence. Compile from another crate with a renamed dependency and identify an unknown field at its token.

### MAC-002

**P2 · Extend query! to relationships, DTOs and reports**

- **Dependencies.** MAC-001, API-004, API-005.
- **Deliverable.** Lower existence, nested includes, aliased joins, select, distinct, grouping and HAVING to the same fluent plan.
- **Acceptance.** Compare results, parameter order and batch reads for existence queries, outer-join DTOs and grouped reports. Locate out-of-scope aliases, duplicate windows and incompatible projections.

<a id="t-sql-literal-comprobado-en-compilación"></a>

## Compile-time SQL literal checks

### SQL-001

**P2 · Define and parse the initial T-SQL subset**

- **Dependencies.** None.
- **Deliverable.** Evaluate dialect parsers using a reproducible corpus. Begin with static SELECT reads. Share @Pn binding rules with raw SQL and preserve literal byte ranges for diagnostics.
- **Acceptance.** Exercise supported joins and aliases, comments, bracketed identifiers, quoted strings and repeated parameters. Distinguish syntax, arity and unsupported constructs. Preserve existing raw() behavior.

### SQL-002

**P2 · Resolve sources against an offline snapshot**

- **Dependencies.** SQL-001.
- **Deliverable.** Use the consumer's versioned ModelSnapshot. Define schema, alias, ambiguity, type and nullability rules. Track catalog identity and include the snapshot as a build input.
- **Acceptance.** Accept valid offline SQL and diagnose missing or ambiguous objects. Editing only the snapshot must revalidate. Cover nondefault schemas and distinguish uncataloged external objects from invalid syntax.

### SQL-003

**P2 · Expose sql! diagnostics on stable Rust**

- **Dependencies.** SQL-002.
- **Deliverable.** Accept a SQL literal and Rust arguments. Reuse raw SQL binding and execution. Document FromRow mapping, type-checking scope and caller-managed policies.
- **Acceptance.** Run cargo check offline on good SQL and on a typo and missing bind. Compile fixtures check the SQL line, column and excerpt for escaped, raw, multiline and Unicode literals. Verify results and binds on SQL Server.

### SQL-004

**P3 · Optionally validate external metadata on SQL Server**

- **Dependencies.** SQL-003.
- **Deliverable.** Describe external views and tables through an explicit CLI command. Define metadata refresh, versioning and errors for objects that cannot be described.
- **Acceptance.** Distinguish a valid view, a changed shape and a missing object. Compile offline with the saved metadata. Give a connection diagnostic for the online command without disclosing SQL values, tokens or credentials.

The CLI implements catalog describe and catalog check. Integration coverage detects view type changes and missing objects. [Raw SQL guide](raw-sql.md#external-view-and-table-catalogs) · [external_catalog.rs](../crates/sql-orm-cli/tests/external_catalog.rs)

### SQL-005

**P3 · Highlight the exact SQL error range in the editor**

- **Dependencies.** SQL-003.
- **Deliverable.** Provide source ranges through an editor adapter. Stable compiler output points to the literal with an SQL excerpt. The editor maps the inner range to source.
- **Acceptance.** Test normal, raw and multiline strings, escapes, multibyte characters and protocol coordinates. Correct the text and confirm that the diagnostic clears in the same session.

The rust-analyzer adapter uses cargo check diagnostics. The LSP fixture checks UTF-16 ranges and clears four diagnostics after editing. [Raw SQL guide](raw-sql.md#highlight-sql-errors-in-the-editor) · [Editor integration test](../.github/scripts/test-sql-editor.py)

<a id="verificación-y-operación"></a>

## Verification and operations

### VAL-001

**P1 · Run live SQL Server integration in CI**

- **Dependencies.** None.
- **Deliverable.** Provision an ephemeral database and exercise CRUD, transactions, tenant isolation and relationships. Require evidence of connection and actual execution alongside the fast workspace checks.
- **Acceptance.** Missing connectivity or zero real cases must fail the job. Verify commit, rollback and two-tenant results, exercise pooled paths with the feature active and record a credential-free summary.

GitHub Actions ran 32 cases against SQL Server Developer, including isolation and transaction tests. [GitHub Actions run](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48717199501/job/149754544276)

### VAL-002

**P1 · Enforce joined-load row limits while streaming**

- **Dependencies.** None.
- **Deliverable.** Count rows in the Tiberius and collection paths and stop at limit + 1. Define stream draining or closure for safe connection reuse.
- **Acceptance.** Test N and N+1 with a materialized-row counter, failure without a partial graph and a subsequent query on the same connection. Preserve the explicitly unlimited path.

### VAL-003

**P2 · Inspect SQL, policies and loading without execution**

- **Dependencies.** QRY-003, QRY-011.
- **Deliverable.** Expose the effective plan, parameterized SQL, bind types and load phases. Identify batches that depend on unknown root keys. Reuse the compiler and planner.
- **Acceptance.** Inspect an aliased root with a collection without I/O. Snapshot policy predicates and batch templates, then compare with observed execution without logging sensitive values.

### VAL-004

**P2 · Certify a complete query workflow**

- **Dependencies.** API-004, API-005, MAC-002, VAL-001, VAL-003.
- **Deliverable.** Use shared data for fluent and macro existence filters, paginated roots, two load paths and a grouped report in CI.
- **Acceptance.** Compare pages, all visible children and group totals with independent SQL. An empty page performs only its root read. Check parameter limits and statement counts as root count grows. Include two tenants and soft-deleted roots and children.

The certification fixture passed locally on SQL Server Developer 2022 and in GitHub Actions. It compares fluent and macro results with independent JOIN, EXISTS and GROUP BY queries. [nested_paths.rs](../crates/sql-orm/tests/stage20/nested_paths.rs) · [Integration script](../.github/scripts/test-sqlserver.sh) · [GitHub Actions run](https://github.com/Estebanarteaga94/sql-orm/actions/runs/48717199501/job/149754544276)

<a id="persistencia-con-claves-compuestas"></a>

## Composite-key persistence

### PK-001

**P3 · Implement composite-key CRUD**

- **Dependencies.** None.
- **Deliverable.** Represent the ordered key explicitly. Find, insert, update and delete must use every key component and the applicable policies.
- **Acceptance.** Read and update two rows sharing their first component independently. Check incomplete and mistyped keys, tenant isolation, rowversion and single-key compatibility.

DbSet accepts named key components and orders binds by metadata. SQL Server tests cover CRUD, invalid keys, rowversion and isolation. [Unit of work](tracking-unit-of-work.md#composite-primary-key-design) · [API reference](api.md#composite-keys-in-dbset-crud) · [composite_crud.rs](../crates/sql-orm/tests/composite_crud.rs)

### PK-002

**P3 · Use composite keys in Active Record and tracking**

- **Dependencies.** PK-001.
- **Deliverable.** Carry the complete identity through Active Record, tracking, reconciliation and save_changes. Document composite FK limitations for graphs.
- **Acceptance.** Keep snapshots independent for keys sharing one component. Test assigned and generated identities, duplicate keys, rejected identity changes, conflicts and retry after rollback. Reject unsupported graph mutations before I/O.

SQL Server Developer tests verified complete identities, snapshots, concurrency and retry after rollback. Composite-key relationship mutations fail before a transaction opens. [API reference](api.md#composite-keys-in-dbset-crud) · [composite_crud.rs](../crates/sql-orm/tests/composite_crud.rs)

<a id="documentación-de-adopción"></a>

## Adoption documentation

DOC-006 through DOC-022 cover the [public guide roadmap](plan-guia-orm.md), including navigation, chapter verification, automation and release maintenance.

### DOC-001

**P1 · Correct release history and write guarantees**

- **Dependencies.** None.
- **Deliverable.** Verify tags and commits against the changelog, README, security and release guidance. Explain immediate CRUD, deferred saves and what an include registers.
- **Acceptance.** Trace features to their release, list later work under Unreleased and align pooling, tracking and downgrade descriptions.

### DOC-002

**P1 · Run the quickstart from an empty database**

- **Dependencies.** None.
- **Deliverable.** Use a consistent model, migration and lookup in the README, guide and external fixture. Retrieve the row before deleting it.
- **Acceptance.** From a new project, create and apply the schema, insert, read, update and delete a row. Compile the published example and record command, version and output.

### DOC-003

**P1 · Publish query guarantees and a policy matrix**

- **Dependencies.** None.
- **Deliverable.** Show Rust with generated SQL for nulls, ordering, limits and first. Compare root, include, manual join and raw SQL behavior for tenancy and soft delete.
- **Acceptance.** Link to version-specific tests. Show ON predicates preserving a root, and identify which predicates callers must add to joins and raw SQL.

<a id="relaciones-nativas-y-escritura-de-grafos"></a>

## Native navigations and graph writes

See the [order and lines walkthrough](relaciones-y-escritura-de-grafos.md) for the supported write paths.

### REL-001

**P1 · Map native Option and Vec navigations in derive**

- **Dependencies.** API-002.
- **Deliverable.** Infer target and cardinality from annotated fields and share one descriptor between the constant and fields(). An unannotated optional scalar stays a column.
- **Acceptance.** Compile optional belongs_to/has_one, vector has_many, two FKs to the same target and existing wrappers. Reject a collection on belongs_to and an incompatible FK at the field.

Verified in the linked implementation or regression fixtures. [entity_native_navigation.rs](../crates/sql-orm/tests/ui/entity_native_navigation.rs) · [Navigation guide](navigation.md#native-navigation-fields)

### REL-002

**P2 · Load native relationships through the existing builder**

- **Dependencies.** REL-001, API-004.
- **Deliverable.** Extend generated setters and shared materialization to native references and collections.
- **Acceptance.** Compare direct, joined and three-hop paths against wrappers on SQL Server. Cover missing targets, empty collections, pages with twelve or zero lines, tenant isolation, soft delete and transaction reuse.

Verified in the linked implementation or regression fixtures. [native_paths.rs](../crates/sql-orm/tests/stage20/native_paths.rs)

### REL-003

**P1 · Plan parent and child writes with generated keys**

- **Dependencies.** Existing single-FK relationship tracking.
- **Deliverable.** Extend the existing single-FK planner and reuse per-entity CRUD. Propagate generated keys after insert and reconcile identities after the unit succeeds.
- **Acceptance.** Check identity order, duplicate children, conflicting parents and contradictory FKs. Verify tenant and audit values, ambient transactions, rollback and retry.

Verified in the linked implementation or regression fixtures. [stage21_graph_runtime.rs](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-004

**P2 · Track a new order and its lines**

- **Dependencies.** REL-001, REL-003.
- **Deliverable.** Discover new lines on an Added root at save_changes and feed the shared planner. Distinguish existing references and new dependents.
- **Acceptance.** Register only the order with zero or two lines. Verify keys in memory and SQL Server, unchanged existing customer, rollback retry and zero writes on a second save.

Verified in the linked implementation or regression fixtures. [stage21_graph_runtime.rs](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-005

**P2 · Edit loaded tracked graphs**

- **Dependencies.** REL-002, REL-003.
- **Deliverable.** Add first_tracked on included queries. Retain per-path identity and original values. Reconcile Option/Vec changes with explicit wrapper operations.
- **Acceptance.** Load two of ten lines, edit one and add one. Expect one UPDATE and one INSERT with eight untouched rows. Cover reordering, omitted paths, changed references, optional unlinking, required FKs, explicit deletion and rowversion rollback/retry.

Verified in the linked implementation or regression fixtures. [stage21_graph_runtime.rs](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-006

**P2 · Insert an order and its lines with DbSet::insert**

- **Dependencies.** REL-001, REL-003.
- **Deliverable.** Bind NewOrder and NewLine through the declared relationship. Execute the graph plan immediately and return materialized server values.
- **Acceptance.** One insert needs no order ID on the child input. Test empty and multiple lines, flat inputs, three levels, default-only roots, identity/rowversion, policies and rollback when a second child fails, including pooled connections.

Verified in the linked implementation or regression fixtures. [stage21_graph_runtime.rs](../crates/sql-orm/tests/stage21_graph_runtime.rs)

### REL-007

**P2 · Publish executable graph read and write examples**

- **Dependencies.** REL-004, REL-005, REL-006.
- **Deliverable.** Compile a consumer demonstrating immediate insertion, deferred creation, filtered loading, editing and explicit deletion.
- **Acceptance.** Use SQL Server to compare persisted rows, returned identities and tracked state after intermediate failure, confirmed retry and outer rollback. Run wrapper and flat CRUD regressions.

Verified in the linked implementation or regression fixtures. [Graph write guide](relaciones-y-escritura-de-grafos.md#run-the-example)

<a id="ergonomía-de-los-métodos-de-relación"></a>

## Relationship methods

REL-008 through REL-010 were verified locally. The [relationship reference](relationships.md) documents the shipped methods.

### REL-008

**P2 · Unify inferred inner and left relationship joins**

- **Dependencies.** MAP-010 and existing navigation paths.
- **Deliverable.** Share FK, path, alias and policy resolution where contracts agree. Preserve manual joins, immediate Result errors, deferred composed errors and compatibility methods' visibility semantics.
- **Acceptance.** Compile DTO reports with and without navigation in both mapping modes. Compare INNER/LEFT SQL, binds and rows for name collisions, repeated FKs, null or hidden targets and composition after include. A left join retains the root.

Both builders share compatibility-join resolution. The parity fixture compares SQL, parameters and results across both mapping modes. [foreign_key_queries.rs](../crates/sql-orm/tests/foreign_key_queries.rs)

### REL-009

**P2 · Load a collection through an entity entry**

- **Dependencies.** Existing explicit collection loaders.
- **Deliverable.** Expose entry(...).load(...) for ordinary derived models and tracked handles. Resolve the set from the context and reuse existing loaders. Define map selection before extending this to external models.
- **Acceptance.** Creating the entry performs no I/O. Load visible children and represent an empty collection. Preserve Unchanged state, pending child edits and the active transaction. Reject another root's relationship or a bare FK at compile time. Start with single-column keys.

Verified in the linked implementation or regression fixtures. [context.rs](../crates/sql-orm/src/context.rs) · [nested_paths.rs](../crates/sql-orm/tests/stage20/nested_paths.rs)

### REL-010

**P2 · Certify relationship method migration in an external consumer**

- **Dependencies.** REL-008, REL-009.
- **Deliverable.** Update relationship and README examples with shipped signatures, compatibility aliases and differences. Document joined loads, aliases, row limits and migration of both join and explicit loader methods.
- **Acceptance.** Compile FK-only filtering, a joined DTO and explicit collection loading. Check negative descriptor cases, existing consumer calls and SQL Server regressions before advertising support.

The external consumer and negative compile fixtures passed. All 32 SQL Server integration cases passed locally. [relationship_methods_valid.rs](../crates/sql-orm/tests/ui/relationship_methods_valid.rs) · [Relationship reference](relationships.md#migrating-existing-calls)

<a id="reajuste-de-navegación-y-documentación"></a>

## Navigation API and documentation

REL-011 through REL-014 and DOC-004 through DOC-005 were verified locally for Unreleased. The [navigation guide](navigation.md), [order fixtures](../crates/sql-orm/tests/stage20/nested_paths.rs) and [external mapping fixtures](../crates/sql-orm/tests/external_relationships.rs) document results, binds, errors and compatibility.

### REL-011

**P2 · Unify existence and absence for direct and nested paths**

- **Dependencies.** REL-008, MAP-010.
- **Deliverable.** Accept FK links, navigation fields and typed paths in where_has and where_missing. Share correlated predicate construction. Preserve where_has_relation, where_has_path and supported aliases.
- **Acceptance.** Compare SQL Server rows and binds for derived and external models. Test empty orders, mixed lines, null FKs and hidden targets. Absence negates the entire path. Loading afterward keeps all visible lines.

### REL-012

**P2 · Attach child filters to an explicit path**

- **Dependencies.** API-004.
- **Deliverable.** Choose the exact edge that receives the predicate for sibling or nested includes. Preserve the last-selected-edge behavior of filter_included and reuse policy-aware loading.
- **Acceptance.** Reordering sibling and nested includes must return the same roots, pages and filtered children. Verify supported batch and joined strategies. Reject a path from another root at compile time.

### REL-013

**P2 · Agree on error propagation across builders**

- **Dependencies.** REL-011, REL-012.
- **Deliverable.** Compare entity, graph, group and DTO signatures and document a compatible transition for joins and paths. Identify existing Result-returning calls and migration cost.
- **Acceptance.** Show a joined projection and invalid path before and after migration. Specify the first retained error and behavior at inspection and execution for an alias conflict.

The agreed contract keeps Result on entity, graph and group relationship operations. Use .composed() to defer errors. The first error survives projection or transition to an include. [Query builder](query-builder.md#navigation-composition-on-main)

### REL-014

**P2 · Apply the navigation error contract**

- **Dependencies.** REL-013.
- **Deliverable.** Share path validation across affected builders and preserve alias and policy behavior of compatibility joins.
- **Acceptance.** Compile existing and new consumers. Compare valid SQL and binds and verify that invalid calls report the agreed error at inspection or execution without sending SQL.

### DOC-004

**P2 · Update navigation and query guides**

- **Dependencies.** REL-011, REL-012.
- **Deliverable.** Cover direct and nested queries, existence and absence, root versus child filters, entry collection loading and compatibility policies in navigation, relationships and query-builder guides.
- **Acceptance.** Link to compiled fixtures, show actual orders and lines for mixed data, validate links and fragments and identify main versus release behavior.

### DOC-005

**P2 · Synchronize the public API and upgrade guide**

- **Dependencies.** REL-014, DOC-004.
- **Deliverable.** Update the facade reference, builder rustdoc, README links and Unreleased notes. Identify error timing, calls requiring ? and the implemented subset of query! syntax.
- **Acceptance.** Compile current and migration examples from a consumer. Check signatures, menu links and the version or branch that provides each change.

<a id="mapeo-externo-y-dominio-independiente"></a>

## External mapping and independent domains

MAP-001 through MAP-004 establish the external read path. The REL tasks describe graph writes. [External mapping guide](mapeo-externo-de-entidades.md)

### MAP-001

**P1 · Define EntityMapping and adapt derived entities**

- **Dependencies.** None.
- **Deliverable.** Separate mapping type and returned model with static metadata and row materialization. Adapt Entity and FromRow while respecting trait coherence across crates.
- **Acceptance.** An infrastructure-local map materializes a model from another crate. Preserve conversion and domain constructor errors. DerivedMapping delegates to the original metadata and materializer.

The test materializes an external employee and distinguishes conversion errors from domain constructor errors. [Mapping tests](../crates/sql-orm/tests/entity_mapping.rs)

### MAP-002

**P1 · Define fluent mappings and typed fields**

- **Dependencies.** MAP-001.
- **Deliverable.** Expose EntityConfiguration and EntityBuilder with selectors such as Employee::id for keys and properties. Reuse column representations and types in query predicates.
- **Acceptance.** Compile renamed columns, Rust aliases and Option fields. Compile-fail tests reject a missing field, private access, a mismatched operand and an invalid property option.

[External mapping guide](mapeo-externo-de-entidades.md#configure-typed-properties)

### MAP-003

**P1 · Generate a map from external configuration**

- **Dependencies.** MAP-002.
- **Deliverable.** Generate metadata, a local extension trait and a materializer from one declaration per field. Support explicit getters and a domain factory. Check imported and fully qualified selectors with two maps.
- **Acceptance.** Verify one correct SQL column and selector, public fields, validated constructors, factory errors, duplicate registration and unsupported syntax.

The attribute generates selectors, metadata and materialization. Compile fixtures cover two maps for one model and invalid declarations. [External mapping guide](mapeo-externo-de-entidades.md#generate-the-mapping)

### MAP-004

**P1 · Register external sets alongside derived entities**

- **Dependencies.** MAP-003.
- **Deliverable.** Register MappedDbSet and DbSet in the same context. Use the existing builder and return external models from first and all.
- **Acceptance.** Verify a two-crate consumer returning Vec<Employee>, compare SQL, binds, rows and order in the same transaction, and compile the domain independently of ORM dependencies.

A split-crate consumer compares results, order and parameter types on one SQL Server transaction. [External mapping guide](mapeo-externo-de-entidades.md#query-from-a-context)

### MAP-005

**P2 · Integrate scalar CRUD and materialize returned rows**

- **Dependencies.** MAP-004.
- **Deliverable.** Feed mapped keys and column values into existing CRUD and reconstruct domain models using server-returned data.
- **Acceptance.** Verify generated identities, successful update, rowversion conflict, missing row, single-key delete, outer rollback and a factory rejecting a returned row after SQL execution.

[External mapping guide](mapeo-externo-de-entidades.md#write-externally-mapped-models) · [external_crud.rs](../crates/sql-orm/tests/external_crud.rs)

### MAP-006

**P2 · Integrate mapped policies and migrations**

- **Dependencies.** MAP-004, MAP-005.
- **Deliverable.** Export external metadata in snapshots for the CLI. Configure reusable tenant, audit and soft-delete policies on each map and obtain request values from the context.
- **Acceptance.** Equivalent derived and mapped schemas have an empty diff. Export both from a mixed context. Check isolation, visibility, audit values and soft-delete writes across two tenants on SQL Server.

The CLI exported the mixed context without a schema diff. Integration covered audit values and reads, writes and soft deletes under two tenants. [External mapping guide](mapeo-externo-de-entidades.md#migrations-and-policy-configuration)

### MAP-007

**P2 · Track externally mapped relationships and graphs**

- **Dependencies.** MAP-005, MAP-006, MAP-011.
- **Deliverable.** Integrate loaded paths with the unit of work. Include map identity when two maps share a domain type. Support native Option/Vec and the corresponding graph-write contracts.
- **Acceptance.** An edited child reached twice gets one update. Distinct maps with the same domain key retain independent snapshots. Exercise conflicting edits, stale versions, inserts and rollback.

A SQL Server fixture recorded one update for two paths to a child and a separate update for a second map targeting another table. [External mapping guide](mapeo-externo-de-entidades.md#track-and-write-external-graphs)

### MAP-008

**P2 · Verify external consumers and document adoption**

- **Dependencies.** MAP-007, MAP-010.
- **Deliverable.** Publish the split domain/infrastructure example, incremental adoption and private fields. State verified capabilities and limits.
- **Acceptance.** Build examples and compile fixtures, check workspace regressions and exercise reads, writes, relationships and migrations on SQL Server. Compare SQL, binds and rows with derive.

The consumer built the domain independently, applied the migration to an empty database and read back an edited child. [Runnable example](../examples/external-mapping/README.md)

### MAP-009

**P2 · Declare one FK with zero, one or two navigations**

- **Dependencies.** MAP-003, MAP-006.
- **Deliverable.** Declare the link once on the dependent map and resolve the target, PK and FK independently of model navigations. Register forward and reverse fields separately.
- **Acceptance.** All four field combinations produce one FK and compatible snapshots. Check required, nullable and unique FKs on SQL Server and distinguish two links to the same department.

The `external_relationships` tests compare the four snapshots and verify nullability, referential integrity, uniqueness and repeated FKs.

### MAP-010

**P2 · Query by foreign key without navigation fields**

- **Dependencies.** MAP-004 and MAP-009 for external mappings. The derived path uses structured FK metadata.
- **Deliverable.** Derive a typed link from a structured FK. External maps use the same resolution for existence, absence and INNER/LEFT joins. Retain scalar ID filters and previous navigation-based calls.
- **Acceptance.** Compare SQL, binds and rows for both models. Cover nullable and hidden targets, two tenants, a global catalog and repeated FKs. Reject include or then on a query-only link at compile time. Allow loading the declared direction.

The `map010_query_parity` test compares both modes on SQL Server. The `query_only_link_invalid` fixture checks load restrictions at compile time.

### MAP-011

**P2 · Enable include and then only on materializable directions**

- **Dependencies.** MAP-004, MAP-009, REL-002.
- **Deliverable.** Generate a selector and field assignment for each configured navigation. Reuse native Option/Vec materialization.
- **Acceptance.** Compile all four direction combinations. Reject query-only links, missing fields and invalid then hops. Verify inverse empty collections, nested paths and visible roots with hidden targets in SQL Server.

Compile fixtures cover all four domain shapes. The `map011_loads_external_navigations` test verifies both directions, nested loads, an empty collection and a hidden target.

## Customer mapping, value objects and typed SQL defaults

**Proposed after 0.2.0-rc.3.** The release supports explicit `property::<T>` and `has_key::<T>`, getters and whole-model factories. A writable map accepts a domain model for scalar CRUD. Its direct update writes the updatable columns. Existing tracked graph writes and the derived `Insertable` and `Changeset` paths provide regression baselines. [Released mapping API](https://github.com/Estebanarteaga94/sql-orm/blob/v0.2.0-rc.3/docs/mapeo-externo-de-entidades.md)

The following is the target syntax. Each task below identifies the part it delivers.

```rust
#[entity_mapping(Customer, writable)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("customers");
        b.has_key(Customer::id).generated_on_insert(Sql::new_sequential_id);
        b.property(Customer::name).has_max_length(100);
        b.property(Customer::email)
            .has_conversion(Email::value, Email::new)
            .has_max_length(100);
        b.property(Customer::phone).has_max_length(20);
        b.property(Customer::is_active).has_default(true);
    }
}
```

### MAP-012

**P1 · Infer property and key types from the external model.** Extend MAP-002 and MAP-003 so the consumer can use `Customer::id` and `Customer::name` without repeating their Rust types. Prototype how the generated selector obtains its type across crate boundaries on supported stable Rust. Preserve explicit generic calls and getters for private state.

**Acceptance.** Compile a separate dependency-free domain crate with UUID, string, Boolean, alias and nullable fields. Check that inferred and explicit configurations produce identical metadata, selectors and snapshots. Reject unknown fields, selectors from another model and incompatible options at the configuration call.

**Implemented after rc.3.** External maps infer built-in scalar types, aliases and nullable fields across crate boundaries. Owned-value getters support private state. Explicit selectors remain available for custom scalar types. [Configuration examples](mapeo-externo-de-entidades.md#generate-the-mapping) · [Metadata and snapshot checks](../crates/sql-orm/tests/external_configuration.rs)

### MAP-013

**P1 · Map a single-column value object in both directions.** Build on MAP-012. Accept a borrowed model-value encoder and fallible storage-value decoder through `has_conversion(Email::value, Email::new)`. Allow infrastructure to register a reusable converter, for example `has_converter(EmailConverter)`. Infer the storage type from the conversion signatures. Keep length, column name and nullability specific to each property.

**Acceptance.** Map the same domain `Email` on two entities without adding ORM traits to the domain. Construct public-field models with a converted property automatically. Preserve explicit factories for private state or cross-field invariants. On invalid stored text, return a mapping error identifying the column and carrying the domain error. Cover optional value objects, SQL NULL and incompatible converter signatures.

**Implemented after rc.3.** Configuration supports function pairs and reusable converters, including nullable fields and validating factories. The SQL Server test exercises full-model writes, reads and invalid stored text. [Mapping guide](mapeo-externo-de-entidades.md#map-a-single-column-value-object) · [Tests](../crates/sql-orm/tests/value_conversion.rs)

### MAP-014

**P2 · Use conversions consistently in queries, writes and tracking.** Depends on MAP-013. Bind `Customer::email.eq(email)` through the same converter used for persistence. Use the storage representation in schema metadata and convert returned rows back into the domain representation.

**Acceptance.** On SQL Server, insert, filter, update directly and edit through tracking using an `Email`. Check the bound text, column length and decoded result. Reload an inactive customer and preserve its stored status. Verify that rejecting returned data rolls back the write, including inside an existing transaction.

**Implemented after rc.3.** Named converters and explicitly typed function pairs bind domain operands in comparisons and membership predicates. SQL Server coverage verifies parameter type, inactive status, direct updates, tracked edits, rollback and savepoint recovery. Fully inferred function pairs currently expose storage operands. [Query examples](query-builder.md#filter-by-a-converted-domain-value) · [Runtime checks](../crates/sql-orm/tests/value_conversion.rs)

### MAP-015

**P2 · Accept insert inputs and partial update inputs on mapped sets.** Extend MAP-005 using the existing insert and changeset validation rules. Support an infrastructure-owned `NewCustomer` that omits a server-generated key and an `UpdateCustomer` that supplies only the requested edits. Keep direct full-model CRUD and tracked writes available. Apply conversions from MAP-013 to payload fields.

**Acceptance.** A name-only update preserves the stored phone, email and active flag. Distinguish an omitted nullable field from an explicit NULL. Reject writes to protected fields and verify tenant, audit and rowversion behavior. Compare returned domain values with full-model writes. Document when each call sends SQL.

**Implemented after rc.3.** Mapped scalar insert and update inputs accept domain values for named converters and explicitly typed function pairs. SQL Server coverage checks omitted and cleared fields, named keys, protected columns, tenant scope, audit values and stale versions. [Mapped input tests](../crates/sql-orm/tests/mapped_inputs.rs) · [CRUD guide](api.md#insert-and-partially-update-an-externally-mapped-model)

### DEF-001

**P1 · Define the shared catalog of typed defaults.** Represent constants and supported SQL Server expressions as structured metadata shared by derive and external configurations. Expose parameterless expressions as associated constants such as `Sql::utc_now`, `Sql::new_id` and `Sql::new_sequential_id`. Reserve parentheses for operations that take arguments.

**Acceptance.** Document and test the compatibility matrix for every current SQL Server type: integer widths, bit, decimal, money, float, UUID, date, time, datetime2, datetimeoffset, Unicode text, binary, rowversion and custom types. Include nullable columns, numeric bounds and precision, and the policy for explicitly registered custom types. Reject incompatible expression/column pairs and conflicts with identity, computed or rowversion columns. Preserve existing literal defaults and explicitly marked SQL fragments.

**Implemented after rc.3.** Both mapping styles share the literal compiler and named expression catalog. Compile-fail fixtures cover range, scale, UTF-16 length, custom types and generation conflicts. SQL Server integration tests exercise literal and temporal defaults. [Compatibility matrix](code-first.md#literal-defaults-and-storage-limits) · [Regression tests](../crates/sql-orm/tests/generated_defaults.rs)

### DEF-002

**P1 · Compile typed defaults into context-generated migrations.** Depends on DEF-001. Accept the catalog in entity derives and external maps. Lower both to the same SQL Server DDL. Validate default constants for converted properties against their storage type with MAP-013.

**Acceptance.** Generate initial and incremental migrations from a mixed `DbContext`. Compare snapshots and DDL for equivalent derived and external columns. Exercise adding, changing and removing a default constraint and rolling back a reversible change. Read a pre-feature snapshot and verify that an equivalent existing default yields an empty diff.

**Implemented after rc.3.** The mixed-context exporter regression generates initial, removal, addition and replacement migrations. The CLI applies them to SQL Server and restores the previous default on downgrade. An rc.3 snapshot with the same SQL produces an empty plan. [Migration walkthrough](migrations.md#change-a-default-constraint-from-the-context)

### DEF-003

**P2 · Separate a default constraint from database generation on insert.** Depends on DEF-001, DEF-002 and MAP-015. With `has_default(true)`, preserve an explicit `false` and allow an omitted input to use the database default. With `generated_on_insert(Sql::new_sequential_id)`, omit the UUID from the INSERT and return SQL Server's generated key. Keep application-assigned UUIDs supported.

**Acceptance.** Inspect SQL and returned values for application-assigned and database-generated UUIDs, an explicitly supplied nil UUID on an application-assigned column, a generated UTC timestamp, omitted values, explicit false and nullable values. Verify both mapping styles, immediate insert and tracked parent/child insertion. Propagate the returned key to child FKs and check rollback and retry.

**Implemented after rc.3.** Both mapping styles support generated UUID and UTC timestamp columns. Writable external maps accept scalar insert payloads. The SQL Server regression covers parent and child keys, rollback and retry. DEF-001 and DEF-002 cover the defaults catalog and migration diff. MAP-015 covers converted payloads. [CRUD guide](api.md#database-generated-values-on-insert) · [Regression tests](../crates/sql-orm/tests/generated_defaults.rs)

### MAP-016

**P2 · Document and validate the complete Customer workflow.** Depends on MAP-014, MAP-015 and DEF-003. Use a runnable consumer with separate domain and infrastructure crates. Show creation with `Email::new`, both UUID ownership choices, persistence, querying by email, partial editing and rehydration. Show the rc.3 getter/factory equivalent for readers on that release.

**Acceptance.** Build the consumer, generate migrations from its context and execute it against an empty SQL Server database. Use this fixture as the source for [DOC-023 through DOC-027](#documentation-tasks-for-customer-mapping-and-sql-defaults), which own the chapter updates and version checks.

**Implemented after rc.3.** The [Customer workflow](customer-workflow.md) builds one domain crate against two infrastructure mappings and exercises both UUID insert paths on SQL Server.

### MAP-017

**P3 · Evaluate multi-column value objects separately.** Follow MAP-013 with a design for `Money { amount, currency }`. Define column ownership, all-null and partially-null rows, constructor validation, comparison semantics and atomic updates before scheduling implementation.

**Acceptance.** Record a worked two-column example, its migration and query implications, and an explicit implementation or deferral decision. This evaluation can proceed independently of shipping the single-column Customer workflow.

**Evaluated.** First-class multi-column mapping is deferred. The [Money design decision](multi-column-value-objects.md) defines the storage pair, query semantics, atomic updates, migration requirements and current workaround.

## Documentation tasks for Customer mapping and SQL defaults

Update the English chapters alongside each verified implementation. MAP-016 supplies the shared runnable Customer example for these chapters. Keep examples labeled by dependency until a release contains the new API.

### DOC-023

**P1 · Document inferred selectors and value objects.** For MAP-012 and MAP-013, update the [configuration walkthrough](configuracion.md) and [external mapping guide](mapeo-externo-de-entidades.md). Show the same Customer with rc.3's explicit types, getter and factory, then with inferred selectors and a property converter. Explain storage type, nullability, reusable converters and when a whole-model factory still enforces cross-field invariants.

**Acceptance.** Compile the examples against their advertised dependencies. Demonstrate creating an active customer through its domain constructor, reloading an inactive customer and surfacing invalid stored email. After MAP-017, link its multi-column design decision and label its implementation status.

**Documented.** The configuration and external mapping chapters use the [verified Customer workflow](customer-workflow.md) for both dependency versions and link the [multi-column decision](multi-column-value-objects.md).

### DOC-024

**P2 · Document converted queries, insert inputs and partial edits.** For MAP-014 and MAP-015, update the [query builder](query-builder.md), [public CRUD reference](api.md) and [tracking guide](tracking-unit-of-work.md). Show the bound storage value for an email predicate. Compare full-model update, a name-only changeset and a tracked edit. Link the [policy guide](entity-policies.md) where request values or protected columns affect a write.

**Acceptance.** Cite compiled calls and SQL Server results showing that a name-only update preserves email and phone. Show how to leave a nullable field untouched or set it to NULL, when SQL executes and how a rowversion conflict reaches the caller.

**Implemented after rc.3.** The query, CRUD and tracking chapters link the converted filter and partial-update examples to SQL Server coverage, including policy and concurrency behavior.

### DOC-025

**P1 · Document the defaults catalog and context-generated migrations.** For DEF-001 and DEF-002, put the type compatibility matrix in [code-first modeling](code-first.md) and link it from [configuration](configuracion.md). Show the derive and external-map forms with associated constants such as `Sql::utc_now`. In [migrations](migrations.md), generate initial and incremental migrations from the same context and show what happens to the default constraint when changed or removed.

**Acceptance.** Compile a valid default and a type mismatch. Match the documented snapshot, forward SQL and rollback to generated artifacts. Cover old snapshots, converted storage types, nullability and conflicts with identity, computed and rowversion columns.

**Documented after rc.3.** The [type matrix](code-first.md#literal-defaults-and-storage-limits) and [context migration walkthrough](migrations.md#change-a-default-constraint-from-the-context) cover storage validation, generated snapshots and reversible SQL.

### DOC-026

**P2 · Explain defaulted inputs and generated IDs on insert.** For DEF-003, update the [CRUD reference](api.md), [graph writes](relaciones-y-escritura-de-grafos.md) and [tracking guide](tracking-unit-of-work.md). Cross-link to the DEF-002 migration example. Show a Customer insert with omitted, false and nullable inputs. Compare an application-assigned UUID with a database-generated UUID and UTC creation time.

**Acceptance.** Show the actual INSERT columns, returned model and generated parent key in a child's FK. Verify immediate and tracked writes, including rollback and retry. Explain the behavior of an explicit nil UUID on an application-assigned column.

**Documented and verified after rc.3.** The [CRUD guide](api.md#database-generated-values-on-insert) shows the SQL for omitted and explicit values. The [graph](relaciones-y-escritura-de-grafos.md#server-generated-uuids) and [tracking](tracking-unit-of-work.md#retry-a-tracked-insert-with-a-generated-key) guides follow the generated UUID through commit, rollback and retry.

### DOC-027

**P2 · Publish the versioned Customer walkthrough and verify its links.** Use the runnable fixture from MAP-016 and the chapters from DOC-023 through DOC-026. Add a reader entry to the [guide menu](README.md), link the [version matrix](version-compatibility.md) to the rc.3 workaround and the new examples, and update the [chapter inventory](inventario-guia.md) with the supporting fixtures.

**Acceptance.** Follow links from the menu through mapping, migration, querying and writes. Run the documented consumer on an empty SQL Server database, compile snippets with the dependencies they advertise and build MkDocs in strict mode. Identify the first shipped version per capability when published.

**Verified in the development guide.** The [Customer walkthrough](customer-workflow.md) is reachable from the menu and version matrix. Both the published rc.3 mapping and development consumer ran against a freshly migrated SQL Server database. The rendered links and anchors were checked locally.
