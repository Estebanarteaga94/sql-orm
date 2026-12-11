use sql_orm::prelude::*;
pub use sql_orm_test_domain::{EmployeeId, EmployeeProfile as Employee};

// The derive supplies reference metadata until MAP-003 generates it from the configuration.
#[derive(Entity, Clone)]
#[orm(schema = "hr", table = "employees")]
struct ReferenceRow {
    #[orm(column = "employee_id", primary_key, identity)]
    id: i64,
    #[orm(column = "display_name", length = 180)]
    name: Option<String>,
    active: bool,
}

pub struct EmployeeMap;

impl EntityMapping for EmployeeMap {
    type Model = Employee;

    fn metadata() -> &'static EntityMetadata {
        ReferenceRow::metadata()
    }

    fn from_row<R: Row>(row: &R) -> Result<Employee, OrmError> {
        let record = ReferenceRow::from_row(row)?;
        Ok(Employee {
            id: record.id,
            name: record.name,
            active: record.active,
        })
    }
}

#[allow(non_upper_case_globals)]
pub trait EmployeeFields {
    const id: MappedField<EmployeeMap, EmployeeId> =
        MappedField::mapped(&EntityColumn::new("id", "employee_id"), |e| &e.id);
    const name: MappedField<EmployeeMap, Option<String>> =
        MappedField::mapped(&EntityColumn::new("name", "display_name"), |e| &e.name);
    const active: MappedField<EmployeeMap, bool> =
        MappedField::mapped(&EntityColumn::new("active", "active"), |e| &e.active);
}

impl EmployeeFields for Employee {}

impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder.has_key(Employee::id).is_identity();
        builder.property(Employee::name).has_max_length(180);
        builder.property(Employee::active).has_default(true);
    }
}
