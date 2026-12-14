use sql_orm::WritableMapping;
use sql_orm::prelude::*;
use sql_orm_test_domain::{Contact, Customer, Email, InvalidEmail};

struct CustomerMap;

#[entity_mapping(Customer, writable)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("sql_orm_converted_customers");
        b.has_key(Customer::id);
        b.property(Customer::email)
            .has_converter(EmailConverter)
            .column_name("email_address")
            .has_max_length(100);
        b.property(Customer::active);
    }
}

struct EmailConverter;
impl ValueConverter for EmailConverter {
    type Model = Email;
    type Storage = String;
    type Error = InvalidEmail;

    fn encode(value: &Email) -> String {
        value.value()
    }
    fn decode(value: String) -> Result<Email, InvalidEmail> {
        Email::new(value)
    }
}

struct ContactMap;

fn restore(id: i64, email: Option<Email>) -> Result<Contact, OrmError> {
    Ok(Contact::restore(id, email))
}

#[entity_mapping(Contact, writable, factory = restore)]
impl EntityConfiguration<Contact> for ContactMap {
    fn configure(b: &mut EntityBuilder<Contact>) {
        b.has_key(Contact::id);
        b.property(Contact::email)
            .has_max_length(180)
            .has_default("contact@example.org")
            .has_converter(EmailConverter)
            .getter(Contact::email);
    }
}

#[derive(Changeset)]
#[orm(mapping = ContactMap)]
struct ContactEdit {
    email: Option<Option<Email>>,
}

#[test]
fn nullable_payload_uses_the_named_converter() {
    let email = Email::new("contact@example.org".into()).unwrap();
    for (value, expected) in [
        (Some(email.clone()), SqlValue::String(email.value())),
        (None, SqlValue::TypedNull(SqlServerType::NVarChar)),
    ] {
        assert_eq!(
            ContactEdit { email: Some(value) }.changes(),
            vec![ColumnValue::new("email", expected)]
        );
    }
    assert!(ContactEdit { email: None }.changes().is_empty());
}

struct Data(SqlValue);

impl Row for Data {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        Ok(Some(if column == "active" {
            SqlValue::Bool(false)
        } else if column == "id" {
            SqlValue::I64(7)
        } else {
            self.0.clone()
        }))
    }
}

#[test]
fn domain_fields_use_their_storage_type_and_column_options() {
    let email = Email::new("a@example.org".into()).unwrap();
    let text = SqlValue::String(email.value());
    let row = Data(text.clone());
    let customer = CustomerMap::from_row(&row).unwrap();
    assert_eq!(customer.email, email);
    assert_eq!(
        CustomerMap::column_value(&customer, "email_address").unwrap(),
        text
    );
    let contact = ContactMap::from_row(&row).unwrap();
    assert_eq!(contact.email(), Some(email));
    assert_eq!(ContactMap::column_value(&contact, "email").unwrap(), text);
    assert_eq!(
        ContactMap::metadata().column("email").unwrap().default_sql,
        Some("N'contact@example.org'")
    );
    for (meta, column, length, nullable) in [
        (CustomerMap::metadata(), "email_address", 100, false),
        (ContactMap::metadata(), "email", 180, true),
    ] {
        let col = meta.column(column).unwrap();
        assert_eq!(col.sql_type, SqlServerType::NVarChar);
        assert_eq!(col.nullable, nullable);
        assert_eq!(col.max_length, Some(length));
    }
}

#[test]
fn null_and_domain_errors_survive_materialization() {
    let contact = ContactMap::from_row(&Data(SqlValue::Null)).unwrap();
    assert!(contact.email().is_none());
    assert_eq!(
        ContactMap::column_value(&contact, "email").unwrap(),
        SqlValue::TypedNull(SqlServerType::NVarChar)
    );
    let error = CustomerMap::from_row(&Data(SqlValue::String("invalid".into()))).unwrap_err();
    assert!(error.message().contains("email_address"));
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<InvalidEmail>()
    );
}

#[derive(DbContext)]
struct CustomerDb {
    customers: MappedDbSet<CustomerMap>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn converted_customer_roundtrips_on_sql_server() -> Result<(), OrmError> {
    let db = CustomerDb::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    db.raw_exec("CREATE TABLE dbo.sql_orm_converted_customers(id bigint PRIMARY KEY, email_address nvarchar(100) NOT NULL, active bit NOT NULL)").execute().await?;
    let result = exercise(&db).await;
    db.raw_exec("DROP TABLE dbo.sql_orm_converted_customers")
        .execute()
        .await?;
    result
}

#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
struct ImportedCustomer {
    id: i64,
    email: String,
    active: bool,
}

async fn reject_invalid_row(db: &CustomerDb) -> Result<(), OrmError> {
    let invalid = ImportedCustomer {
        id: 2,
        email: "invalid".into(),
        active: true,
    };
    let error = db.customers.insert_input(invalid).await.unwrap_err();
    assert!(error.message().contains("email_address"));
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<InvalidEmail>()
    );
    assert_eq!(
        db.customers
            .query()
            .filter(Customer::id.eq(2_i64))
            .count()
            .await?,
        0
    );
    Ok(())
}

async fn exercise(db: &CustomerDb) -> Result<(), OrmError> {
    let model = Customer {
        id: 1,
        email: Email::new("ana@example.org".into()).unwrap(),
        active: false,
    };
    let mut customer = db.customers.insert(&model).await?;
    assert_eq!(customer, model);
    let query = db
        .customers
        .query()
        .filter(Customer::email.eq(&model.email));
    let plan = query.inspect(QueryTerminal::All)?;
    assert!(plan.root.sql.contains("[email_address] = @P1"));
    assert_eq!(
        plan.root.parameter_types,
        vec![Some(SqlServerType::NVarChar)]
    );
    assert_eq!(query.first().await?, Some(model));

    customer.email = Email::new("updated@example.org".into()).unwrap();
    assert_eq!(
        db.customers.update(&customer).await?,
        Some(customer.clone())
    );
    let mut tracked = db
        .customers
        .query()
        .filter(Customer::email.eq(&customer.email))
        .first_tracked()
        .await?
        .unwrap();
    assert!(!tracked.active);
    tracked.email = Email::new("tracked@example.org".into()).unwrap();
    assert_eq!(db.save_changes().await?, 1);
    customer.email = tracked.email.clone();
    assert_eq!(
        db.customers
            .query()
            .filter(Customer::email.eq(&customer.email))
            .first()
            .await?,
        Some(customer)
    );

    reject_invalid_row(db).await?;
    db.transaction(|tx| async move {
        reject_invalid_row(&tx).await?;
        let valid = Customer {
            id: 3,
            email: Email::new("valid@example.org".into()).unwrap(),
            active: true,
        };
        tx.customers.insert(&valid).await?;
        Ok(())
    })
    .await?;
    assert_eq!(db.customers.query().count().await?, 2);
    Ok(())
}

#[test]
fn predicates_bind_the_same_value_as_the_mapping() {
    let email = Email::new("a@example.org".into()).unwrap();
    let field = Customer::email;
    assert_eq!(field.eq(&email), field.storage().eq(email.value()));
    assert_eq!(field.ne(email.clone()), field.storage().ne("a@example.org"));
    assert_eq!(field.eq("stored"), field.storage().eq("stored"));
    assert_eq!(
        <Contact as ContactFields>::email
            .aliased("c")
            .is_in([email]),
        <Contact as ContactFields>::email
            .storage()
            .aliased("c")
            .is_in(["a@example.org"])
    );
    assert_eq!(
        <Contact as ContactFields>::email.is_null(),
        <Contact as ContactFields>::email.storage().is_null()
    );
}

mod function_pairs {
    use super::{Customer, Email, InvalidEmail};
    use sql_orm::prelude::*;

    struct SearchMap;
    fn lowercase(value: &Email) -> String {
        value.value().to_lowercase()
    }

    #[entity_mapping(Customer)]
    impl EntityConfiguration<Customer> for SearchMap {
        fn configure(b: &mut EntityBuilder<Customer>) {
            b.has_key(Customer::id);
            b.property::<Email>(Customer::email)
                .has_conversion(lowercase, Email::new);
            b.property(Customer::active);
        }
    }

    struct Label {
        name: Option<String>,
    }
    struct LabelMap;

    fn trim(value: &String) -> String {
        value.trim().to_owned()
    }
    fn restore(text: String) -> Result<String, InvalidEmail> {
        Ok(text)
    }

    #[entity_mapping(Label)]
    impl EntityConfiguration<Label> for LabelMap {
        fn configure(b: &mut EntityBuilder<Label>) {
            b.property::<Option<String>>(Label::name)
                .has_conversion(trim, restore);
        }
    }

    #[test]
    fn each_field_uses_its_own_encoder() {
        let email = Email::new("A@example.org".into()).unwrap();
        let field = Customer::email;
        assert_eq!(field.eq(email.clone()), field.storage().eq("a@example.org"));
        let other = <Customer as super::CustomerFields>::email;
        assert_eq!(other.eq(email), other.storage().eq("A@example.org"));
    }

    #[test]
    fn overlapping_scalar_and_domain_operands_are_unambiguous() {
        let label = Label::name;
        let expected = label.storage().eq("ok");
        assert_eq!(label.eq(" ok "), expected);
        assert_eq!(label.eq(" ok ".to_owned()), expected);
        assert_eq!(label.eq(Some(" ok ".to_owned())), expected);
        assert_eq!(label.eq(None::<String>), label.storage().eq(None::<String>));
    }
}
