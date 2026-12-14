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
            .has_conversion(Email::value, Email::new)
            .column_name("email_address")
            .has_max_length(100);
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
            .has_converter(EmailConverter)
            .getter(Contact::email);
    }
}

struct Data(SqlValue);

impl Row for Data {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        Ok(Some(if column == "id" {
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
    let result = db.transaction(|tx| async move {
        tx.raw_exec("CREATE TABLE dbo.sql_orm_converted_customers(id bigint PRIMARY KEY, email_address nvarchar(100) NOT NULL)").execute().await?;
        let model = Customer { id: 1, email: Email::new("a@example.org".into()).unwrap() };
        assert_eq!(tx.customers.insert(&model).await?, model);
        assert_eq!(tx.customers.query().first().await?, Some(model));
        tx.raw_exec("UPDATE dbo.sql_orm_converted_customers SET email_address=N'invalid'").execute().await?;
        assert!(tx.customers.query().first().await.unwrap_err().message().contains("email_address"));
        Err::<(), _>(OrmError::transaction("rollback converted customer fixture"))
    }).await;
    assert_eq!(
        result.unwrap_err().message(),
        "rollback converted customer fixture"
    );
    Ok(())
}
