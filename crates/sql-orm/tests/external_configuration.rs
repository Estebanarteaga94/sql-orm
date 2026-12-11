#[path = "ui/support/employee_config.rs"]
mod employee_config;

use employee_config::*;
use sql_orm::prelude::*;
use sql_orm::query::{ColumnRef, Expr, Predicate};

#[test]
fn external_selectors_share_metadata_and_predicates_with_derived_fields() {
    let mut builder = EntityBuilder::new("Employee");
    EmployeeMap::configure(&mut builder);
    builder.property(Employee::id);
    let metadata = EmployeeMap::metadata();
    assert_eq!(builder.table(), metadata.table);
    assert_eq!(builder.schema(), metadata.schema);
    assert_eq!(builder.properties().len(), metadata.columns.len());
    for (property, expected) in builder.properties().iter().zip(metadata.columns) {
        assert_eq!(property.column, *expected);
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
