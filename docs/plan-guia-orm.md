<a id="plan-de-la-guía-pública-de-sql-orm"></a>

# Public guide roadmap

The guide lives in Git. Readers can follow the same menu on GitHub and on the generated documentation site. Write all documentation in English, including the guide, examples, API reference, design notes and releases. Use the public API, tests and release tags to establish which examples work with each version. The todo application is one consumer of the ORM.

The [guide home page](README.md) organizes chapters by reader intent. The [chapter inventory](inventario-guia.md) records the implementation evidence for each topic. Build the site from a clean checkout using the [preview instructions](../CONTRIBUTING.md#preview-the-guide). MkDocs renders the tracked Markdown. The local Astro prototype is independent of the published guide.

### DOC-006

**Inventory the API and audit the pages.** Compare the README and tracked pages with exports, the prelude, derives, features, CLI commands and consumer examples. Record the destination, version, evidence and editorial action for each capability. Account for removed methods, compatible aliases and differences between the latest release and main. The [inventory](inventario-guia.md) records the initial audit.

### DOC-007

**Design the menu and reader journeys.** Depends on DOC-006. Give each topic a canonical page and stable route. Use consistent English terminology. Readers must be able to find installation, external mapping, child loading, graph writes and migrations from the [guide home page](README.md).

### DOC-008

**Build the navigable guide from Git.** Depends on DOC-007. Track the home page, relative links, menu and site configuration. A clean checkout must support both GitHub navigation and a documented local build. Verify the sidebar, page contents, previous and next links, keyboard access and mobile navigation.

### DOC-009

**Rebuild installation and the first project.** Depends on DOC-006 and DOC-007. Cover prerequisites, compatible library and CLI versions, the first entity and context, migrations, CRUD and connection troubleshooting. The [quickstart](quickstart.md) was checked against two empty SQL Server databases. The released consumer inserted, read, updated and deleted Ana. The main consumer updated Ana María through her department. The [installation guide](use-without-downloading.md) identifies the dependency source for each path.

### DOC-010

**Explain models, contexts and external mappings.** Depends on DOC-007. Cover Rust and SQL Server types, nullability, keys, identity columns, indexes and generated values. Show set registration, mixed contexts and private-field materialization. The [modeling guide](code-first.md) maps the same employee table with derive and with an external map. Verification covered metadata, snapshots, materialization, query parity on SQL Server and snapshot export from the mixed context.

### DOC-011

**Document queries, DTOs and aggregates.** Depends on DOC-007. Explain composition from `query()`, nulls, aliases, joins, ordering, pagination, projections, groups, aggregates, subqueries and inspection. Identify execution errors and terminal result shapes. The [query guide](query-builder.md), [projections](projections.md) and [aggregate reports](aggregations.md) link to compiled examples. Verification covered paginated graphs, DTO aliases and parameters, and grouped report rows on SQL Server.

### DOC-012

**Document macros and raw SQL.** Depends on DOC-007. Compare a fluent query with `query!`. Cover `sql!`, parameter binding, typed reads and command execution. Explain grammar, features, catalogs, diagnostics and caller-managed policies. Include a reproducible compile error and a raw SQL example. Identify what is checked during compilation and what requires execution.

Verified locally. The [query macro guide](macro-consultas.md) compares fluent and macro results on SQL Server. The [raw SQL guide](raw-sql.md) covers the compile-fail diagnostics, offline catalog rebuild, bound reads and command execution checked by the public fixtures.

### DOC-013

**Integrate relationships and navigation.** Depends on DOC-010 and DOC-011. Build on REL-011 through REL-014 and DOC-004 through DOC-005. Cover foreign keys with zero, one or two navigation fields, cardinality, link entities, optional references, collections, wrappers, loading strategies and explicit loading. Show the roots and children returned by `where_has`, `where_missing` and `include_filtered`. Identify alias, visibility and mapping limits.

Verified locally. The [relationship guide](relationships.md#choose-the-directions-to-load) shows which directions support loading for derived models and external maps. The [navigation example](navigation.md#what-comes-back-for-the-same-product-filter) compares the three result graphs against the same SQL Server rows.

### DOC-014

**Explain writes, tracking and graphs.** Depends on DOC-010 and DOC-013. Compare direct CRUD, insert and update payloads, tracking, `save_changes`, concurrency and graph transactions. Use an order with new lines to demonstrate key propagation, partial edits, unlinking, deletion and rollback. Identify when each operation sends SQL and which mappings and key shapes it supports.

Verified locally. The [write comparison](tracking-unit-of-work.md#choose-when-to-write) covers immediate and deferred writes for derived entities and external maps. The [graph walkthrough](relaciones-y-escritura-de-grafos.md#what-survives-a-rollback) records persisted rows and tracked values after rollback. The order example and graph, composite-key, external CRUD and mapped tracking fixtures ran against SQL Server Developer.

### DOC-015

**Document policies and auditing.** Depends on DOC-010 and DOC-013. Explain how to declare and activate tenant, soft-delete and audit policies. For reads and writes, identify who supplies predicates and values. Verify a hidden target, a visible root and an audited write. Include joins, eager loading, tracking and raw SQL.

Verified locally. The [audited employee example](entity-policies.md#configure-a-request-and-verify-an-audited-write) shows the values stored by each operation. The [read matrix](entity-policies.md#read-policies-by-query-path) identifies who supplies target predicates and shows the rows returned for hidden departments.

### DOC-016

**Document connections, transactions and diagnostics.** Depends on DOC-009. Cover direct and pooled connections, features, context lifetime, timeouts, retries, tracing, slow queries, health and errors. Demonstrate commit and rollback, explain where SQL and parameters can be inspected, and tie common failures to reproducible checks.

Verified locally. An external consumer ran the [transaction example](transactions.md#basic-usage) against SQL Server Developer on direct and pooled connections. The [pool setup](transactions.md#pool-support) shows the consumer feature required by the generated constructor. Adapter tests cover operational settings, health checks, retries and telemetry.

### DOC-017

**Rebuild the migration and CLI guide.** Depends on DOC-009 and DOC-010. Cover snapshots, migration generation, SQL review, execution, history, destructive changes and downgrade. Reproduce creation, update and rollback on a disposable database. Verify each command against the stated CLI version and resulting schema.

Verified locally. The [migration walkthrough](migrations.md#recommended-flow) uses both snapshot inputs. On SQL Server Developer, repeating the update kept two history rows, rolling back the column left one, and rolling back the reviewed initial migration left zero. The guide records how to handle the generated attempt to drop the built-in schema.

### DOC-018

**Publish a version and upgrade reference.** Depends on DOC-006, DOC-011 and DOC-013. Build a feature and compatibility matrix with links to tags, changelog, rustdoc and tests. Give before-and-after examples for replaced methods and list retained aliases and removals. Assign each difference to a release or Unreleased and identify replacements where available.

Verified locally. The [version reference](version-compatibility.md) identifies published APIs, intermediate development spellings and current replacements. Both collection-read examples compiled in separate consumers against their stated dependencies.

### DOC-019

**Migrate content and preserve historical links.** Depends on DOC-008 through DOC-018. Keep the root README as the entry point. Connect chapters, crate and example READMEs, rustdoc and contributor information. Index design proposals and audits separately. Each old URL or fragment in the inventory should lead to current content or its replacement.

The shared package README, facade rustdoc, examples and contributor guide link to the public chapters. Design proposals and audits have separate menu sections. Local verification covered historical chapter links from the audited revision and the first navigable guide.

### DOC-020

**Automate documentation checks.** Depends on DOC-008 and expands as chapters land. Build the guide in CI from a clean checkout. Check menu entries, links, fragments and orphan pages. Tie examples to doctests, compile fixtures or SQL Server tests as appropriate. Demonstrate failure on a broken link and on an obsolete signature. Test each walkthrough against its advertised dependency.

The ORM guide CI job builds the site in strict mode and compiles both collection-read snippets using their consumer lockfiles. Local failure checks covered a missing page, an unknown fragment, a broken menu entry, an orphan chapter and the removed `include_many` signature on main. The existing SQL Server job runs the published and development walkthroughs. [Local validation](../CONTRIBUTING.md#preview-the-guide)

### DOC-021

**Validate the complete guide and its distribution.** Depends on DOC-019 and DOC-020. Walk through onboarding, navigation and upgrades on GitHub and the generated site. Document distribution. If GitHub Pages is selected, configure deployment and the repository base URL. Check resources and deep links under the actual preview or publication path and record the tested revision and reader URL.

Verified revision `6e28527` through the [GitHub reader permalink](https://github.com/Estebanarteaga94/sql-orm/blob/6e28527f3c7bac225f89748eb7e77124332e2505/docs/README.md) and the generated site served at `http://127.0.0.1:8422/`. Checked installation, CRUD, navigation, context policy setup, automatic migrations and upgrade links in both formats. The local crawl reached 32 pages and resolved 452 fragment targets. [Distribution and preview](../CONTRIBUTING.md#where-to-read-the-guide)

### DOC-022

**Integrate maintenance with pull requests and releases.** Depends on DOC-018 and DOC-020. Update contributor and release guidance for changes to signatures, features, CLI commands and behavior. Identify which source determines each versioned fact. Rehearse replacing a method and promoting Unreleased to a tag, checking affected pages, examples and references for users of the previous release.

The [contributor guide](../CONTRIBUTING.md#documentation) identifies the evidence for signatures, features, CLI commands and runtime behavior. The [release checklist](../RELEASE.md#promote-the-guide-to-a-release) covers promotion and previous-version links. In an isolated clone, the obsolete collection call failed on the development dependency. After restoring the replacement, a local rehearsal tag built the guide and compiled both consumers with the rc.2 lockfile and reference links preserved.
