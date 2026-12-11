use sql_orm::prelude::*;
use sql_orm_test_domain::Employee;

struct EmployeeMap;

impl EntityMapping for EmployeeMap {
    type Model = Employee;

    fn metadata() -> &'static EntityMetadata {
        static METADATA: EntityMetadata = EntityMetadata {
            rust_name: "Employee",
            schema: "hr",
            table: "employees",
            renamed_from: None,
            columns: &[ColumnMetadata {
                rust_field: "id",
                column_name: "employee_id",
                renamed_from: None,
                sql_type: SqlServerType::BigInt,
                nullable: false,
                primary_key: true,
                identity: None,
                default_sql: None,
                computed_sql: None,
                rowversion: false,
                insertable: true,
                updatable: false,
                max_length: None,
                precision: None,
                scale: None,
            }],
            primary_key: PrimaryKeyMetadata::new(None, &["employee_id"]),
            indexes: &[],
            foreign_keys: &[],
            navigations: &[],
        };
        &METADATA
    }

    fn from_row<R: Row>(row: &R) -> Result<Employee, OrmError> {
        Employee::new(row.get_required_typed("employee_id")?)
            .ok_or_else(|| OrmError::mapping("employee id must be positive"))
    }
}

#[derive(Entity, Debug, Clone)]
#[orm(schema = "hr", table = "employees")]
struct EmployeeRecord {
    #[orm(primary_key, column = "employee_id")]
    id: i64,
}

struct EmployeeRow(Option<SqlValue>);

impl Row for EmployeeRow {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        assert_eq!(column, "employee_id");
        Ok(self.0.clone())
    }
}

fn read<M: EntityMapping>(row: &impl Row) -> Result<M::Model, OrmError> {
    M::from_row(row)
}

#[test]
fn external_and_derived_maps_read_the_same_column() {
    type Existing = DerivedMapping<EmployeeRecord>;
    let row = EmployeeRow(Some(SqlValue::I64(7)));
    let employee: Employee = read::<EmployeeMap>(&row).unwrap();
    assert_eq!(employee.id(), 7);
    assert_eq!(employee.id(), read::<Existing>(&row).unwrap().id);
    assert!(std::ptr::eq(
        Existing::metadata(),
        EmployeeRecord::metadata()
    ));
    assert_eq!(
        EmployeeMap::metadata().columns,
        Existing::metadata().columns
    );
}

#[test]
fn mapping_preserves_conversion_and_domain_errors() {
    for row in [EmployeeRow(None), EmployeeRow(Some(SqlValue::Bool(true)))] {
        assert_eq!(
            read::<EmployeeMap>(&row).unwrap_err(),
            read::<DerivedMapping<EmployeeRecord>>(&row).unwrap_err()
        );
    }
    let invalid = EmployeeRow(Some(SqlValue::I64(0)));
    assert_eq!(
        read::<EmployeeMap>(&invalid).unwrap_err().message(),
        "employee id must be positive"
    );
}
