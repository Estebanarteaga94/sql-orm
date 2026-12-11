use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct Customer {
    id: i64,
    #[orm(has_one(foreign_key = customer_id))]
    profile: Option<Profile>,
    #[orm(has_many(foreign_key = billing_id))]
    orders: std::vec::Vec<Order>,
}

#[derive(Clone, Entity)]
struct Profile {
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id))]
    customer_id: i64,
}

#[derive(Clone, Entity)]
struct Order {
    id: i64,
    #[orm(foreign_key(entity = Customer, column = id, name = "billing_fk"))]
    billing_id: i64,
    #[orm(foreign_key(entity = Customer, column = id, name = "shipping_fk"))]
    shipping_id: Option<i64>,
    #[orm(belongs_to(foreign_key = billing_id))]
    billing: std::option::Option<crate::Customer>,
    #[orm(belongs_to(Customer, foreign_key = shipping_id))]
    shipping: Navigation<Customer>,
    note: Option<String>,
    payload: Vec<u8>,
}

struct IdRow;
impl sql_orm::core::Row for IdRow {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        assert_eq!(column, "id");
        Ok(Some(SqlValue::I64(17)))
    }
}

fn main() {
    let meta = Order::metadata();
    assert_eq!(meta.columns.len(), 5);
    assert!(meta.field("note").unwrap().nullable);
    assert!(meta.field("payload").is_some());
    assert_eq!(Order::Billing.name(), Order::fields().billing.name());
    assert_eq!(
        meta.navigation("billing").unwrap().foreign_key_name,
        Some("billing_fk")
    );
    assert_eq!(
        meta.navigation("shipping").unwrap().foreign_key_name,
        Some("shipping_fk")
    );
    assert_eq!(
        Customer::metadata().navigation("profile").unwrap().kind,
        NavigationKind::HasOne
    );
    assert_eq!(
        Customer::metadata().navigation("orders").unwrap().kind,
        NavigationKind::HasMany
    );
    let _ = Customer::Orders.then(Order::Billing);
    let mut customer = Customer::from_row(&IdRow).unwrap();
    assert!(customer.profile.is_none());
    assert!(customer.orders.is_empty());
    customer
        .set_included_navigation(
            "profile",
            Some(Profile {
                id: 2,
                customer_id: 17,
            }),
        )
        .unwrap();
    assert_eq!(customer.profile.as_ref().unwrap().id, 2);
    customer
        .set_included_collection(
            "orders",
            vec![Order {
                id: 5,
                billing_id: 17,
                shipping_id: None,
                billing: None,
                shipping: Navigation::empty(),
                note: None,
                payload: vec![],
            }],
        )
        .unwrap();
    assert_eq!(customer.orders[0].id, 5);
}
