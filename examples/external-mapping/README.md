<a id="adoptar-el-mapeo-externo-por-entidad"></a>

# Adopt external mapping one entity at a time

This example uses the ORM from the current checkout. The independent `directory-domain` crate defines departments and employees. The `directory-storage` crate declares their tables and relationship, alongside a derived `Office` in the same context. [Domain](domain/src/lib.rs) · [Infrastructure](src/lib.rs)

For column configuration, set registration and timeouts, see the [configuration guide](../../docs/configuracion.md).

<a id="ejecutar-el-recorrido"></a>

## Run the example

From the repository root, set `DATABASE_URL` to an **empty, disposable SQL Server database**. The account needs permission to create tables and insert and update rows. Run the script below.

```sh
bash .github/scripts/test-external-mapping.sh
```

The script checks the domain on its own, generates a migration from `Directory` in a temporary directory, applies it with the local CLI and runs the application. It leaves the migration history, three mapped tables, a department and its employee in the database. The executable prints the generated keys and the name read after the update. [Script](../../.github/scripts/test-external-mapping.sh) · [Application](src/main.rs)

To review the migration first, run these commands from the repository root.

```sh
cd examples/external-mapping
cargo build --locked --bins
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- \
  migration add CreateDirectory --snapshot-bin model_snapshot
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- database update
```

Inspect the generated tables and the foreign key from `employees.department_id` to `departments.id`. To apply the migration and exercise reads and writes, run the following commands.

```sh
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- database update --execute
cargo run --locked --bin directory-storage
```

<a id="migrar-un-contexto-existente"></a>

## Migrate an existing context

1. Pick one entity. Preserve its physical table, schema, columns, types and policies in the infrastructure map. Keep construction rules in the domain. Here `Department::restore` validates a private key and `.getter(Department::id)` reads it. The adapter converts a factory rejection into an `OrmError`.
2. Register `MappedDbSet<DepartmentMap>` in the existing context. Other sets, such as `DbSet<Office>`, can still use derive. Export the full snapshot and compare it with the previous one. Moving an equivalent mapping to infrastructure should produce an empty schema diff. [Schema and policy comparison](../../crates/sql-orm/tests/external_policies.rs)
3. Run a representative query with the same data, parameters and ordering. Infrastructure generates selector traits. Because `Department::id` is also a public domain method, the query uses `<Department as DepartmentFields>::id` to select the column. [SQL, parameter and row parity](../../crates/sql-orm/tests/external_configuration.rs)
4. Declare the foreign key on the dependent map and configure the directions the domain can load. Here `Department.employees` supports `include(Department::Employees)`. An employee can query by department key. Loading the department into an employee would also require a field mapped in that direction. [Foreign-key query tests](../../crates/sql-orm/tests/foreign_key_queries.rs)
5. Enable `writable` on maps the context will save. The application creates a department and employees with `add_tracked()`, releases the initial handle with `drop(department)`, reads the graph with `first_tracked()` and persists an employee edit with `save_changes()`. This path uses `Clone` models and a single generated key. [Tracking and write limits](../../docs/mapeo-externo-de-entidades.md#track-and-write-external-graphs)
