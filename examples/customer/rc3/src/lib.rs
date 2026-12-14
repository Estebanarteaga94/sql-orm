use customer_domain::{Customer, Email};
use sql_orm::prelude::*;
use uuid::Uuid;

pub struct CustomerMap;

fn email_text(customer: &Customer) -> String {
    customer.email.value().to_owned()
}

fn restore(
    id: Uuid,
    name: String,
    email: String,
    phone: Option<String>,
    is_active: bool,
) -> Result<Customer, OrmError> {
    let email = Email::new(email).map_err(|e| OrmError::mapping(e.to_string()))?;
    Ok(Customer {
        id,
        name,
        email,
        phone,
        is_active,
    })
}

#[entity_mapping(Customer, writable, factory = restore)]
impl EntityConfiguration<Customer> for CustomerMap {
    fn configure(b: &mut EntityBuilder<Customer>) {
        b.to_table("customers");
        b.has_key::<Uuid>(Customer::id);
        b.property::<String>(Customer::name).has_max_length(100);
        b.property::<String>(Customer::email)
            .getter(email_text)
            .has_max_length(100);
        b.property::<Option<String>>(Customer::phone)
            .has_max_length(20);
        b.property::<bool>(Customer::is_active).has_default(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(DbContext)]
    struct PublishedDb {
        customers: MappedDbSet<CustomerMap>,
    }

    #[tokio::test]
    #[ignore = "requires the migrated Customer example database"]
    async fn published_getter_and_factory_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let db = PublishedDb::connect(&std::env::var("DATABASE_URL")?).await?;
        let id = Uuid::new_v4();
        let email = Email::new(format!("published-{id}@example.org"))?;
        let mut customer = Customer::new(id, "Published".into(), email, None);
        customer.is_active = false;
        assert_eq!(db.customers.insert(&customer).await?, customer);
        let loaded = db
            .customers
            .query()
            .filter(Customer::email.eq(email_text(&customer)))
            .first()
            .await?;
        assert_eq!(loaded.as_ref(), Some(&customer));
        Ok(())
    }

    #[test]
    fn restore_preserves_stored_state_and_validates_email() {
        let row = |email: &str| restore(Uuid::nil(), "Ana".into(), email.into(), None, false);
        assert!(!row("ana@example.org").unwrap().is_active);
        assert!(row("invalid").is_err());
    }
}
