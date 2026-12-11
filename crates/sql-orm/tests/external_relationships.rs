use sql_orm::migrate::{
    ModelSnapshot, diff_column_operations, diff_relational_operations,
    diff_schema_and_table_operations,
};
use sql_orm::prelude::*;
use sql_orm::sqlserver::SqlServerCompiler;

macro_rules! directory {
    ($module:ident, $($endpoints:tt)*) => {
        mod $module {
            use super::*;
            use sql_orm_test_domain::$module::{Department, Employee};
            pub struct EmployeeMap;
            pub struct DepartmentMap;
            #[entity_mapping(Employee)]
            impl EntityConfiguration<Employee> for EmployeeMap {
                fn configure(b: &mut EntityBuilder<Employee>) {
                    b.to_table("staff");
                    b.has_key::<i64>(Employee::id);
                    b.property::<i64>(Employee::department_id).column_name("dept_fk");
                    b.belongs_to::<DepartmentMap>().foreign_key(Employee::department_id) $($endpoints)*;
                }
            }
            fn department(id: i64) -> Result<Department, OrmError> {
                Ok(Department { id, ..Department::default() })
            }
            #[entity_mapping(Department, factory = department)]
            impl EntityConfiguration<Department> for DepartmentMap {
                fn configure(b: &mut EntityBuilder<Department>) {
                    b.to_table("departments").has_schema("org");
                    b.has_key::<i64>(Department::id).column_name("dept_key");
                }
            }
            pub fn snapshot() -> ModelSnapshot {
                ModelSnapshot::from_entities(&[EmployeeMap::metadata(), DepartmentMap::metadata()])
            }
        }
    }
}

directory!(scalar,);
directory!(forward, .navigation(Employee::Department));
directory!(inverse, .inverse_many(Department::Employees));
directory!(bidirectional, .navigation(Employee::Department).inverse_many(Department::Employees));

#[test]
fn all_four_navigation_shapes_have_the_same_schema() {
    let mut builder = EntityBuilder::new("Employee");
    bidirectional::EmployeeMap::configure(&mut builder);
    assert!(std::ptr::eq(
        builder.relationships(),
        bidirectional::EmployeeMap::relationships()
    ));
    let baseline = scalar::snapshot();
    for (snapshot, links, forward, inverse) in [
        (
            scalar::snapshot(),
            scalar::EmployeeMap::relationships(),
            false,
            false,
        ),
        (
            forward::snapshot(),
            forward::EmployeeMap::relationships(),
            true,
            false,
        ),
        (
            inverse::snapshot(),
            inverse::EmployeeMap::relationships(),
            false,
            true,
        ),
        (
            bidirectional::snapshot(),
            bidirectional::EmployeeMap::relationships(),
            true,
            true,
        ),
    ] {
        assert_eq!(snapshot, baseline);
        assert!(diff_relational_operations(&baseline, &snapshot).is_empty());
        assert_eq!(links.len(), 1);
        let link = links[0];
        assert_eq!(link.foreign_key.columns, &["dept_fk"]);
        assert_eq!(link.foreign_key.referenced_schema, "org");
        assert_eq!(link.foreign_key.referenced_table, "departments");
        assert_eq!(link.foreign_key.referenced_columns, &["dept_key"]);
        assert_eq!(
            link.navigation.map(|n| n.rust_field),
            forward.then_some("department")
        );
        assert_eq!(
            link.inverse.map(|n| n.rust_field),
            inverse.then_some("employees")
        );
        if let Some(n) = link.inverse {
            assert_eq!(n.kind, NavigationKind::HasMany);
            assert_eq!(n.target_table, "staff");
            assert_eq!(n.local_columns, &["dept_key"]);
            assert_eq!(n.target_columns, &["dept_fk"]);
        }
    }
    assert_eq!(
        baseline
            .schema("dbo")
            .unwrap()
            .table("staff")
            .unwrap()
            .foreign_keys
            .len(),
        1
    );
}

struct Assignment {
    id: i64,
    home_id: i64,
    backup_id: Option<i64>,
    home: Option<Unit>,
}
struct Unit {
    id: i64,
    assignment: Option<Box<Assignment>>,
}
struct UnitMap;
struct AssignmentMap;

#[entity_mapping(Assignment, writable)]
impl EntityConfiguration<Assignment> for AssignmentMap {
    fn configure(b: &mut EntityBuilder<Assignment>) {
        b.to_table("sql_orm_map009_assignments");
        b.has_key::<i64>(Assignment::id).is_identity();
        b.property::<i64>(Assignment::home_id);
        b.property::<Option<i64>>(Assignment::backup_id);
        b.belongs_to::<UnitMap>()
            .foreign_key(Assignment::home_id)
            .name("fk_map009_home")
            .navigation(Assignment::Home)
            .unique()
            .inverse_one(Unit::Assignment);
        b.belongs_to::<UnitMap>()
            .foreign_key(Assignment::backup_id)
            .name("fk_map009_backup");
    }
}

fn unit(id: i64) -> Result<Unit, OrmError> {
    Ok(Unit {
        id,
        assignment: None,
    })
}

#[entity_mapping(Unit, writable, factory = unit)]
impl EntityConfiguration<Unit> for UnitMap {
    fn configure(b: &mut EntityBuilder<Unit>) {
        b.to_table("sql_orm_map009_units");
        b.has_key::<i64>(Unit::id).is_identity();
    }
}

#[derive(DbContext)]
struct Db {
    assignments: MappedDbSet<AssignmentMap>,
    units: MappedDbSet<UnitMap>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map009_constraints_apply_without_loading_navigations() -> Result<(), OrmError> {
    let db = Db::connect(
        &std::env::var("SQL_ORM_TEST_CONNECTION_STRING").expect("SQL Server connection required"),
    )
    .await?;
    let snapshot = model_snapshot_from_source::<Db>();
    let empty = ModelSnapshot::default();
    let mut ops = diff_schema_and_table_operations(&empty, &snapshot);
    ops.extend(diff_column_operations(&empty, &snapshot));
    ops.extend(diff_relational_operations(&empty, &snapshot));
    let ddl = SqlServerCompiler::compile_migration_operations(&ops)?;
    let result = db
        .transaction(|tx| async move {
            for command in ddl {
                tx.raw_exec(command).execute().await?;
            }
            let first = tx.units.insert(&unit(0)?).await?;
            let second = tx.units.insert(&unit(0)?).await?;
            let entry = |home_id, backup_id| Assignment {
                id: 0,
                home_id,
                backup_id,
                home: None,
            };
            let one = tx.assignments.insert(&entry(first.id, None)).await?;
            assert_eq!(one.backup_id, None);
            assert!(
                tx.assignments
                    .insert(&entry(first.id, Some(second.id)))
                    .await
                    .is_err()
            );
            assert!(tx.assignments.insert(&entry(-1, None)).await.is_err());
            assert!(
                tx.assignments
                    .insert(&entry(second.id, Some(-1)))
                    .await
                    .is_err()
            );
            assert!(
                tx.raw_exec("INSERT INTO dbo.sql_orm_map009_assignments(home_id) VALUES(NULL)")
                    .execute()
                    .await
                    .is_err()
            );
            let two = tx
                .assignments
                .insert(&entry(second.id, Some(first.id)))
                .await?;
            assert_eq!(two.backup_id, Some(first.id));
            assert_eq!(tx.assignments.query().count().await?, 2);
            Err::<(), _>(OrmError::transaction("rollback MAP-009 fixture"))
        })
        .await;
    assert_eq!(result.unwrap_err().message(), "rollback MAP-009 fixture");
    Ok(())
}
