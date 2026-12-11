use sql_orm::prelude::*;
use sql_orm_test_domain::EmployeeProfile as Employee;

struct DuplicateMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for DuplicateMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.property::<bool>(Employee::active);
        b.property::<bool>(Employee::active);
    }
}

struct ConditionalMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for ConditionalMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        if true { b.property::<bool>(Employee::active); }
    }
}
fn main() {}
