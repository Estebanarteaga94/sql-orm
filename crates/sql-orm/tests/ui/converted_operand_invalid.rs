use sql_orm::prelude::*;
use sql_orm_test_domain::{Customer, Email};

struct CustomerMap;
#[entity_mapping(Customer)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.has_key(Customer::id);
        b.property::<Email>(Customer::email)
            .has_conversion(Email::value, Email::new);
        b.property(Customer::active);
    }
}

fn main() {
    let _ = Customer::email.eq(false);
}
