use customer_domain::{Customer, Email, InvalidEmail};
use sql_orm::prelude::*;

pub struct CustomerMap;
pub struct EmailConverter;

impl ValueConverter for EmailConverter {
    type Model = Email;
    type Storage = String;
    type Error = InvalidEmail;

    fn encode(email: &Email) -> String {
        email.value().to_owned()
    }

    fn decode(text: String) -> Result<Email, InvalidEmail> {
        Email::new(text)
    }
}

#[entity_mapping(Customer, writable)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("customers");
        b.has_key(Customer::id).has_default(Sql::new_sequential_id);
        b.property(Customer::name).has_max_length(100);
        b.property(Customer::email)
            .has_converter(EmailConverter)
            .has_max_length(100);
        b.property(Customer::phone).has_max_length(20);
        b.property(Customer::is_active).has_default(true);
    }
}

#[derive(Insertable)]
#[orm(mapping = CustomerMap)]
pub struct NewCustomer {
    pub name: String,
    pub email: Email,
    pub phone: Option<String>,
}

#[derive(Changeset)]
#[orm(mapping = CustomerMap)]
pub struct RenameCustomer {
    pub name: Option<String>,
}

#[derive(DbContext)]
pub struct CustomerDb {
    pub customers: MappedDbSet<CustomerMap>,
}
