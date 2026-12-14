# Version compatibility and upgrades

Check the dependency source in your application's `Cargo.lock` before copying a query. The table compares the `0.2.0-rc.2` and `0.2.0-rc.3` APIs. A registry dependency selects the published API. A Git revision or path selects the API in that checkout. For development features, pin the library and CLI together using the [installation guide](use-without-downloading.md). For the published API, consult the [tagged source](https://github.com/Estebanarteaga94/sql-orm/tree/v0.2.0-rc.2) and [versioned rustdoc](https://docs.rs/sql-orm/0.2.0-rc.2/sql_orm/).

## Choose the API for your dependency

| Capability | Published 0.2.0-rc.2 | 0.2.0-rc.3 |
| --- | --- | --- |
| Model and context | Derive `Entity` and register `DbSet<E>`. | Same path, plus infrastructure-owned mappings and mixed contexts. [External mapping consumer](../examples/external-mapping/README.md) |
| Read related rows | String navigation names, target type arguments and separate reference and collection builders. | One typed `include`, sibling and nested paths, filtered children, and native `Option<T>` / `Vec<T>` alongside wrappers. [Navigation](navigation.md) |
| Filter roots by related rows | Compose explicit joins and predicates. | `where_has` and `where_missing` accept typed paths or structured foreign keys. Loading still requires a navigation field. [FK tests](../crates/sql-orm/tests/foreign_key_queries.rs) |
| Compose and inspect queries | Fluent queries, DTO projections, grouping and aggregates. | Also `query!`, composed graph and DTO builders, and parameterized read-plan inspection. [Query composition](query-builder.md) |
| Raw SQL and Cargo features | Bound raw queries and commands. The facade offers `pool-bb8`. | Also optional `static-sql` for checked SELECT literals and CLI catalog commands for external objects. [Raw SQL](raw-sql.md) |
| Keys and graph writes | Simple-key entity tracking and CRUD. | Named composite keys for supported CRUD and tracking operations. Simple-key graphs support tracked child writes and immediate insertion of dependent inputs. [Composite key tests](../crates/sql-orm/tests/composite_crud.rs) · [Graph writes](relaciones-y-escritura-de-grafos.md) |
| Migrations | Snapshot diff, SQL review, update and targeted downgrade. | Same migration commands. Snapshot exporters can also include registered external maps. [Migration walkthrough](migrations.md) |

For older applications, `0.1.0` was the experimental baseline. The `0.2.0-rc.1` release documented navigation support, typed aggregation and single-key tracking. The `rc.2` release hardened generated SQL, raw parameters, transactions and migration parsing. The changelog records the package source revisions and detailed changes for those cuts. [Changelog](../CHANGELOG.md)

For a domain-defined email, compare the [published rc.3 getter and factory](customer-workflow.md#map-the-same-domain-on-published-rc3) with the [development converter and typed defaults](customer-workflow.md#map-the-storage-on-the-development-branch). Both examples compile against their respective dependencies.

## Upgrade a collection read from rc.2

Both examples use the same derived `User` with a `posts: Collection<Post>` navigation. They fetch users with their posts and bound the number of joined rows. The model and terminal can stay as they are.

**Published 0.2.0-rc.2**

```rust
let users = db.users.query()
    .include_many::<Post>("posts")?
    .max_joined_rows(500)
    .all().await?;
```

**0.2.0-rc.3**

```rust
let users = db.users.query()
    .include(User::Posts.joined().max_joined_rows(500))
    .all().await?;
```

On main the generated descriptor carries the target type and cardinality. Import `sql_orm::prelude::*` for `.joined()`. The include builder returns directly, so the remaining `?` belongs on the terminal. For batched loading, use `.include(User::Posts)`. When you paginate a collection on main, the ORM selects root identities first. [Tagged query builder](https://github.com/Estebanarteaga94/sql-orm/blob/v0.2.0-rc.2/crates/sql-orm/src/dbset_query.rs) · [Read guarantees by version](query-builder.md#read-guarantees-by-version)

## Replace removed calls and keep compatible ones

| Starting point | Replacement or compatible behavior on main |
| --- | --- |
| rc.2 reference `include::<Profile>("profile")?` | `include(User::Profile.joined())` preserves the direct joined read. |
| rc.2 `include_as` or `include_many_as` | Put the alias on the descriptor, e.g. `include(User::Posts.aliased("p").joined())`. |
| rc.2 collection `.split_query()` after `include_many` | Use the default typed `include(User::Posts)`. For explicit joined loading, configure the row limit on `.joined()`. |
| Earlier development spellings `include_one(rel)?`, typed `include_many(rel)?` and `.with(path)` | Use `include(rel.joined())` for the joined forms and `include(path)` for the path form. These spellings came from intermediate development revisions. |
| Main's `where_has_relation` and `where_has_path` | Both remain available. `where_has` accepts direct and nested descriptors. |
| Main's `include(path).filter_included(p)` | Remains available. `include_filtered(path, p)` places the child predicate beside the path. |
| Explicit collection loaders | On main the typed set loaders remain available. A derived context also accepts `db.entry(&mut user).load(User::Posts).await?` for ordinary and tracked roots. |
| Caller-scoped navigation joins | The typed `try_inner_join_navigation` and `try_left_join_navigation` remain available. Switching to `inner_join_relation` or `left_join_relation` applies destination visibility policies and can change the rows returned. |

The generated constant and `User::fields().posts` select the same navigation on main. Check aliases, visibility policies and batched versus joined loading when porting reports that refer to joined columns. [Relationship migration examples](relationships.md#migrating-existing-calls) · [Compiled relationship calls](../crates/sql-orm/tests/ui/relationship_methods_valid.rs)
