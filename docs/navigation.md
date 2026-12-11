# Navigation Properties

Navigation properties let an entity expose related entities as Rust fields while
keeping database access explicit. They are code-first metadata plus explicit
loading APIs; ordinary field access never performs I/O.

See also [Relationships and joins](relationships.md), [Query builder](query-builder.md)
and [Core concepts](core-concepts.md).

## Current Surface

The current implementation supports:

- `belongs_to` single navigation metadata and eager loading.
- `has_one` single navigation metadata and eager loading.
- `has_many` collection navigation metadata and batched or joined eager loading.
- explicit collection loading from a materialized entity or `Tracked<T>`.
- table aliases for repeated joins and self-joins.
- navigation join inference from `EntityMetadata.navigations`.
- lazy state wrappers that track loaded/unloaded state but never query by
  themselves.
- direct many-to-many modeling through an explicit join entity.

The current implementation intentionally does not support:

- direct `many_to_many` navigation attributes.
- hidden lazy loading from field access.
- implicit traversal of undeclared paths.
- automatic relationship persistence beyond the validated simple-FK tracking
  slice.
- stable graph tracking or relationship identity semantics beyond simple-FK
  relationship commands and reusing already tracked related snapshots during
  navigation materialization.

## Relationships without navigation fields

A structured foreign key is enough to create a database constraint and query for matching or missing related rows. A navigation field adds a place to store the loaded model and a selector for `include` in that direction. For example, an external `Department` with `employees: Vec<Employee>` can load `Department::Employees` even when an employee stores only `department_id`. The inverse collection is declared with `.inverse_many(Department::Employees)` on the employee's FK configuration. [Domain fields](../examples/external-mapping/domain/src/lib.rs) · [Relationship declaration](../examples/external-mapping/src/lib.rs)

## Native navigation fields

`#[derive(Entity)]` accepts `Option<T>` for `belongs_to` and `has_one`,
and `Vec<T>` for `has_many`. The field type supplies the target entity.
The attribute names the FK so two references to the same table can use
different columns.

```rust
#[derive(Entity, Clone)]
struct Order {
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id))]
    customer_id: i64,
    #[orm(belongs_to(foreign_key = customer_id))]
    customer: Option<Customer>,
}

#[derive(Entity, Clone)]
struct Customer {
    id: i64,
    #[orm(has_many(foreign_key = customer_id))]
    orders: Vec<Order>,
}
```

Use `Order::Customer` or `Order::fields().customer` to select the same
relation. Materializing the root initializes the reference to `None` and
the collection to an empty vector. Scalar fields such as `Option<String>`
and `Vec<u8>` keep their column mappings. When an Added root contains a native `has_many` vector of new dependents,
`save_changes()` inserts the root and children together and fills in their
keys. Use `first_tracked()` on an include query to edit the loaded rows. Filtered collections retain their original identities. Removing an item from a vector alone leaves its database row intact.
[Tracked order example](relaciones-y-escritura-de-grafos.md#crear-o-editar-con-save_changes)

Read a native field through the same builder:

```rust
let page = db.customers.query()
    .order_by(Customer::id.asc())
    .include(Customer::Orders.joined())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

The page size counts customers. Each customer receives all visible orders
in its vector, including an empty vector when it has none. A reference whose
target is absent or hidden by policy resolves to `None`. Use `then` to
continue from either field type. The SQL Server fixture compares the
inspected plans, executed SQL and materialized rows for native fields and
wrappers, including a path with three successive `then` calls.
[Integration test](../crates/sql-orm/tests/stage20/native_paths.rs)

## Wrapper Types

Navigation fields can also use wrapper types from `sql_orm::prelude`:

- `Navigation<T>`: eager single navigation value, empty until loaded.
- `Collection<T>`: eager collection navigation value, empty until loaded.
- `LazyNavigation<T>`: single navigation with loaded/unloaded state.
- `LazyCollection<T>`: collection navigation with loaded/unloaded state.

These wrappers are not persisted columns. `#[derive(Entity)]` excludes them
from `ColumnMetadata`, initializes eager wrappers empty, initializes lazy
wrappers unloaded, and emits neutral `NavigationMetadata`.

## Declaring `belongs_to`

Use `belongs_to` on the dependent entity. The same entity must also declare a
structured foreign key field.

```rust
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "todo")]
pub struct User {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(length = 120)]
    pub name: String,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "posts", schema = "todo")]
pub struct Post {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(foreign_key(entity = User, column = id))]
    pub user_id: i64,

    #[orm(length = 160)]
    pub title: String,

    #[orm(belongs_to(User, foreign_key = user_id))]
    pub user: Navigation<User>,
}
```

The macro validates that `foreign_key = user_id` points to a structured
`#[orm(foreign_key(entity = User, column = id))]` declaration and that the
target type matches.

## Declaring `has_one`

Use `has_one` on the principal entity when at most one dependent row should be
attached.

```rust
#[derive(Entity, Debug, Clone)]
#[orm(table = "profiles", schema = "todo")]
pub struct Profile {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(foreign_key(entity = User, column = id))]
    pub user_id: i64,

    #[orm(length = 200)]
    pub bio: String,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "todo")]
pub struct User {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(length = 120)]
    pub name: String,

    #[orm(has_one(Profile, foreign_key = user_id))]
    pub profile: Navigation<Profile>,
}
```

`has_one` reuses the `ForeignKeyMetadata` generated on the target entity. It
does not create a second constraint or a second migration path.

## Declaring `has_many`

Use `has_many` on the principal entity when many dependent rows can be attached.

```rust
#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "todo")]
pub struct User {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(length = 120)]
    pub name: String,

    #[orm(has_many(Post, foreign_key = user_id))]
    pub posts: Collection<Post>,
}
```

`has_many` also reuses the foreign key metadata declared on the target entity.
It is not a persisted field and it does not change insert/update payloads.

## Lazy Wrappers

Use `LazyNavigation<T>` or `LazyCollection<T>` only when the entity needs to
distinguish unloaded state from loaded empty state.

```rust
#[derive(Entity, Debug, Clone)]
#[orm(table = "posts", schema = "todo")]
pub struct Post {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(foreign_key(entity = User, column = id))]
    pub user_id: i64,

    #[orm(belongs_to(User, foreign_key = user_id))]
    pub user: LazyNavigation<User>,
}
```

Lazy wrappers are memory-only state containers:

```rust
assert!(!post.user.is_loaded());
assert!(post.user.as_ref().is_none());
```

They do not store a `DbContext`, `DbSet`, connection, transaction or pool
handle. `Debug`, `Clone`, `as_ref()`, `as_slice()` and normal field access do
not execute SQL.

## Navigation Metadata

Navigation declarations generate `NavigationMetadata` inside
`EntityMetadata.navigations`.

Metadata records:

- Rust field name.
- navigation kind: `BelongsTo`, `HasOne` or `HasMany`.
- target Rust type name.
- target schema and table.
- local columns.
- target columns.
- associated foreign key name when available.

This metadata is neutral. It lives in `sql-orm-core`, does not depend on
Tiberius, and does not generate SQL by itself.

## Navigation Joins

Navigation joins infer the `ON` predicate from metadata but still behave like
ordinary joins. They shape filters, ordering or projections; they do not attach
related entities to wrappers.

```rust
let posts = db
    .users
    .query()
    .left_join_relation(User::Posts.aliased("posts"))?
    .filter(Post::title.aliased("posts").contains("release"))
    .order_by(Post::id.aliased("posts").asc())
    .all()
    .await?;
```

Pass a typed navigation or FK descriptor to `inner_join_relation` or `left_join_relation`. They apply destination policies in the join condition. Compatibility methods and alias behavior are described in the [migration table](relationships.md#migrating-existing-calls).
Use `User::fields().posts.aliased("latest")` for a named join.

The helpers are fallible because they validate that the navigation exists and
that the target table matches the joined entity type.

## Including a relationship

Use `db.users.query().include(User::fields().posts)` for a collection and
`.include(User::fields().profile)` for a single navigation. Both return the
same graph builder. Chain further includes, filters and root pagination before
`.first().await?` or `.all().await?`. A nested path uses `.then(...)`.
See the [migration examples](query-builder.md#migrating-relation-names) for
joined loaders and aliases.

## Eager Loading Single Navigations

Use `include(relation.joined())` for one `belongs_to` or
`has_one` navigation.

```rust
let posts = db
    .posts
    .query()
    .include(Post::fields().user.joined())
    .filter(User::name.aliased("user").contains("Ana"))
    .all()
    .await?;

let author = posts[0].user.as_ref();
```

`include(relation.joined())` uses a `LEFT JOIN`, projects root columns normally, projects
included columns with internal aliases, materializes the included row with
`FromRow`, and attaches it through the generated `IncludeNavigation<T>`
contract.

When the related row is absent, the root row still materializes and the
navigation remains empty.

After configuring a single include, the builder still supports:

- `filter(...)`
- explicit joins
- `order_by(...)`
- `limit(...)` / `take(...)`
- `paginate(...)`
- `with_deleted()` / `only_deleted()` for the root entity
- `all().await`
- `first().await`

It intentionally does not expose `select(...)`, `all_as::<T>()` or
`first_as::<T>()`.

## Eager Loading Collections

Use `include(relation.joined())` for one `has_many`
navigation.

```rust
let users = db
    .users
    .query()
    .include(User::fields().posts.joined().max_joined_rows(2_000))
    .filter(Post::title.aliased("posts").contains("release"))
    .all()
    .await?;

let posts = users[0].posts.as_slice();
```

The current collection include implementation:

- uses one `LEFT JOIN`;
- projects root and related columns;
- materializes joined rows;
- groups rows by the root entity primary key;
- assigns each related collection to the correct root;
- returns each root entity once.

For `first()` or a paginated query the ORM selects the ordered roots first,
then loads their visible children in batches.

The default limit is 10,000 joined rows. The reader buffers up to the limit.
If another row arrives, it drops the stream and returns an error before mapping
entities or attaching collections. Tiberius drains pending response packets
before issuing the next request on that connection. Options include:

- `max_joined_rows(n)` to set a known bound.
- `unbounded_join()` to explicitly accept an unbounded joined result.
- Pass the plain descriptor to `include` to load children in key batches.

See the batching, filtering and transaction rules in the
[split collection guide](query-builder.md#split-collection-loading).

## Explicit Collection Loading

For a derived context use `db.entry(&mut user).load(User::Posts).await?` with either an ordinary or a tracked user. The explicit set loaders below remain available.

Use explicit loading when the root entity is already materialized.

```rust
let mut user = db.users.find(1_i64).await?.expect("user");

db.users
    .load_collection(&mut user, User::fields().posts)
    .await?;

assert!(!user.posts.as_slice().is_empty());
```

For tracked roots:

```rust
let mut user = db.users.find_tracked(1_i64).await?.expect("user");

db.users
    .load_collection_tracked(&mut user, User::fields().posts)
    .await?;

assert_eq!(user.state(), EntityState::Unchanged);
```

The tracked variant attaches the collection without marking the root as
`Modified`. If a related entity is already tracked in the same context,
`load_collection_tracked(...)` uses the registry-owned current snapshot for
that related identity. Related entities that are not already tracked are not
registered automatically.

The ordinary `load_collection(...)` path also reuses the registry-owned current
snapshot for already tracked related rows in the same context. It does not
track newly materialized related rows.

The current explicit loading cut supports `has_many` navigations where the root
has a simple primary key and the navigation local column is that primary key.

## Bounded Graph Loading

Independent paths of a single root can be loaded in one chain:

```rust
let user = db.users.query().filter(User::id.eq(1_i64))
    .include(User::fields().profile)
    .include(User::fields().posts)
    .first().await?;
```

Each path reads its related rows in batches on the same physical connection.

Use `.include(u.posts.then(Post::fields().user))` to load a nested path. You can also load a collection explicitly after materializing the root.

```rust
let mut user = db
    .users
    .query()
    .include(User::fields().profile.joined())
    .filter(User::id.eq(1_i64))
    .first()
    .await?
    .expect("user");

db.users
    .load_collection(&mut user, User::fields().posts)
    .await?;
```

This makes the I/O boundary visible: each database operation has an explicit
`.await`. It also avoids hidden per-row queries and keeps ownership simple.

## Many-To-Many

Direct many-to-many navigation is intentionally rejected:

```rust
#[orm(many_to_many(Role))]
pub roles: Collection<Role>,
```

Model many-to-many with an explicit join entity:

```rust
#[derive(Entity, Debug, Clone)]
#[orm(table = "user_roles", schema = "todo")]
pub struct UserRole {
    #[orm(primary_key)]
    pub id: i64,

    #[orm(foreign_key(entity = User, column = id))]
    pub user_id: i64,

    #[orm(foreign_key(entity = Role, column = id))]
    pub role_id: i64,

    #[orm(belongs_to(User, foreign_key = user_id))]
    pub user: Navigation<User>,

    #[orm(belongs_to(Role, foreign_key = role_id))]
    pub role: Navigation<Role>,
}
```

Then query and persist `UserRole` rows directly. This keeps schema, auditing,
tenant filtering, soft delete and relationship updates explicit.

## Projections And Raw SQL

Includes are for entity graph materialization. Projections are a separate route.

Use `select(...).all_as::<T>()` for flat DTOs:

```rust
#[derive(Debug, FromRow)]
struct PostSummary {
    id: i64,
    #[orm(column = "author_name")]
    author: String,
}

let rows = db
    .posts
    .query()
    .try_inner_join_navigation(Post::fields().user.aliased("user"))?
    .select((
        Post::id,
        SelectProjection::expr_as(sql_orm::query::Expr::from(User::name.aliased("user")), "author_name"),
    ))
    .all_as::<PostSummary>()
    .await?;
```

Raw SQL does not inspect navigation metadata, infer joins or attach wrappers.
When using raw SQL, write all joins and policy filters explicitly.

## Runtime Policies

Navigation loading preserves the existing `tenant` and `soft_delete` safety
rules.

For root entities:

- tenant filters are added to the effective root query;
- default soft-delete visibility is added to the effective root query.

For included entities:

- tenant filters are added to the include `JOIN ... ON` predicate;
- default soft-delete visibility is added to the include `JOIN ... ON`
  predicate;
- missing or filtered related rows leave the navigation empty instead of
  dropping the root row;
- tenant-scoped included entities fail closed when the active tenant is missing
  or incompatible.

Manual joins are different: filters on manually joined entities must be written
explicitly by the caller.

## Change Tracking Boundary

Choose the terminal according to how the result will be used.

- `include(...).first_tracked()` registers the root and remembers the included paths for editing through `save_changes()`.
- `include(...).first()` and `include(...).all()` return ordinary entity values.
- Ordinary reads leave newly materialized values outside the tracking registry.
- included related entities reuse registry-owned current snapshots when the
  same simple primary key is already tracked in the context.
- single navigation values assigned through the include contract on a
  `Tracked<T>` root do not mark the root as `Modified` and do not register the
  related entity.
- `load_collection_tracked(...)` attaches a collection to the tracked root
  without changing the root state to `Modified`.
- related entities loaded into wrappers are not automatically tracked, although
  already tracked related identities are replaced with their registry-owned
  current snapshots.
- mutating tracked navigation wrappers can cause `save_changes()` to persist
  the validated simple-FK relationship commands: dependent insert, FK move and
  optional removal as `SET NULL`.

The current identity-map slice is limited to canonical snapshot reuse for
related entities that are already tracked. It does not register loaded graphs,
does not preserve object identity for untracked roots, and does not make
relationship persistence graph-wide.

Relationship persistence is implemented only for the validated simple-FK
tracking slice. Tracked wrapper mutations can persist a new dependent insert,
move a dependent by updating its foreign key, or remove an optional
relationship by setting the FK to `NULL`. Required removals without explicit
dependent delete fail before SQL, and direct many-to-many remains modeled
through ordinary join entities.

## Validation

Navigation runtime behavior is covered by:

- unit tests for metadata, wrappers, aliasing and SQL compilation;
- `trybuild` fixtures for public valid and invalid navigation APIs;
- SQL snapshots for includes, aliases, repeated joins, self-joins, tenant,
  soft delete and parameter order;
- optional SQL Server integration test
  `crates/sql-orm/tests/stage20_navigation_runtime.rs`.

Run the focused runtime test with:

```bash
SQL_ORM_TEST_CONNECTION_STRING='<connection-string>' \
  cargo test -p sql-orm --test stage20_navigation_runtime -- --nocapture --test-threads=1
```

To keep the test tables for manual inspection:

```bash
KEEP_TEST_TABLES=1 SQL_ORM_TEST_CONNECTION_STRING='<connection-string>' \
  cargo test -p sql-orm --test stage20_navigation_runtime -- --nocapture --test-threads=1
```

The runtime test creates tables named:

- `dbo.sql_orm_nav_users`
- `dbo.sql_orm_nav_profiles`
- `dbo.sql_orm_nav_posts`
- `dbo.sql_orm_nav_payments`

Without `KEEP_TEST_TABLES=1`, the test drops those tables after it finishes.

## Limits

- `include(relation.joined())` loads one `belongs_to` or `has_one` navigation.
- `include(relation.joined())` loads one `has_many` navigation.
- Collections load in batches by default. Windowed reads page by root identity.
- Split collection loading supports single-column primary and relationship keys.
- explicit loading supports `has_many` only.
- explicit loading currently requires simple root primary keys.
- lazy wrappers never query by themselves.
- raw SQL does not attach navigation wrappers.
- DTO projections do not materialize navigation wrappers.
- graph tracking is limited to the validated simple-FK relationship persistence
  slice; broader graph persistence is not stable.
