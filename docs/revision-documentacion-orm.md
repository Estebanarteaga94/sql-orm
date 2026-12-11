<a id="revisión-de-la-documentación-pública-de-sql-orm"></a>

# Public documentation review

Review of commit `67d9924` on December 8, 2026, compared with `v0.2.0-rc.2`. DOC-001 addressed findings 1 and 5, DOC-002 verified the empty-database walkthrough, and DOC-003 documented the read and policy guarantees in findings 3 and 4. The observations below refer to the reviewed commit. For current behavior see the [quickstart](quickstart.md), [version-specific read guarantees](query-builder.md#read-guarantees-by-version) and [navigation guide](navigation.md).

<a id="1-identificar-la-versión-que-ofrece-cada-capacidad"></a>

## 1. Identify the release that supplies each feature

The README recommended rc.2 while describing dependent insertion through tracked relationships. The changelog attributed the behavior to rc.1, but the tagged rc.2 README still listed graph persistence as pending. Dependent insertion and optional unlinking landed after the tag in `f9c06c0` and `451fe4a`. [README](../README.md#current-limits) · [Changelog](../CHANGELOG.md)

The security policy described pooled transactions as blocked while release guidance still described 0.1.0. The transaction guide explained how `pool-bb8` reserves a physical connection for the transaction. [Security policy](../SECURITY.md#current-limits) · [Release guidance](../RELEASE.md) · [Transactions](transactions.md#pool-support)

**Acceptance.** Trace each advertised released feature to its tag. Record post-tag changes under Unreleased and align the security and release guides with the transaction contract.

<a id="2-completar-el-primer-recorrido-desde-una-base-vacía"></a>

## 2. Complete the first project from an empty database

The quickstart declared `sales.customers` and inserted before creating the schema. It deleted the row before demonstrating the lookup. The README filtered on `User::active` even though its model declared only ID, email and name. [Quickstart](quickstart.md) · [Model](../README.md#quick-example) · [Filter](../README.md#query-builder)

**Acceptance.** A new Rust project and empty database can generate and apply a migration, insert, retrieve by key, update and delete a row. Show the expected read result and compile the published example. [Migration workflow](migrations.md#recommended-flow)

<a id="3-explicar-qué-garantiza-el-constructor-de-consultas"></a>

## 3. Explain query builder guarantees

The README advertised typed queries. Three behaviors from the specialized guide affected everyday usage at the reviewed commit.

| Intent | Behavior at the reviewed commit |
| --- | --- |
| Find nulls | `is_null()` emitted IS NULL. Equality against a bound null failed to match the intended rows. |
| Limit rows | OFFSET/FETCH required ordering. Adding a unique tie-breaker gave deterministic selection. |
| Read one row | First returned one row to the caller without an implicit SQL limit. In a simple query, ordering and taking one also limited server work. |

**Acceptance.** Show Rust alongside generated SQL and link compiler tests. Follow proposed behavior changes through the task plan. [Predicates](query-builder.md#predicates) · [Pagination](query-builder.md#pagination-and-limits) · [First row](query-builder.md#first-row) · [Query tasks](query-construction-tasks.md)

<a id="4-mostrar-dónde-se-aplican-los-filtros-de-tenant-y-borrado-lógico"></a>

## 4. Identify where tenant and soft-delete filters apply

The policy guide covered roots. Related targets and raw SQL required separate guides. The reviewed release used the following default visibility rules on policy-enabled models.

| Read path | Policy behavior |
| --- | --- |
| Root query | The ORM added tenant and soft-delete predicates to the effective query. |
| Named singular or collection include | Target predicates went in ON. A hidden target left the visible root with an empty navigation. |
| Manual join | Root policies remained active. The caller supplied target predicates. |
| Raw SQL | The caller supplied predicates for every participating entity. |

**Acceptance.** Put the matrix and equivalent include and manual join examples in the policy guide. Identify the predicates supplied by each party. [Tenant policies](entity-policies.md#tenant) · [Navigation policies](navigation.md#runtime-policies) · [Raw SQL](raw-sql.md#tenant-and-soft-delete)

<a id="5-aclarar-cuándo-se-escriben-los-cambios"></a>

## 5. Explain when writes happen

The stability audit described relationship tracking as absent and then listed supported single-key relationship changes in the same paragraph. This obscured the choice between direct CRUD, tracking and loading. [Stability audit](stability-audit.md#audit-result)

| Operation | Observable behavior |
| --- | --- |
| Direct `DbSet::update(...).await` | Sends the update at the call. An enclosing transaction controls final commit. |
| `find_tracked(...)`, edit, then `save_changes()` | The context writes effective changes to persisted fields when saving. |
| Ordinary include | Loads relationships. Explicit tracked operations at the reviewed commit could insert a dependent, move a single FK or unlink an optional relationship with SET NULL. |

**Acceptance.** Show all three paths, when each emits SQL, and the first version supporting each mutation. Align the audit with these limits. [Public API](api.md) · [Tracking and navigation](tracking-stability.md#navigation-interaction) · [Persistence tests](../crates/sql-orm/tests/stage21_graph_runtime.rs)
