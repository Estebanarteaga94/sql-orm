use sql_orm::prelude::*;
use sql_orm_test_domain::{Customer, Email, InvalidEmail};

fn wrong_decoder(_: i64) -> Result<Email, InvalidEmail> {
    unreachable!()
}

struct CustomerMap;
#[entity_mapping(Customer)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.has_key(Customer::id);
        b.property(Customer::email)
            .has_conversion(Email::value, wrong_decoder);
        b.property(Customer::active);
    }
}

fn main() {}
