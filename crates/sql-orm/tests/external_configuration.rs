#[path = "ui/support/employee_config.rs"]
mod employee_config;

use employee_config::*;
use sql_orm::prelude::*;
use sql_orm::query::{ColumnRef, Expr, Predicate};

#[derive(Entity, Clone)]
#[orm(schema = "hr", table = "employees")]
struct ReferenceRow {
    #[orm(column = "employee_id", primary_key, identity)]
    id: i64,
    #[orm(column = "display_name", length = 180)]
    name: Option<String>,
    #[orm(unsafe_default_sql = "1")]
    active: bool,
}

#[test]
fn external_selectors_share_metadata_and_predicates_with_derived_fields() {
    let mut builder = EntityBuilder::new("Employee");
    EmployeeMap::configure(&mut builder);
    builder.property(Employee::id);
    let metadata = EmployeeMap::metadata();
    assert_eq!(metadata.columns, ReferenceRow::metadata().columns);
    assert_eq!(builder.table(), metadata.table);
    assert_eq!(builder.schema(), metadata.schema);
    assert_eq!(builder.properties().len(), metadata.columns.len());
    for (property, expected) in builder.properties().iter().zip(metadata.columns) {
        assert_eq!(
            property.column,
            ColumnMetadata {
                default_sql: None,
                ..*expected
            }
        );
    }
    assert_eq!(
        builder.properties()[2].default_value,
        Some(SqlValue::Bool(true))
    );

    let column = ColumnRef::from(Employee::name);
    assert_eq!(column.column_name, "display_name");
    assert_eq!(column.table.table, "employees");
    assert_eq!(
        Employee::name.eq("Ada"),
        Predicate::eq(
            Expr::Column(column),
            Expr::value(SqlValue::String("Ada".into()))
        )
    );
    assert_eq!(
        Employee::name.is_null(),
        Predicate::is_null(Expr::Column(column))
    );
    let _ = Employee::id.eq(7_i64);
}

mod alternate {
    use super::{Employee, EmployeeId};
    use sql_orm::prelude::*;

    pub struct AlternateMap;
    #[entity_mapping(Employee)]
    impl EntityConfiguration<Employee> for AlternateMap {
        fn configure(b: &mut EntityBuilder<Employee>) {
            b.to_table("directory");
            b.has_key::<EmployeeId>(Employee::id)
                .column_name("directory_id");
            b.property::<Option<String>>(Employee::name);
            b.property::<bool>(Employee::active);
        }
    }
}

struct Data<'a>(&'a [(&'static str, SqlValue)]);
impl Row for Data<'_> {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        Ok(self
            .0
            .iter()
            .find(|(name, _)| *name == column)
            .map(|(_, value)| value.clone()))
    }
}

#[test]
fn generated_materializer_uses_the_configured_sql_names() {
    let employee = EmployeeMap::from_row(&Data(&[
        ("employee_id", SqlValue::I64(3)),
        ("active", SqlValue::Bool(true)),
    ]))
    .unwrap();
    assert_eq!(employee.id, 3);
    assert!(employee.name.is_none() && employee.active);
    let meta = EmployeeMap::metadata();
    assert!(std::ptr::eq(meta, EmployeeMap::metadata()));
    assert_eq!(meta.primary_key.columns, &["employee_id"]);
    assert_eq!(meta.field("active").unwrap().default_sql, Some("1"));
    assert_eq!(meta.field("name").unwrap().max_length, Some(180));
    assert!(meta.field("id").unwrap().identity.is_some());
    use alternate::AlternateFields;
    assert_eq!(
        ColumnRef::from(<Employee as AlternateFields>::id).column_name,
        "directory_id"
    );
    assert_eq!(
        ColumnRef::from(<Employee as EmployeeFields>::id).column_name,
        "employee_id"
    );
}

mod private {
    use super::Data;
    use sql_orm::prelude::*;
    use sql_orm_test_domain::Employee;
    struct PayrollMap;

    fn restore(id: i64) -> Result<Employee, OrmError> {
        Employee::new(id).ok_or_else(|| OrmError::mapping("employee id must be positive"))
    }

    #[entity_mapping(Employee, factory = restore)]
    impl EntityConfiguration<Employee> for PayrollMap {
        fn configure(b: &mut EntityBuilder<Employee>) {
            b.has_key::<i64>(Employee::id).getter(Employee::id);
        }
    }

    #[test]
    fn domain_factory_can_reject_a_row() {
        assert_eq!(
            PayrollMap::from_row(&Data(&[("id", SqlValue::I64(8))]))
                .unwrap()
                .id(),
            8
        );
        assert_eq!(
            PayrollMap::from_row(&Data(&[("id", SqlValue::I64(0))]))
                .unwrap_err()
                .message(),
            "employee id must be positive"
        );
    }
}

#[derive(DbContext)]
struct MixedDb {
    mapped: MappedDbSet<EmployeeMap>,
    records: DbSet<ReferenceRow>,
}

#[derive(DbContext)]
struct ExternalDb {
    employees: MappedDbSet<EmployeeMap>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map004_mapped_and_derived_queries_return_the_same_rows() -> Result<(), OrmError> {
    let db = MixedDb::connect(
        &std::env::var("SQL_ORM_TEST_CONNECTION_STRING").expect("SQL Server connection required"),
    )
    .await?;
    let mapped = db
        .mapped
        .query()
        .filter(Employee::id.gte(1_i64))
        .order_by(Employee::id.desc());
    let derived = db
        .records
        .query()
        .filter(ReferenceRow::id.gte(1_i64))
        .order_by(ReferenceRow::id.desc());
    for terminal in [QueryTerminal::First, QueryTerminal::All] {
        let inspection = mapped.inspect(terminal)?;
        assert_eq!(inspection, derived.inspect(terminal)?);
        assert_eq!(
            inspection.root.parameter_types,
            [Some(SqlServerType::BigInt)]
        );
    }
    // DDL and data are private to this transaction and disappear on rollback.
    let result = db.transaction(|tx| async move {
        tx.raw_exec("IF SCHEMA_ID('hr') IS NULL EXEC('CREATE SCHEMA hr')").execute().await?;
        tx.raw_exec("CREATE TABLE hr.employees(employee_id bigint IDENTITY PRIMARY KEY, display_name nvarchar(180) NULL, active bit NOT NULL)").execute().await?;
        let empty = tx.mapped.query().first().await?;
        assert!(empty.is_none());
        let second = tx.records.add_tracked(ReferenceRow { id: 0, name: None, active: false });
        // Keep both tracker handles alive until the deferred save.
        let first = tx.records.add_tracked(ReferenceRow { id: 0, name: Some("Grace".into()), active: true });
        assert_eq!(tx.save_changes().await?, 2);
        assert!(first.id > 0 && second.id > 0);
        let mapped = tx.mapped.query().filter(Employee::id.gte(first.id.min(second.id))).order_by(Employee::id.desc());
        let derived = tx.records.query().filter(ReferenceRow::id.gte(first.id.min(second.id))).order_by(ReferenceRow::id.desc());
        let external = ExternalDb::from_shared_connection(tx.shared_connection());
        let one: Option<Employee> = external.employees.query()
            .filter(Employee::id.eq(second.id)).first().await?;
        assert_eq!(one.unwrap().id, second.id);
        assert_eq!(external.save_changes().await?, 0);
        let rows: Vec<Employee> = mapped.clone().all().await?;
        let records = derived.clone().all().await?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.len(), records.len());
        for (row, record) in rows.iter().zip(&records) {
            assert_eq!((row.id, &row.name, row.active), (record.id, &record.name, record.active));
        }
        let employee: Option<Employee> = mapped.composed().first().await?;
        assert_eq!(employee.unwrap().id, derived.first().await?.unwrap().id);
        Err::<(), _>(OrmError::transaction("rollback MAP-004 fixture"))
    }).await;
    assert_eq!(result.unwrap_err().message(), "rollback MAP-004 fixture");
    Ok(())
}
