# Relationships and joins

A foreign key describes which rows are related. A navigation field gives Rust a place to put the related values when you request them. On `main` you can declare a foreign key with zero, one or two navigations. The same distinction applies to derived entities and to domain models mapped from infrastructure.

The typed examples on this page target the development branch. The published rc.2 loader accepts navigation names such as `include_many::<Employee>("employees")?`. See the [loader migration table](query-builder.md#migrating-relation-names) when upgrading.

## Declaring a foreign key

Suppose employees may belong to a department. Start with the columns needed by the database:

```rust
use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Department {
    #[orm(primary_key)]
    id: i64,
    active: bool,
}

#[derive(Entity, Clone)]
struct Employee {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Department, column = id))]
    department_id: Option<i64>,
}
```

The dependent (`Employee`) stores the FK. `Option<i64>` allows SQL `NULL`. Use `i64` for a required department. Even without navigation fields, the structured FK supplies a typed link for queries:

```rust
let employees = db.employees.query()
    .where_has(Employee::Department, Department::active.eq(true))?
    .all().await?;
```

This returns employees whose department is visible and active. Use `where_missing` with the same predicate to find employees with no such match, including those with a null FK. Use `inner_join_relation` or `left_join_relation` to select columns from both tables into a DTO. Repeated FKs such as `home_id` and `backup_id` have separate selectors. For a map declared in infrastructure, the FK link belongs to the map, for example `EmployeeMap::Department`. [Derived and external FK query tests](../crates/sql-orm/tests/foreign_key_queries.rs)

## Choose the directions to load

Extend the preceding model with the fields for the reads your application needs. To load in **both** directions, add this field to `Employee`:

```rust
#[orm(belongs_to(foreign_key = department_id))]
department: Option<Department>,
```

And this field to `Department`:

```rust
#[orm(has_many(foreign_key = department_id))]
employees: Vec<Employee>,
```

| Fields present in the model | Available includes |
| --- | --- |
| Only the scalar FK | Query through the FK. Neither model has a field to populate with an include. |
| Only `Employee.department` | `db.employees.query().include(Employee::Department)` |
| Only `Department.employees` | `db.departments.query().include(Department::Employees)` |
| Both | Either include, or a nested path using both selectors |

The navigation `Option<Department>` can be empty even for a required FK, for example when the navigation was omitted or its target was hidden by a policy. Column nullability comes from `department_id`. A plain `Vec` starts empty. If the application needs to distinguish an unloaded collection from a loaded empty collection, the lazy state wrappers expose that distinction. Reading a field performs no database I/O. [Navigation fields and wrappers](navigation.md)

## Configure the same relationship in infrastructure

An external map puts the relationship declaration on the dependent. With both fields present in the domain and both maps registered, the relevant lines of `EmployeeMap::configure` are:

```rust
b.property::<Option<i64>>(Employee::department_id);
b.belongs_to::<DepartmentMap>()
    .foreign_key(Employee::department_id)
    .navigation(Employee::Department)
    .inverse_many(Department::Employees);
```

Keep only the navigation modifiers that have corresponding domain fields. The four combinations in the table produce the same FK and migration snapshot. Import the generated selector traits from the mapping module when querying. The runnable directory example uses only the inverse collection and a domain factory to initialize it. [Complete map](../examples/external-mapping/src/lib.rs) · [Snapshot equivalence tests](../crates/sql-orm/tests/external_relationships.rs)

**One-to-one.** Enforce uniqueness on the dependent FK. For a derived model, mark the FK column `#[orm(unique)]` and use `has_one` for a principal-side reference if you need it. For an external map, chain `.unique()` on the relationship and optionally `.inverse_one(...)`. Use `Option<Box<T>>` when two singular fields would otherwise make the Rust types recursively sized. [One-to-one configuration](../crates/sql-orm/tests/external_relationships.rs)

**Many-to-many.** Model the link table as an entity with two foreign keys, such as `UserRole { user_id, role_id }`. Query through that entity and insert or delete its row to change membership. [Composite-key CRUD](api.md#composite-keys-in-dbset-crud)

## Read a graph or project a report

With both navigations declared, this query loads departments, their employees, and the department of each employee on the selected page:

```rust
let departments = db.departments.query()
    .include(Department::Employees.then(Employee::Department))
    .order_by(Department::id.asc())
    .paginate(PageRequest::new(1, 20))
    .all().await?;
```

Each `then` starts at the preceding destination. Chain another `include` on the query for an independent root path. The default loader batches keys. Paging counts departments and loads the visible employees for those roots. To request joined loading for an edge, use `.include(Employee::Department.joined())`. For a department from a derived set, use `db.entry(&mut department).load(Department::Employees).await?` to load the collection after fetching the root. For an external map, request the navigation through the originating mapped set when building the query. [Nested graph tests](../crates/sql-orm/tests/stage20/nested_paths.rs) · [Loading strategies](query-builder.md#split-collection-loading)

Choose `where_has` to qualify roots by the existence of a child. Use `where_missing(path, predicate)` for the complementary roots, including parents with an empty collection. Pass a direct descriptor or a nested `then` path. Choose `include_filtered(path, predicate)` to restrict children on that edge while keeping parents. The existing `filter_included` method targets the most recently selected edge. For a flat report, choose a join and `select_as::<Dto>(...)`. Inferred relationship joins and navigation loads apply the destination's configured tenant and soft-delete rules. With a manual join, supply the destination predicates explicitly. [Compare the orders and lines each filter returns](navigation.md#what-comes-back-for-the-same-product-filter) · [Policies by query path](entity-policies.md#read-policies-by-query-path)

## Relationship methods on main

### Join a table for filtering, ordering or projection

Use `inner_join_relation` or `left_join_relation` with either a navigation or a structured FK. Use `aliased` when the same table appears more than once, and use the same alias on its columns. This query returns employees in active departments:

```rust
let employees = db.employees.query()
    .inner_join_relation(Employee::Department.aliased("dept"))?
    .filter(Department::active.aliased("dept").eq(true))
    .order_by(Employee::id.desc())
    .take(20)
    .all().await?;
```

Choose `left_join_relation` to preserve unmatched roots. A subsequent `filter` on a joined column can exclude those roots again. For a custom `ON` predicate use `inner_join::<T>(on)` or `left_join::<T>(on)`. A join alone returns the root model. For a DTO use `select_as::<Dto>(columns).all()`, or `select(columns)` followed by `all_as::<Dto>()` or `first_as::<Dto>()`. [Joins and aliases](projections.md#joins-and-aliases)

### Select a loading strategy

```rust
let departments = db.departments.query()
    .include(Department::Employees.joined().max_joined_rows(2_000))
    .all().await?;
```

- `include(Department::Employees)` loads the collection in key batches. `include(Employee::Department.joined())` loads a singular reference using a left join.
- For an unwindowed joined collection, `max_joined_rows(n)` caps the SQL rows read before grouping them into roots. The default is 10,000. `unbounded_join()` explicitly removes that cap. For a root page or `first()`, the collection loader selects roots first and fetches their children in batches.
- `Department::fields().employees` selects the same navigation as `Department::Employees`. For code using the former `include_one` or `include_many` calls, use `include` and choose the strategy on the descriptor. [Migration table](query-builder.md#migrating-relation-names)

### Load a collection after fetching the parent

Use `db.entry(&mut entity).load(relation)` for either an ordinary or a tracked root. The context resolves the declared `DbSet`. Creating the entry only takes a borrow; the database read happens when you await `load`.

```rust
if let Some(mut department) = db.departments.find_tracked(7_i64).await? {
    db.entry(&mut department)
        .load(Department::Employees)
        .await?;
    let employees = department.employees.as_slice();
    // Read the loaded employees here.
}
```

Use the originating context (or the transaction context inside `transaction`). This entry API supports `has_many` on a derived `DbSet` with a simple root key. For a `MappedDbSet`, select the intended map through its set and load declared paths with `include`. Loading alone leaves an unchanged tracked root unchanged. To fetch and edit an included graph in one query chain, use `include(...).first_tracked()`.

### Inspect navigation values in memory

`as_ref()` borrows a reference from `Navigation<T>` or `LazyNavigation<T>`. `as_slice()` borrows the items of a `Collection<T>` or `LazyCollection<T>`. With a lazy wrapper, check `is_loaded()` to distinguish an unloaded navigation from a load that found no visible related row. These accessors perform no I/O. Native `Option<T>` and `Vec<T>` offer their ordinary Rust accessors. [Navigation properties](navigation.md)

### Migrating existing calls

| Existing call | Preferred call on main | Behavior to check |
| --- | --- | --- |
| `q.where_has_relation(nav, p)?` or `q.where_has_path(nested, p)?` | `q.where_has(nav, p)?` or `q.where_has(nested, p)?` | For absence, use `where_missing` with the same descriptor. |
| `q.include(path).filter_included(p)` | `q.include_filtered(path, p)` | The predicate applies to the final edge. |
| `q.try_inner_join_navigation(nav)?` | `q.inner_join_relation(nav)?` | The recommended join applies the destination tenant and soft-delete predicates. |
| `q.try_left_join_navigation(nav)?` | `q.left_join_relation(nav)?` | Destination policies go in the join condition, preserving unmatched roots. |
| `db.departments.load_collection(&mut department, rel).await?` | `db.entry(&mut department).load(rel).await?` | Loads the collection on the ordinary entity. |
| `db.departments.load_collection_tracked(&mut tracked, rel).await?` | `db.entry(&mut tracked).load(rel).await?` | Reuses tracked child values and preserves the root's tracking state. |

The existing methods remain available. Compatibility navigation joins use caller-managed destination visibility and leave a target unaliased unless requested. If a report refers to joined columns, give its path and column selectors the same explicit alias, as in the example above. On a plain, included or grouped query the recommended joins return `Result`. On a composed DTO query they preserve the deferred error until inspection or execution. [Compiled consumer example](../crates/sql-orm/tests/ui/relationship_methods_valid.rs)

## Save related rows

| Intent | Operation on main |
| --- | --- |
| Create a new order and its lines immediately | For a derived `Insertable` input, mark its child inputs with `#[orm(relation = Order::Lines)]` and call `db.orders.insert(input).await?`. |
| Stage the aggregate | Pass the populated model to `add_tracked`, then call `db.save_changes().await?`. The context propagates the generated parent key to the new dependents. This path also supports writable external maps. |
| Edit an existing line through its order | Load `Order::Lines` with `first_tracked().await?`, edit the loaded child and call `save_changes()`. A filtered include tracks the children actually loaded. |
| Remove a relationship or delete a child | A nullable FK permits unlinking. A required FK needs a valid parent or an explicit delete. To delete a persisted line, mark it with `remove_tracked` and save. Removing an item from a vector alone does not request a SQL `DELETE`. |

Ordinary `first` and `all` are read terminals. Graph writes require simple keys. `MappedDbSet::insert` writes the mapped root's scalar values. The tracked aggregate path handles its children. [Executable order example](../crates/sql-orm/examples/order_graph.rs) · [External graph writes and rollback](mapeo-externo-de-entidades.md#track-and-write-external-graphs)

## Legacy String Syntax

The string syntax remains supported for compatibility:

```rust
#[orm(foreign_key = "users.id")]
pub owner_id: i64,

#[orm(foreign_key = "todo.users.id")]
pub owner_id: i64,
```

With two segments, the referenced schema defaults to `dbo`. With three segments, the first segment is the schema.

## Constraint Names

If no name is declared, the derive generates a stable name from the local table, local column, and referenced table.

Generated names are intended for deterministic metadata and migration output, not as a public naming convention guarantee for all future releases.

## Delete Behavior

The current public surface supports:

- `#[orm(on_delete = "no action")]`
- `#[orm(on_delete = "cascade")]`
- `#[orm(on_delete = "set null")]`

`set null` requires the local column to be nullable. The derive rejects non-nullable `set null` at compile time.

## Metadata Helpers

`ForeignKeyMetadata` and `EntityMetadata` expose helpers for inspecting relationships by name, local column, or referenced table. These helpers are for inspection, migrations, and tooling; they do not execute queries.

## Migrations and DDL

Derived foreign keys enter the code-first pipeline as normal metadata:

```text
EntityMetadata -> ModelSnapshot -> MigrationOperation -> SQL Server DDL
```

Generated DDL uses:

```sql
ALTER TABLE ... ADD CONSTRAINT ... FOREIGN KEY ... REFERENCES ...
```

and preserves `ON DELETE` when applicable.

The public derive syntax declares foreign keys from individual fields. Snapshots, diffs, and DDL already have shapes for composite foreign keys, but automatically deriving them from public attributes is outside this phase.
