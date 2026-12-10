use orm_quickstart::{AppDb, NewUser, UpdateUser, User};
use sql_orm::prelude::*;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = AppDb::connect(&std::env::var("DATABASE_URL")?).await?;
    let saved = db
        .users
        .insert(NewUser {
            email: "ana@example.com".to_owned(),
            name: "Ana".to_owned(),
        })
        .await?;

    assert_eq!(db.users.find(saved.id).await?.as_ref(), Some(&saved));
    let found = db
        .users
        .query()
        .filter(User::email.eq("ana@example.com".to_owned()))
        .order_by(User::id.asc())
        .first()
        .await?;
    assert_eq!(found.as_ref(), Some(&saved));
    println!("Found {} ({})", saved.name, saved.email);

    let updated = db
        .users
        .update(
            saved.id,
            UpdateUser {
                email: None,
                name: Some("Ana Perez".to_owned()),
            },
        )
        .await?
        .expect("the inserted user exists");
    assert_eq!(updated.name, "Ana Perez");
    assert_eq!(db.users.find(saved.id).await?, Some(updated));
    assert!(db.users.delete(saved.id).await?);
    assert_eq!(db.users.find(saved.id).await?, None);
    println!("Verified update and delete");
    Ok(())
}
