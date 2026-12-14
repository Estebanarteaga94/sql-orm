use customer_domain::{Customer, InvalidEmail};
use customer_storage::{CustomerDb, CustomerFields};
use sql_orm::prelude::*;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires the migrated Customer example database"]
async fn invalid_stored_email_reaches_the_reader() -> Result<(), Box<dyn std::error::Error>> {
    let db = CustomerDb::connect(&std::env::var("DATABASE_URL")?).await?;
    let id = Uuid::new_v4();
    let result = db
        .transaction(|tx| async move {
            tx.raw_exec(
                "INSERT INTO [dbo].[customers] ([id], [name], [email]) VALUES (@P1, @P2, @P3)",
            )
            .params((id, "Imported", "invalid"))
            .execute()
            .await?;
            tx.customers
                .query()
                .filter(Customer::id.eq(id))
                .first()
                .await
        })
        .await;
    let error = result.unwrap_err();
    assert!(error.message().contains("email"));
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<InvalidEmail>()
    );
    assert_eq!(
        db.customers
            .query()
            .filter(Customer::id.eq(id))
            .count()
            .await?,
        0
    );
    Ok(())
}
