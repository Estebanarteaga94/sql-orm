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
            db.raw_exec("DROP TABLE dbo.pk001_lines").execute().await?;
            Ok(())
        })
        .await
}
