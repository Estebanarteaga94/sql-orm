# Persist a Customer with an Email value object

The runnable Customer example has a domain crate, a development mapping and a separate mapping compiled against the published `sql-orm = "=0.2.0-rc.3"`. Both mappings return the same Rust `Customer`. The development mapping supports value-object predicates, partial writes and typed defaults. [Consumer workspace](../examples/customer/Cargo.toml) · [Version guide](version-compatibility.md)

## Create the model

`Customer::new` creates an active customer. `Email::new` validates text before accepting it as a domain value. The domain crate depends on `uuid` and can be built independently of the ORM. [Domain model and constructors](../examples/customer/domain/src/lib.rs)

```rust
let id = Uuid::new_v4();
let email = Email::new(format!("ana-{id}@example.org"))?;
let customer = Customer::new(id, "Ana".into(), email.clone(), Some("555-0100".into()));
```

## Map the storage on the development branch

The infrastructure registers `Customer::email` with a named `EmailConverter`. Its encoder returns a `String`. Its decoder calls `Email::new` on the text read from SQL Server. `has_max_length(100)` applies to the resulting `nvarchar(100)` column. The same converter binds a domain `Email` passed to a query or an insert input. [Complete external configuration](../examples/customer/src/lib.rs) · [Converted predicates](query-builder.md#filter-by-a-converted-domain-value)

```rust
b.has_key(Customer::id).has_default(Sql::new_sequential_id);
b.property(Customer::email)
    .has_converter(EmailConverter)
    .has_max_length(100);
b.property(Customer::is_active).has_default(true);
```

The key has an overridable SQL Server default. Calling `db.customers.insert(&customer).await?` sends the UUID chosen by the application. Calling `insert_input` with the example's `NewCustomer` omits both the key and the active flag. SQL Server supplies the sequential UUID and `true`, and the returned customer contains both. Its nullable phone is explicitly set to `NULL`. If every model insert should delegate its key to SQL Server, configure `.generated_on_insert(Sql::new_sequential_id)`. [Insert behavior and generated values](api.md#database-generated-values-on-insert)

For a table that always generates both the key and a UTC creation time, compare the [INSERT statements and returned Customer](api.md#database-generated-values-on-insert), then follow the [parent UUID into a child FK](relaciones-y-escritura-de-grafos.md#server-generated-uuids) and [retry a rolled-back tracked save](tracking-unit-of-work.md#retry-a-tracked-insert-with-a-generated-key).

## Edit and reload

`update_input(id, RenameCustomer { name: Some("Ana Cruz".into()) })` changes only the name. The example checks the returned email and phone, deactivates that customer with a full-model update, then reloads it by email. The predicate binds the stored string as a parameter. The materializer reconstructs the validated `Email` and preserves the stored `is_active = false`. Calling the new-customer constructor during a read would reset that flag to true. [Executable workflow](../examples/customer/src/main.rs) · [Partial updates](api.md#insert-and-partially-update-an-externally-mapped-model)

If a legacy writer stored an invalid address, reading the row returns a mapping error that names the column and retains `InvalidEmail` as its source. The integration test inserts such a row inside a transaction, observes the read error and verifies the rollback. [SQL Server regression](../examples/customer/tests/materialization.rs)

## Map the same domain on published rc.3

Register the storage types explicitly. For email, use `b.property::<String>(Customer::email).getter(email_text).has_max_length(100)`. The getter reads the domain email and returns its owned string. The mapping's `factory = restore` receives the scalar values in registration order, calls `Email::new(email)` and initializes the model with the stored active flag. A whole-model factory can also validate invariants involving several fields. The rc.3 example inserts an inactive customer with an application-assigned UUID and reloads it by the encoded email on the same migrated table. [Compiled rc.3 mapping, factory and test](../examples/customer/rc3/src/lib.rs) · [Published dependency](../examples/customer/rc3/Cargo.toml)

## Run against SQL Server

From the repository root, set `DATABASE_URL` to an empty disposable SQL Server database and run the following command. It builds the domain and both mappings, runs the context exporter through the development CLI, generates and applies the migration, runs both insert paths, and verifies the invalid-row behavior. Migration artifacts for this smoke test are created in a temporary directory.

```sh
bash .github/scripts/test-customer-workflow.sh
```

To keep the generated migration for inspection, run these commands from the repository root in a fresh checkout with the same database setting.

```sh
cd examples/customer
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- migration add CreateCustomers --snapshot-bin model_snapshot
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- database update --execute
cargo run --locked --bin customer-storage
```

The exporter prints the schema derived from `CustomerDb`. The CLI writes `model_snapshot.json`, `up.sql` and `down.sql`. In the generated table, `id` is a `uniqueidentifier` with `DEFAULT NEWSEQUENTIALID()` and `is_active` is a `bit` with `DEFAULT 1`. [Snapshot exporter](../examples/customer/src/bin/model_snapshot.rs) · [Incremental migrations](migrations.md#change-a-default-constraint-from-the-context)

An email fits one SQL column. For a value such as Money that occupies two, see the [multi-column design decision and current workaround](multi-column-value-objects.md).
