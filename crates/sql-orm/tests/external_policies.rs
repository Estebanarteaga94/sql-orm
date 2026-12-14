#[path = "ui/support/employee_policy_map.rs"]
mod mapping;

use mapping::*;
use sql_orm::migrate::{
    ModelSnapshot, diff_column_operations, diff_relational_operations,
    diff_schema_and_table_operations,
};
use sql_orm::prelude::*;
use sql_orm::sqlserver::SqlServerCompiler;

#[derive(Entity, Clone)]
#[orm(table = "sql_orm_map006_employees", tenant = Tenant, audit = Audit, soft_delete = SoftDelete)]
struct Reference {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(column = "display_name")]
    name: Option<String>,
    active: bool,
}

#[derive(DbContext)]
struct Db {
    employees: MappedDbSet<EmployeeMap>,
}

#[test]
fn policy_columns_match_the_derived_snapshot_and_diff() {
    let mapped = model_snapshot_from_source::<Db>();
    let reference = ModelSnapshot::from_entities(&[Reference::metadata()]);
    assert_eq!(mapped, reference);
    assert_eq!(
        ModelSnapshot::from_json(&model_snapshot_json_from_source::<Db>().unwrap()).unwrap(),
        reference
    );
    assert!(diff_schema_and_table_operations(&reference, &mapped).is_empty());
    assert!(diff_column_operations(&reference, &mapped).is_empty());
    assert!(diff_relational_operations(&reference, &mapped).is_empty());
}

#[derive(Changeset)]
#[orm(mapping = EmployeeMap)]
struct EmployeeEdit {
    name: Option<Option<String>>,
    active: Option<bool>,
    tenant_id: Option<i64>,
    updated_by: Option<String>,
}

#[derive(FromRow)]
struct Stamp {
    tenant_id: i64,
    created_by: String,
    updated_by: Option<String>,
    deleted_by: Option<String>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map006_scopes_mapped_writes_and_exports_policy_columns() -> Result<(), OrmError> {
    let db = Db::connect(
        &std::env::var("SQL_ORM_TEST_CONNECTION_STRING").expect("SQL Server connection required"),
    )
    .await?;
    let ops = diff_schema_and_table_operations(
        &ModelSnapshot::default(),
        &model_snapshot_from_source::<Db>(),
    );
    let ddl = SqlServerCompiler::compile_migration_operations(&ops)?;
    let result = db
        .transaction(|tx| async move {
            for command in ddl {
                tx.raw_exec(command).execute().await?;
            }
            verify_policies(&tx).await?;
            Err::<(), _>(OrmError::transaction("rollback MAP-006 fixture"))
        })
        .await;
    assert_eq!(result.unwrap_err().message(), "rollback MAP-006 fixture");
    Ok(())
}

async fn verify_policies(db: &Db) -> Result<(), OrmError> {
    let input = Employee {
        id: 0,
        name: Some("Ada".into()),
        active: true,
    };
    assert!(db.employees.query().all().await.is_err());
    assert!(db.employees.insert(&input).await.is_err());
    let db = db
        .with_tenant(Tenant { tenant_id: 7 })
        .with_audit_request_values(AuditRequestValues::new(vec![ColumnValue::new(
            "created_by",
            SqlValue::String("creator".into()),
        )]));
    let mut employee = db.employees.insert(&input).await?;
    assert!(employee.id > 0);
    let other = db.with_tenant(Tenant { tenant_id: 8 });
    let other_row = other.employees.insert(&input).await?;
    let db = db
        .with_audit_request_values(AuditRequestValues::new(vec![ColumnValue::new(
            "updated_by",
            SqlValue::String("editor".into()),
        )]))
        .with_soft_delete_values(SoftDelete {
            deleted_by: Some("archivist".into()),
        });
    assert_eq!(db.employees.query().all().await?.len(), 1);
    assert!(db.employees.update(&other_row).await?.is_none());
    assert!(!db.employees.delete(other_row.id).await?);
    let edit = || EmployeeEdit {
        name: Some(Some("name only".into())),
        active: None,
        tenant_id: None,
        updated_by: None,
    };
    assert!(
        db.employees
            .update_input(other_row.id, edit())
            .await?
            .is_none()
    );
    for protected in [
        EmployeeEdit {
            tenant_id: Some(8),
            ..edit()
        },
        EmployeeEdit {
            updated_by: Some("override".into()),
            ..edit()
        },
    ] {
        assert!(
            db.employees
                .update_input(employee.id, protected)
                .await
                .err()
                .unwrap()
                .message()
                .contains("managed by a policy")
        );
    }
    employee = db
        .employees
        .update_input(employee.id, edit())
        .await?
        .unwrap();
    assert_eq!(employee.name.as_deref(), Some("name only"));
    assert!(employee.active);
    let stamp = db.raw::<Stamp>("SELECT tenant_id, created_by, updated_by, deleted_by FROM dbo.sql_orm_map006_employees WHERE id = @P1")
        .param(employee.id).first().await?.unwrap();
    assert_eq!(stamp.updated_by.as_deref(), Some("editor"));

    employee.active = false;
    assert!(!db.employees.update(&employee).await?.unwrap().active);
    assert!(db.employees.delete(employee.id).await?);
    assert_eq!(db.employees.query().count().await?, 0);
    assert_eq!(
        db.employees
            .query()
            .only_deleted()
            .first()
            .await?
            .unwrap()
            .id,
        employee.id
    );
    assert_eq!(other.employees.query().with_deleted().count().await?, 1);
    assert_eq!(other.employees.query().only_deleted().count().await?, 0);
    let stamp = db.raw::<Stamp>("SELECT tenant_id, created_by, updated_by, deleted_by FROM dbo.sql_orm_map006_employees WHERE id = @P1")
        .param(employee.id).first().await?.unwrap();
    assert_eq!(stamp.tenant_id, 7);
    assert_eq!(stamp.created_by, "creator");
    assert_eq!(stamp.updated_by.as_deref(), Some("editor"));
    assert_eq!(stamp.deleted_by.as_deref(), Some("archivist"));
    Ok(())
}
