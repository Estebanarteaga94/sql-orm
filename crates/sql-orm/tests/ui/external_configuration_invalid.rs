#[path = "support/employee_config.rs"]
mod employee_config;
use employee_config::*;
use sql_orm::prelude::*;

fn main() {
    let mut builder = EntityBuilder::new("employees");
    builder.property(Employee::id).has_max_length(80);
    Employee::id.eq("seven");
    let _: MappedField<EmployeeMap, i64> =
        MappedField::mapped(&EntityColumn::new("missing", "missing"), |e| &e.missing);
    let _: MappedField<EmployeeMap, String> =
        MappedField::mapped(&EntityColumn::new("name", "name"), |e| &e.name);
}
