use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct Customer {
    id: i64,
}

#[derive(Clone, Entity)]
struct Order {
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id))]
    owner_id: String,
    #[orm(belongs_to(foreign_key = owner_id))]
    owner: Option<Customer>,
}

#[derive(Clone, Entity)]
struct Invoice {
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id))]
    owner_id: i64,
    #[orm(belongs_to(foreign_key = owner_id))]
    owners: Vec<Customer>,
}

fn main() {}
