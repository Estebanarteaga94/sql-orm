use sql_orm::prelude::*;
use sql_orm_test_domain::Email;

#[derive(Clone, Debug, PartialEq)]
struct Customer {
    id: i64,
    name: String,
    email: Email,
    phone: Option<String>,
    active: bool,
}

struct CustomerMap;
#[entity_mapping(Customer, writable)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("sql_orm_mapped_inputs");
        b.has_key(Customer::id).is_identity();
        b.property(Customer::name);
        b.property::<Email>(Customer::email)
            .has_conversion(Email::value, Email::new)
            .column_name("email_address");
        b.property(Customer::phone);
        b.property(Customer::active).has_default(true);
    }
}

#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct NewCustomer {
    name: String,
    email: Email,
    phone: Option<String>,
}

#[derive(Changeset, Default)]
#[orm(mapping = CustomerMap)]
struct UpdateCustomer {
    name: Option<String>,
    #[orm(column = "email_address")]
    email: Option<Email>,
    phone: Option<Option<String>>,
}

#[derive(Changeset)]
#[orm(mapping = CustomerMap)]
struct ChangeKey {
    id: Option<i64>,
    name: Option<String>,
}

#[derive(Changeset)]
#[orm(mapping = CustomerMap)]
struct ImportedEmail {
    email: Option<String>,
}

#[derive(Changeset)]
#[orm(mapping = CustomerMap)]
struct UnknownInput {
    missing: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Member {
    team: i64,
    id: i64,
    name: String,
}
struct MemberMap;
#[entity_mapping(Member, writable)]
impl EntityConfiguration<Member> for MemberMap {
    fn configure(b: &mut EntityBuilder<Member>) {
        b.to_table("sql_orm_input_members");
        b.has_key(Member::team);
        b.has_key(Member::id);
        b.property(Member::name);
    }
}

#[derive(Changeset)]
#[orm(mapping = MemberMap)]
struct MemberEdit {
    name: Option<String>,
}

#[derive(DbContext)]
struct CustomerDb {
    customers: MappedDbSet<CustomerMap>,
    members: MappedDbSet<MemberMap>,
}

#[test]
fn partial_inputs_bind_the_configured_columns() {
    let patch = UpdateCustomer {
        email: Some(Email::new("valid@example.org".into()).unwrap()),
        phone: Some(None),
        ..Default::default()
    };
    assert_eq!(
        patch.changes(),
        vec![
            ColumnValue::new(
                "email_address",
                SqlValue::String("valid@example.org".into())
            ),
            ColumnValue::new("phone", SqlValue::TypedNull(SqlServerType::NVarChar)),
        ]
    );
    assert!(UpdateCustomer::default().changes().is_empty());
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn mapped_inputs_preserve_omitted_fields() -> Result<(), OrmError> {
    let db = CustomerDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let result = db
        .transaction(|tx| async move {
            exercise(&tx).await?;
            Err::<(), _>(OrmError::transaction("rollback mapped input fixture"))
        })
        .await;
    assert_eq!(
        result.unwrap_err().message(),
        "rollback mapped input fixture"
    );
    Ok(())
}

async fn exercise(tx: &CustomerDb) -> Result<(), OrmError> {
    tx.raw_exec("CREATE TABLE dbo.sql_orm_mapped_inputs(id bigint IDENTITY PRIMARY KEY, name nvarchar(100) NOT NULL, email_address nvarchar(100) NOT NULL, phone nvarchar(40) NULL, active bit NOT NULL DEFAULT 1)").execute().await?;
    tx.raw_exec("CREATE TABLE dbo.sql_orm_input_members(team bigint, id bigint, name nvarchar(100), PRIMARY KEY(team,id)); INSERT dbo.sql_orm_input_members VALUES (1,1,N'first'),(2,1,N'other')").execute().await?;
    let edit = || MemberEdit {
        name: Some("changed".into()),
    };
    let key = |col, n| ColumnValue::new(col, SqlValue::I64(n));
    assert!(tx.members.update_input(1_i64, edit()).await.is_err());
    assert!(
        tx.members
            .update_input_by_key([key("id", 1)], edit())
            .await
            .is_err()
    );
    let member = tx
        .members
        .update_input_by_key([key("id", 1), key("team", 2)], edit())
        .await?
        .unwrap();
    assert_eq!(
        (member.team, member.id, member.name.as_str()),
        (2, 1, "changed")
    );
    assert_eq!(
        tx.members
            .query()
            .filter(Member::name.eq("first"))
            .count()
            .await?,
        1
    );
    let unknown = UnknownInput {
        missing: Some("bad".into()),
    };
    assert!(
        tx.customers
            .update_input(1_i64, unknown)
            .await
            .unwrap_err()
            .message()
            .contains("missing")
    );
    let email = Email::new("first@example.org".into()).unwrap();
    let mut saved = tx
        .customers
        .insert_input(NewCustomer {
            name: "First".into(),
            email: email.clone(),
            phone: Some("555".into()),
        })
        .await?;
    assert!(saved.id > 0 && saved.active);
    assert_eq!(saved.email, email);
    saved.active = false;
    assert_eq!(tx.customers.update(&saved).await?, Some(saved.clone()));

    saved.name = "Second".into();
    let rename = || UpdateCustomer {
        name: Some("Second".into()),
        ..Default::default()
    };
    assert_eq!(
        tx.customers.update_input(saved.id, rename()).await?,
        Some(saved.clone())
    );
    assert!(tx.customers.update_input(-1_i64, rename()).await?.is_none());
    assert!(
        tx.customers
            .update_input(saved.id, UpdateCustomer::default())
            .await
            .is_err()
    );
    let invalid = ImportedEmail {
        email: Some("bad".into()),
    };
    assert!(
        tx.customers
            .update_input(saved.id, invalid)
            .await
            .unwrap_err()
            .message()
            .contains("email_address")
    );
    let protected = ChangeKey {
        id: Some(100),
        name: Some("unwanted".into()),
    };
    assert!(
        tx.customers
            .update_input(saved.id, protected)
            .await
            .is_err()
    );
    assert_eq!(tx.customers.query().first().await?, Some(saved.clone()));

    saved.phone = None;
    saved.email = Email::new("second@example.org".into()).unwrap();
    let patch = UpdateCustomer {
        email: Some(saved.email.clone()),
        phone: Some(None),
        ..Default::default()
    };
    assert_eq!(
        tx.customers
            .update_input_by_key([ColumnValue::new("id", SqlValue::I64(saved.id))], patch)
            .await?,
        Some(saved.clone())
    );
    assert_eq!(tx.customers.query().first().await?, Some(saved));
    Ok(())
}
