use customer_domain::{Customer, Email};
use customer_storage::{CustomerDb, CustomerFields, NewCustomer, RenameCustomer};
use sql_orm::prelude::*;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = CustomerDb::connect(&std::env::var("DATABASE_URL")?).await?;

    let id = Uuid::new_v4();
    let email = Email::new(format!("ana-{id}@example.org"))?;
    let customer = Customer::new(id, "Ana".into(), email.clone(), Some("555-0100".into()));
    assert_eq!(db.customers.insert(&customer).await?, customer);

    let generated = db
        .customers
        .insert_input(NewCustomer {
            name: "Alex".into(),
            email: Email::new(format!("alex-{id}@example.org"))?,
            phone: None,
        })
        .await?;
    assert!(!generated.id.is_nil() && generated.id != id && generated.is_active);

    let renamed = db
        .customers
        .update_input(
            id,
            RenameCustomer {
                name: Some("Ana Cruz".into()),
            },
        )
        .await?
        .ok_or("customer missing during rename")?;
    assert_eq!(renamed.name, "Ana Cruz");
    assert_eq!(renamed.email, email);
    assert_eq!(renamed.phone, customer.phone);

    let mut inactive = renamed;
    inactive.is_active = false;
    assert_eq!(
        db.customers.update(&inactive).await?,
        Some(inactive.clone())
    );
    let reloaded = db
        .customers
        .query()
        .filter(Customer::email.eq(&email))
        .first()
        .await?
        .ok_or("customer missing during reload")?;
    assert_eq!(reloaded, inactive);

    println!(
        "Reloaded {} ({}) with is_active={}",
        reloaded.name, reloaded.id, reloaded.is_active
    );
    println!("SQL Server assigned {} to {}", generated.id, generated.name);
    Ok(())
}
