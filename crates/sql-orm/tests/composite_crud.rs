use sql_orm::prelude::*;

#[derive(TenantContext)]
struct Tenant {
    tenant_id: i64,
}

#[derive(Entity, Clone, Debug, PartialEq)]
#[orm(table = "pk001_lines", tenant = Tenant)]
struct Line {
    #[orm(primary_key)]
    order_id: i64,
    #[orm(primary_key)]
    line_no: i32,
    label: String,
    #[orm(rowversion)]
    version: Vec<u8>,
}

#[derive(Insertable)]
#[orm(entity = Line)]
struct NewLine {
    order_id: i64,
    line_no: i32,
    label: String,
}

#[derive(Insertable)]
#[orm(entity = Line)]
struct IncompleteLine {
    order_id: i64,
}

#[derive(Changeset)]
#[orm(entity = Line)]
struct Edit {
    label: Option<String>,
    version: Option<Vec<u8>>,
}

#[derive(DbContext)]
struct Orders {
    lines: DbSet<Line>,
}

fn key(no: i32) -> [ColumnValue; 2] {
    [
        ColumnValue::new(Line::line_no.column_name(), SqlValue::I32(no)),
        ColumnValue::new(Line::order_id.column_name(), SqlValue::I64(42)),
    ]
}

#[tokio::test]
#[ignore = "requires a disposable SQL Server database"]
async fn pk001_named_keys_roundtrip() -> Result<(), OrmError> {
    let connection = std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap();
    Orders::connect(&connection)
        .await?
        .with_tenant(Tenant { tenant_id: 7 })
        .transaction(|db| async move {
            db.raw_exec(
                "CREATE TABLE dbo.pk001_lines (order_id bigint NOT NULL, line_no int NOT NULL,
            label nvarchar(60) NOT NULL, version rowversion, tenant_id bigint NOT NULL,
            PRIMARY KEY(order_id,line_no))",
            )
            .execute()
            .await?;
            let incomplete = db
                .lines
                .insert(IncompleteLine { order_id: 42 })
                .await
                .unwrap_err();
            assert_eq!(incomplete.kind(), sql_orm::core::OrmErrorKind::Compile);
            for invalid in [
                vec![],
                vec![key(1)[0].clone()],
                vec![key(1)[0].clone(), key(1)[0].clone()],
                vec![
                    key(1)[0].clone(),
                    ColumnValue::new("label", SqlValue::I64(42)),
                ],
                vec![
                    key(1)[0].clone(),
                    ColumnValue::new("order_id", SqlValue::Null),
                ],
                vec![
                    key(1)[0].clone(),
                    ColumnValue::new("order_id", SqlValue::I32(42)),
                ],
            ] {
                let error = db.lines.find_by_key(invalid).await.unwrap_err();
                assert_eq!(error.kind(), sql_orm::core::OrmErrorKind::Compile);
            }
            let insert = |line_no| NewLine {
                order_id: 42,
                line_no,
                label: format!("line {line_no}"),
            };
            let first = db.lines.insert(insert(1)).await?;
            let second = db.lines.insert(insert(2)).await?;
            let other = db.with_tenant(Tenant { tenant_id: 8 });
            let third = other.lines.insert(insert(3)).await?;
            let edit = |version: &[u8]| Edit {
                label: Some("edited".into()),
                version: Some(version.to_vec()),
            };
            assert_eq!(db.lines.find_by_key(key(1)).await?, Some(first.clone()));
            let changed = db
                .lines
                .update_by_key(key(1), edit(&first.version))
                .await?
                .unwrap();
            assert_eq!(changed.label, "edited");
            assert_ne!(changed.version, first.version);
            assert_eq!(
                db.lines
                    .update_by_key(key(1), edit(&first.version))
                    .await
                    .unwrap_err(),
                OrmError::ConcurrencyConflict
            );
            assert_eq!(
                db.lines.update_by_key(key(4), edit(&first.version)).await?,
                None
            );
            assert_eq!(db.lines.find_by_key(key(3)).await?, None);
            assert_eq!(
                db.lines.update_by_key(key(3), edit(&third.version)).await?,
                None
            );
            assert!(!db.lines.delete_by_key(key(3)).await?);
            assert!(db.lines.delete_by_key(key(1)).await?);
            assert!(!db.lines.delete_by_key(key(1)).await?);
            assert_eq!(db.lines.find_by_key(key(2)).await?, Some(second));
            assert_eq!(other.lines.find_by_key(key(3)).await?, Some(third));
            let mut natural = Line {
                order_id: 42,
                line_no: 9,
                label: "new".into(),
                version: Vec::new(),
            };
            natural.save(&db).await?;
            natural.label = "updated".into();
            natural.save(&db).await?;
            assert_eq!(Line::find_by_key(&db, key(9)).await?, Some(natural.clone()));
            assert_eq!(Line::find_by_key(&other, key(9)).await?, None);
            let existing = db.lines.find_tracked_by_key(key(9)).await?.unwrap();
            let mut duplicate = db.lines.add_tracked(natural.clone());
            assert_eq!(
                db.save_changes().await.unwrap_err().kind(),
                sql_orm::core::OrmErrorKind::Compile
            );
            duplicate.detach();
            drop(existing);
            assert!(natural.delete(&db).await?);
            db.raw_exec("DROP TABLE dbo.pk001_lines").execute().await?;
            Ok(())
        })
        .await
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "pk002_lines")]
struct GeneratedLine {
    #[orm(primary_key)]
    order_id: i64,
    #[orm(primary_key)]
    #[orm(identity)]
    number: i32,
    label: String,
    #[orm(rowversion)]
    version: Vec<u8>,
}

#[derive(DbContext)]
struct TrackedOrders {
    lines: DbSet<GeneratedLine>,
}

fn generated_key(number: i32) -> [ColumnValue; 2] {
    [
        ColumnValue::new("number", SqlValue::I32(number)),
        ColumnValue::new("order_id", SqlValue::I64(42)),
    ]
}

#[tokio::test]
#[ignore = "requires a disposable SQL Server database"]
async fn pk002_tracked_composite_keys_and_rollback() -> Result<(), OrmError> {
    let connection = std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap();
    let db = TrackedOrders::connect(&connection).await?;
    db.raw_exec(
        "CREATE TABLE dbo.pk002_lines (order_id bigint NOT NULL, number int IDENTITY NOT NULL,
        label nvarchar(60) NOT NULL, version rowversion, PRIMARY KEY(order_id,number))",
    )
    .execute()
    .await?;
    let result = check_tracked_lines(&db).await;
    db.raw_exec("DROP TABLE dbo.pk002_lines").execute().await?;
    result
}

async fn check_tracked_lines(db: &TrackedOrders) -> Result<(), OrmError> {
    let new = |label: &str| GeneratedLine {
        order_id: 42,
        number: 0,
        label: label.into(),
        version: Vec::new(),
    };
    let mut first = new("first");
    first.save(db).await?;
    assert!(first.number > 0);
    first.label = "saved".into();
    first.save(db).await?;
    assert_eq!(
        GeneratedLine::find_by_key(db, generated_key(first.number)).await?,
        Some(first.clone())
    );

    let mut a = db
        .lines
        .find_tracked_by_key(generated_key(first.number))
        .await?
        .unwrap();
    let mut reverse = generated_key(first.number);
    reverse.reverse();
    assert_eq!(
        db.lines
            .find_tracked_by_key(reverse)
            .await
            .unwrap_err()
            .kind(),
        sql_orm::core::OrmErrorKind::Compile
    );
    let mut b = db.lines.add_tracked(new("second"));
    assert_eq!(db.save_changes().await?, 1);
    assert_ne!(b.number, a.number);
    b.label = "pending".into();
    let second_id = b.number;
    drop(b);
    let mut b = db
        .lines
        .find_tracked_by_key(generated_key(second_id))
        .await?
        .unwrap();
    assert_eq!(b.original().label, "second");
    assert_eq!(b.current().label, "pending");
    b.number = first.number;
    assert_eq!(
        db.save_changes().await.unwrap_err().kind(),
        sql_orm::core::OrmErrorKind::Compile
    );
    b.number = second_id;
    assert_eq!(db.save_changes().await?, 1);
    assert_eq!(a.label, "saved");

    let stale = b.current().clone();
    b.label = "immediate".into();
    b.save(db).await?;
    assert_eq!(b.original(), b.current());
    assert_eq!(db.save_changes().await?, 0);
    assert_eq!(
        stale.delete(db).await.unwrap_err(),
        OrmError::ConcurrencyConflict
    );

    let previous = b.original().clone();
    b.label = "retry edit".into();
    let aborted = db
        .transaction(|tx| async move {
            assert_eq!(tx.save_changes().await?, 1);
            Err::<(), _>(OrmError::transaction("abort update"))
        })
        .await;
    assert!(aborted.is_err());
    assert_eq!(b.original(), &previous);
    assert_eq!(b.current().label, "retry edit");
    assert_eq!(b.state(), sql_orm::EntityState::Modified);
    assert_eq!(db.save_changes().await?, 1);
    // A stale update follows a successful insert in the same transaction.
    first.label = "outside".into();
    first.save(db).await?;
    a.label = "stale".into();
    let added = db.lines.add_tracked(new("retry"));
    assert_eq!(
        db.save_changes().await.unwrap_err(),
        OrmError::ConcurrencyConflict
    );
    assert_eq!(added.state(), sql_orm::EntityState::Added);
    assert_eq!(added.number, 0);
    assert_eq!(db.lines.query().count().await?, 2);
    a.detach();
    assert_eq!(db.save_changes().await?, 1);
    assert!(added.number > 0);
    assert_eq!(db.lines.query().count().await?, 3);

    db.lines.remove_tracked(&mut b);
    let aborted = db
        .transaction(|tx| async move {
            assert_eq!(tx.save_changes().await?, 1);
            assert_eq!(tx.save_changes().await?, 0);
            Err::<(), _>(OrmError::transaction("abort deletion"))
        })
        .await;
    assert!(aborted.is_err());
    assert_eq!(b.state(), sql_orm::EntityState::Deleted);
    assert!(
        db.lines
            .find_by_key(generated_key(second_id))
            .await?
            .is_some()
    );
    assert_eq!(db.save_changes().await?, 1);
    assert!(
        db.lines
            .find_by_key(generated_key(second_id))
            .await?
            .is_none()
    );
    // Dropping a wrapper after its write, before outer rollback, retains the pending insert.
    let discarded = db
        .transaction(|tx| async move {
            let pending = tx.lines.add_tracked(GeneratedLine {
                order_id: 42,
                number: 0,
                label: "detached".into(),
                version: Vec::new(),
            });
            assert_eq!(tx.save_changes().await?, 1);
            drop(pending);
            Err::<(), _>(OrmError::transaction("abort after wrapper drop"))
        })
        .await;
    assert!(discarded.is_err());
    assert_eq!(db.save_changes().await?, 1);
    assert!(first.delete(db).await?);
    assert_eq!(db.lines.query().count().await?, 2);
    Ok(())
}
