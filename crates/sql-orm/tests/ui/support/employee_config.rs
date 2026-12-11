use sql_orm::prelude::*;
pub use sql_orm_test_domain::{EmployeeId, EmployeeProfile as Employee};

pub struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(builder: &mut EntityBuilder<Employee>) {
        builder.to_table("employees").has_schema("hr");
        builder
            .has_key::<EmployeeId>(Employee::id)
            .column_name("employee_id")
            .is_identity();
        builder
            .property::<Option<String>>(Employee::name)
            .column_name("display_name")
            .has_max_length(180);
        builder.property::<bool>(Employee::active).has_default(true);
    }
}
