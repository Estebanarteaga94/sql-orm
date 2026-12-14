use sql_orm::prelude::*;
use sql_orm_test_domain::EmployeeBadge;

struct BadgeMap;

fn restore(id: i64, label: String, version: Vec<u8>) -> Result<EmployeeBadge, OrmError> {
    EmployeeBadge::restore(id, label, version).map_err(OrmError::mapping)
}

#[entity_mapping(EmployeeBadge, writable, factory = restore)]
impl EntityConfiguration<EmployeeBadge> for BadgeMap {
    fn configure(b: &mut EntityBuilder<EmployeeBadge>) {
        b.to_table("sql_orm_map005_badges");
        b.has_key::<i64>(EmployeeBadge::id)
            .getter(EmployeeBadge::id)
            .column_name("badge_id")
            .is_identity();
        b.property::<String>(EmployeeBadge::label)
            .column_name("badge_label");
        b.property::<Vec<u8>>(EmployeeBadge::version)
            .is_rowversion();
    }
}

#[derive(Changeset)]
#[orm(mapping = BadgeMap)]
struct RenameBadge {
    label: Option<String>,
    version: Option<Vec<u8>>,
}

#[derive(DbContext)]
struct BadgeDb {
    badges: MappedDbSet<BadgeMap>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map005_crud_returns_generated_values_and_rolls_back() -> Result<(), OrmError> {
    let db = BadgeDb::connect(
        &std::env::var("SQL_ORM_TEST_CONNECTION_STRING").expect("SQL Server connection required"),
    )
    .await?;
    db.raw_exec("CREATE TABLE dbo.sql_orm_map005_badges (badge_id bigint IDENTITY PRIMARY KEY, badge_label nvarchar(255) NOT NULL, version rowversion)").execute().await?;
    let result = exercise(&db).await;
    db.raw_exec("DROP TABLE dbo.sql_orm_map005_badges")
        .execute()
        .await?;
    result
}

async fn exercise(db: &BadgeDb) -> Result<(), OrmError> {
    let mut input = EmployeeBadge::draft(String::new());
    assert_eq!(
        db.badges.insert(&input).await.unwrap_err().message(),
        "empty badge label"
    );
    assert_eq!(db.badges.query().count().await?, 0);
    input.label = "original".into();
    let created = db.badges.insert(&input).await?;
    assert!(created.id() > 0);
    assert_eq!(created.version.len(), 8);
    let patch = |version| RenameBadge {
        label: Some("partial".into()),
        version,
    };
    assert!(
        db.badges
            .update_input(created.id(), patch(None))
            .await
            .is_err()
    );
    let updated = db
        .badges
        .update_input(created.id(), patch(Some(created.version.clone())))
        .await?
        .unwrap();
    assert_eq!(updated.label, "partial");
    assert_ne!(updated.version, created.version);
    assert_eq!(
        db.badges
            .update_input(created.id(), patch(Some(created.version.clone())))
            .await
            .unwrap_err(),
        OrmError::ConcurrencyConflict
    );
    let mut edited = updated;
    edited.label = "updated".into();
    let saved = db.badges.update(&edited).await?.unwrap();
    assert_eq!(saved.id(), created.id());
    assert_eq!(saved.label, "updated");
    assert_ne!(saved.version, created.version);
    assert_eq!(
        db.badges.update(&created).await.unwrap_err(),
        OrmError::ConcurrencyConflict
    );

    let baseline = saved.clone();
    let rollback = db
        .transaction(|tx| async move {
            let mut invalid = baseline.clone();
            invalid.label.clear();
            assert_eq!(
                tx.badges.update(&invalid).await.unwrap_err().message(),
                "empty badge label"
            );
            assert_eq!(tx.badges.query().first().await?, Some(baseline.clone()));

            let mut changed = baseline.clone();
            changed.label = "pending".into();
            assert!(tx.badges.update(&changed).await?.is_some());
            tx.badges.insert(&changed).await?;
            assert!(tx.badges.delete(baseline.id()).await?);
            Err::<(), _>(OrmError::transaction("rollback badge writes"))
        })
        .await;
    assert_eq!(rollback.unwrap_err().message(), "rollback badge writes");
    assert_eq!(db.badges.query().all().await?, vec![saved.clone()]);
    let mut tracked = db.badges.query().first_tracked().await?.unwrap();
    tracked.label = "tracked badge".into();
    assert_eq!(db.save_changes().await?, 1);
    assert_ne!(tracked.version, saved.version);
    let mut concurrent = db.badges.query().first().await?.unwrap();
    concurrent.label = "outside edit".into();
    db.badges.update(&concurrent).await?;
    tracked.label = "stale edit".into();
    assert_eq!(
        db.save_changes().await.unwrap_err(),
        OrmError::ConcurrencyConflict
    );
    assert_eq!(
        db.badges.query().first().await?.unwrap().label,
        "outside edit"
    );
    assert!(db.badges.delete(saved.id()).await?);
    assert!(!db.badges.delete(saved.id()).await?);
    assert!(db.badges.update(&saved).await?.is_none());
    Ok(())
}
