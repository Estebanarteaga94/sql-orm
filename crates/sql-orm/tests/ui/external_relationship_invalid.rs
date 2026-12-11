use sql_orm::prelude::*;
use sql_orm_test_domain::scalar::{Department, Employee};

struct DepartmentMap;

#[entity_mapping(Department)]
impl EntityConfiguration<Department> for DepartmentMap {
    fn configure(b: &mut EntityBuilder<Department>) {
        b.has_key::<i64>(Department::id);
    }
}

struct Incorrect {
    id: i64,
    department_id: Option<String>,
}
struct IncorrectMap;

#[entity_mapping(Incorrect)]
impl EntityConfiguration<Incorrect> for IncorrectMap {
    fn configure(b: &mut EntityBuilder<Incorrect>) {
        b.has_key::<i64>(Incorrect::id);
        b.property::<Option<String>>(Incorrect::department_id);
        b.belongs_to::<DepartmentMap>().foreign_key(Incorrect::department_id);
    }
}

struct EmployeeMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.has_key::<i64>(Employee::id);
        b.property::<i64>(Employee::department_id);
        b.belongs_to::<DepartmentMap>().foreign_key(Employee::department_id)
            .inverse_many(Department::Employees);
    }
}

fn main() {}
