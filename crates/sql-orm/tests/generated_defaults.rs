use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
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
        b.has_key(CustomerNote::id);
        b.property(CustomerNote::customer_id);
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
        b.has_key(Customer::id)
            .generated_on_insert(Sql::new_sequential_id);
        b.property(Customer::created_at)
            .generated_on_insert(Sql::utc_now);
        b.property(Customer::active).has_default(true);
        b.property(Customer::note);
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
    let explicit = db
        .customers
        .insert_input(CustomerFlags {
            active: false,
            note: None,
        })
        .await?;
    assert_ne!(explicit.id, first.id);
    assert!(!explicit.active);
    assert_eq!(explicit.note, None);
    assert!(explicit.created_at > NaiveDateTime::MIN);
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

#[derive(Entity, Debug, Clone)]
struct DefaultCatalog {
    #[orm(primary_key, has_default = Sql::new_id)]
    id: Uuid,
    #[orm(has_default = Sql::utc_date)]
    day: Option<NaiveDate>,
    #[orm(generated_on_insert = Sql::utc_time)]
    clock: Option<NaiveTime>,
    #[orm(has_default = Sql::now_with_offset)]
    timestamp: DateTime<FixedOffset>,
}

struct DefaultCatalogMap;

#[entity_mapping(DefaultCatalog)]
impl EntityConfiguration<DefaultCatalog> for DefaultCatalogMap {
    fn configure(b: &mut EntityBuilder<DefaultCatalog>) {
        b.to_table("default_catalog");
        b.has_key(DefaultCatalog::id).has_default(Sql::new_id);
        b.property(DefaultCatalog::day).has_default(Sql::utc_date);
        b.property(DefaultCatalog::clock)
            .generated_on_insert(Sql::utc_time);
        b.property(DefaultCatalog::timestamp)
            .has_default(Sql::now_with_offset);
    }
}

#[test]
fn named_defaults_check_storage_type_and_preserve_insert_behavior() {
    for metadata in [
        <DefaultCatalog as sql_orm::core::Entity>::metadata(),
        DefaultCatalogMap::metadata(),
    ] {
        for (name, sql, nullable, insertable) in [
            ("id", "NEWID()", false, true),
            ("day", "CONVERT(date, SYSUTCDATETIME())", true, true),
            ("clock", "CONVERT(time, SYSUTCDATETIME())", true, false),
            ("timestamp", "SYSDATETIMEOFFSET()", false, true),
        ] {
            let column = metadata.column(name).unwrap();
            assert_eq!(column.default_sql, Some(sql));
            assert_eq!(column.nullable, nullable);
            assert_eq!(column.insertable, insertable);
        }
    }
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn sql_server_applies_temporal_defaults_only_to_omitted_inputs() -> Result<(), OrmError> {
    let db = CustomerDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let meta = DefaultCatalogMap::metadata();
    let expression = |name| meta.column(name).unwrap().default_sql.unwrap();
    let batch = format!(
        "DECLARE @events TABLE (
             id uniqueidentifier DEFAULT {id},
             day date NULL DEFAULT {day},
             clock time DEFAULT {clock},
             stamp datetimeoffset DEFAULT {stamp}
         );
         INSERT INTO @events DEFAULT VALUES;
         IF NOT EXISTS (SELECT 1 FROM @events WHERE id IS NOT NULL AND day IS NOT NULL
                        AND clock IS NOT NULL AND stamp IS NOT NULL)
             THROW 51000, 'Expected all four database defaults', 1;
         INSERT INTO @events (day) VALUES (NULL);
         IF NOT EXISTS (SELECT 1 FROM @events WHERE day IS NULL)
             THROW 51001, 'Expected explicit NULL', 1;",
        id = expression("id"),
        day = expression("day"),
        clock = expression("clock"),
        stamp = expression("timestamp"),
    );
    db.raw_exec(&batch).execute().await?;
    Ok(())
}

#[derive(Entity, Clone)]
struct LiteralDefaults {
    id: i64,
    #[orm(has_default = -123)]
    adjustment: Option<i64>,
    #[orm(has_default = false)]
    active: bool,
    #[orm(has_default = -0.125)]
    ratio: f64,
    #[orm(length = 4, has_default = "O'😀")]
    label: String,
    #[orm(length = 2, has_default = b"\0\xff")]
    bytes: Option<Vec<u8>>,
    #[orm(has_default = Sql::decimal("-001.2500"))]
    amount: Option<rust_decimal::Decimal>,
}

struct LiteralMap;

#[entity_mapping(LiteralDefaults)]
impl EntityConfiguration<LiteralDefaults> for LiteralMap {
    fn configure(b: &mut EntityBuilder<LiteralDefaults>) {
        b.to_table("literal_defaults");
        b.has_key(LiteralDefaults::id);
        b.property(LiteralDefaults::adjustment).has_default(-123);
        b.property(LiteralDefaults::active).has_default(false);
        b.property(LiteralDefaults::ratio).has_default(-0.125);
        b.property(LiteralDefaults::label)
            .has_default("O'😀")
            .has_max_length(4);
        b.property(LiteralDefaults::bytes)
            .has_max_length(2)
            .has_default(b"\0\xff");
        b.property(LiteralDefaults::amount)
            .has_default(Sql::decimal("-001.2500"));
    }
}

#[derive(Entity, Clone)]
struct NumericLimits {
    id: i64,
    #[orm(unsafe_sql_type = "dbo.AccountCode", unsafe_default_sql = "N'initial'")]
    code: String,
    #[orm(sql_type = "tinyint", has_default = 255)]
    tiny: i32,
    #[orm(sql_type = "smallint", has_default = -32768)]
    small: i32,
    #[orm(precision = 4, scale = 4, has_default = Sql::decimal("0.9999"))]
    fractional: rust_decimal::Decimal,
    #[orm(sql_type = "money", has_default = Sql::decimal("-922337203685477.5808"))]
    money: rust_decimal::Decimal,
}

#[test]
fn literal_defaults_respect_the_storage_facets_in_both_mappings() {
    for meta in [
        <LiteralDefaults as sql_orm::core::Entity>::metadata(),
        LiteralMap::metadata(),
    ] {
        for (column, sql) in [
            ("adjustment", "-123"),
            ("active", "0"),
            ("ratio", "-0.125E0"),
            ("label", "N'O''😀'"),
            ("bytes", "0x00FF"),
            ("amount", "-1.25"),
        ] {
            assert_eq!(meta.column(column).unwrap().default_sql, Some(sql));
        }
    }
    let meta = NumericLimits::metadata();
    let custom = meta.column("code").unwrap();
    assert_eq!(custom.sql_type, SqlServerType::Custom("dbo.AccountCode"));
    assert_eq!(custom.default_sql, Some("N'initial'"));
    for (name, sql) in [
        ("tiny", "255"),
        ("small", "-32768"),
        ("fractional", "0.9999"),
        ("money", "-922337203685477.5808"),
    ] {
        assert_eq!(meta.column(name).unwrap().default_sql, Some(sql));
    }
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn sql_server_uses_checked_literal_defaults() -> Result<(), OrmError> {
    let db = CustomerDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let meta = LiteralMap::metadata();
    let sql = |name| meta.column(name).unwrap().default_sql.unwrap();
    let money = NumericLimits::metadata()
        .column("money")
        .unwrap()
        .default_sql
        .unwrap();
    let batch = format!(
        "DECLARE @v TABLE (
             label nvarchar(4) DEFAULT {label}, bytes varbinary(2) DEFAULT {bytes},
             amount decimal(18,2) DEFAULT {amount}, adjustment bigint DEFAULT {adjustment},
             active bit DEFAULT {active}, ratio float DEFAULT {ratio}, minimum money DEFAULT {money}
         );
         INSERT INTO @v DEFAULT VALUES;
         IF NOT EXISTS (SELECT 1 FROM @v WHERE label = N'O''😀' AND bytes = 0x00FF
                        AND amount = -1.25 AND adjustment = -123 AND active = 0
                        AND ratio = -0.125 AND minimum = -922337203685477.5808)
             THROW 51002, 'Literal defaults produced unexpected values', 1;",
        label = sql("label"),
        bytes = sql("bytes"),
        amount = sql("amount"),
        adjustment = sql("adjustment"),
        active = sql("active"),
        ratio = sql("ratio")
    );
    db.raw_exec(&batch).execute().await?;
    Ok(())
}
