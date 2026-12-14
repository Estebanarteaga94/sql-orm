use chrono::NaiveDateTime;
use sql_orm::prelude::*;
use uuid::Uuid;

#[derive(Entity, Debug, Clone)]
#[orm(table = "derived_customers")]
struct DerivedCustomer {
    #[orm(primary_key, generated_on_insert = Sql::new_sequential_id)]
    id: Uuid,
    #[orm(generated_on_insert = Sql::utc_now)]
    created_at: NaiveDateTime,
    #[orm(has_many(foreign_key = customer_id))]
    notes: Vec<CustomerNote>,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "customer_notes")]
struct CustomerNote {
    id: Uuid,
    #[orm(foreign_key(entity = DerivedCustomer, column = id))]
    customer_id: Uuid,
}

#[derive(Insertable)]
#[orm(entity = DerivedCustomer)]
struct NewDerivedCustomer {}

#[derive(Debug, Clone)]
struct Customer {
    id: Uuid,
    created_at: NaiveDateTime,
    active: bool,
    note: Option<String>,
    notes: Vec<CustomerNote>,
}

fn restore(
    id: Uuid,
    created_at: NaiveDateTime,
    active: bool,
    note: Option<String>,
) -> Result<Customer, OrmError> {
    Ok(Customer {
        id,
        created_at,
        active,
        note,
        notes: vec![],
    })
}

struct NoteMap;

#[entity_mapping(CustomerNote, writable)]
impl EntityConfiguration<CustomerNote> for NoteMap {
    fn configure(b: &mut EntityBuilder<CustomerNote>) {
        b.to_table("customer_notes");
        b.has_key::<Uuid>(CustomerNote::id);
        b.property::<Uuid>(CustomerNote::customer_id);
        b.belongs_to::<CustomerMap>()
            .foreign_key(CustomerNote::customer_id)
            .inverse_many(Customer::Notes);
    }
}

struct CustomerMap;

#[entity_mapping(Customer, writable, factory = restore)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("derived_customers");
        b.has_key::<Uuid>(Customer::id)
            .generated_on_insert(Sql::new_sequential_id);
        b.property::<NaiveDateTime>(Customer::created_at)
            .generated_on_insert(Sql::utc_now);
        b.property::<bool>(Customer::active).has_default(true);
        b.property::<Option<String>>(Customer::note);
    }
}

#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct NewCustomer {}

#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct CustomerFlags {
    active: bool,
    note: Option<String>,
}

#[derive(Insertable)]
#[orm(mapping = NoteMap)]
struct NewNote {
    id: Uuid,
    customer_id: Uuid,
}

#[test]
fn compiled_inserts_preserve_omission_false_null_and_assigned_keys() {
    use sql_orm::core::{MappingSource, SqlValue};
    use sql_orm::query::InsertQuery;
    use sql_orm::sqlserver::SqlServerCompiler;
    let omitted = InsertQuery::for_entity::<MappingSource<CustomerMap>, _>(&NewCustomer {});
    let sql = SqlServerCompiler::compile_insert(&omitted).unwrap();
    assert!(sql.sql.ends_with("OUTPUT INSERTED.* DEFAULT VALUES"));
    assert!(sql.params.is_empty());

    let explicit = InsertQuery::for_entity::<MappingSource<CustomerMap>, _>(&CustomerFlags {
        active: false,
        note: None,
    });
    let sql = SqlServerCompiler::compile_insert(&explicit).unwrap();
    assert!(sql.sql.contains("([active], [note]) OUTPUT INSERTED.*"));
    assert_eq!(
        sql.params,
        vec![
            SqlValue::Bool(false),
            SqlValue::TypedNull(sql_orm::core::SqlServerType::NVarChar)
        ]
    );

    let assigned = InsertQuery::for_entity::<MappingSource<NoteMap>, _>(&NewNote {
        id: Uuid::nil(),
        customer_id: Uuid::from_u128(1),
    });
    let sql = SqlServerCompiler::compile_insert(&assigned).unwrap();
    assert!(sql.sql.contains("([id], [customer_id]) OUTPUT INSERTED.*"));
    assert_eq!(sql.params[0], SqlValue::Uuid(Uuid::nil()));
}

#[derive(DbContext)]
struct CustomerDb {
    customers: MappedDbSet<CustomerMap>,
    notes: MappedDbSet<NoteMap>,
}

#[derive(DbContext)]
struct DerivedDb {
    derived: DbSet<DerivedCustomer>,
    derived_notes: DbSet<CustomerNote>,
}

#[test]
fn both_mapping_styles_expose_the_same_generated_columns() {
    for meta in [
        <DerivedCustomer as sql_orm::core::Entity>::metadata(),
        CustomerMap::metadata(),
    ] {
        for (name, sql) in [
            ("id", "NEWSEQUENTIALID()"),
            ("created_at", "SYSUTCDATETIME()"),
        ] {
            let column = meta.column(name).unwrap();
            assert_eq!(column.default_sql, Some(sql));
            assert!(!column.insertable);
        }
    }
    assert!(CustomerMap::metadata().column("active").unwrap().insertable);
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn generated_uuid_and_time_are_returned_on_insert() -> Result<(), OrmError> {
    let db = CustomerDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    db.raw_exec("CREATE TABLE dbo.derived_customers (id uniqueidentifier PRIMARY KEY DEFAULT NEWSEQUENTIALID(), created_at datetime2 NOT NULL DEFAULT SYSUTCDATETIME(), active bit NOT NULL DEFAULT 1, note nvarchar(255) NULL DEFAULT N'default note'); CREATE TABLE dbo.customer_notes(id uniqueidentifier PRIMARY KEY, customer_id uniqueidentifier NOT NULL REFERENCES dbo.derived_customers(id))").execute().await?;
    let derived_db =
        DerivedDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let result = exercise(&db, &derived_db).await;
    db.raw_exec("DROP TABLE dbo.customer_notes, dbo.derived_customers")
        .execute()
        .await?;
    result
}

async fn exercise(db: &CustomerDb, derived_db: &DerivedDb) -> Result<(), OrmError> {
    let first = db.customers.insert_input(NewCustomer {}).await?;
    assert!(!first.id.is_nil());
    assert!(first.active);
    assert_eq!(first.note.as_deref(), Some("default note"));
    let second = db
        .customers
        .insert(&Customer {
            id: first.id,
            created_at: NaiveDateTime::MIN,
            active: false,
            note: None,
            notes: vec![],
        })
        .await?;
    assert_ne!(second.id, first.id);
    assert!(second.created_at >= first.created_at);
    assert!(!second.active);
    assert_eq!(second.note, None);
    assert!(
        !derived_db
            .derived
            .insert(NewDerivedCustomer {})
            .await?
            .id
            .is_nil()
    );
    let new_note = CustomerNote {
        id: Uuid::nil(),
        customer_id: Uuid::nil(),
    };
    let parent = db.customers.add_tracked(Customer {
        id: Uuid::nil(),
        created_at: NaiveDateTime::MIN,
        active: true,
        note: None,
        notes: vec![new_note.clone()],
    });
    let rollback = db
        .transaction(|tx| async move {
            assert_eq!(tx.save_changes().await?, 2);
            Err::<(), _>(OrmError::transaction("retry customer"))
        })
        .await;
    assert_eq!(rollback.unwrap_err().message(), "retry customer");
    assert_eq!(parent.id, Uuid::nil());
    assert_eq!(db.notes.query().count().await?, 0);
    assert_eq!(db.save_changes().await?, 2);
    let saved_note = db.notes.query().first().await?.unwrap();
    assert_eq!(saved_note.id, Uuid::nil());
    assert!(!parent.id.is_nil());
    assert_eq!(saved_note.customer_id, parent.id);
    assert_eq!(parent.notes[0].customer_id, parent.id);

    let child_id = Uuid::from_u128(123);
    let derived = derived_db.derived.add_tracked(DerivedCustomer {
        id: Uuid::nil(),
        created_at: NaiveDateTime::MIN,
        notes: vec![CustomerNote {
            id: child_id,
            ..new_note
        }],
    });
    assert_eq!(derived_db.save_changes().await?, 2);
    assert!(!derived.id.is_nil());
    assert_eq!(
        derived_db
            .derived_notes
            .find(child_id)
            .await?
            .unwrap()
            .customer_id,
        derived.id
    );
    Ok(())
}
